//! The matching engine: token-indexed network rules plus cosmetic lookup.

use std::collections::HashMap;

use crate::matcher::{host_matches, host_of, host_range, pattern_matches, registrable_domain};
use crate::parse::{parse_line, CosmeticRule, NetworkRule, ParseStats, Parsed, ResourceType, ScriptletRule, T_DOCUMENT, T_ELEMHIDE, T_GENERICHIDE};

/// Outcome of checking one request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    /// A blocking rule matched and no exception overrode it.
    Block,
    /// A blocking rule matched but an exception rule allowed the request.
    Allow,
    /// No blocking rule matched.
    NoMatch,
}

/// A decision plus the rule that produced it: the blocking rule for `Block`, the
/// exception rule for `Allow`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Verdict<'a> {
    pub decision: Decision,
    pub rule: Option<&'a str>,
}

fn fnv(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf29ce484222325, |h, &b| (h ^ u64::from(b)).wrapping_mul(0x100000001b3))
}

/// Hashes of every alphanumeric run in `s` (already lowercase).
fn url_tokens(s: &str) -> Vec<u64> {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(16);
    let mut i = 0;
    while i < b.len() {
        if b[i].is_ascii_alphanumeric() {
            let st = i;
            while i < b.len() && b[i].is_ascii_alphanumeric() {
                i += 1;
            }
            let h = fnv(&b[st..i]);
            if !out.contains(&h) {
                out.push(h);
            }
        } else {
            i += 1;
        }
    }
    out
}

/// Tokens of a rule pattern that must appear as whole tokens in any matching URL,
/// as `(hash, length)`.
fn rule_tokens(rule: &NetworkRule) -> Vec<(u64, usize)> {
    let p = rule.pattern.to_ascii_lowercase().into_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < p.len() {
        if p[i].is_ascii_alphanumeric() {
            let s = i;
            while i < p.len() && p[i].is_ascii_alphanumeric() {
                i += 1;
            }
            let left = if s == 0 { rule.anchor_start || rule.anchor_domain } else { p[s - 1] != b'*' };
            let right = if i == p.len() { rule.anchor_end } else { p[i] != b'*' };
            if left && right {
                out.push((fnv(&p[s..i]), i - s));
            }
        } else {
            i += 1;
        }
    }
    out
}

#[derive(Default)]
struct Index {
    rules: Vec<NetworkRule>,
    tokens: HashMap<u64, Vec<u32>>,
    fallback: Vec<u32>,
}

struct Ctx<'a> {
    url: &'a str,
    lower: String,
    host: (usize, usize),
    src_host: String,
    third_party: bool,
    type_bit: u16,
}

impl Index {
    fn add(&mut self, rule: NetworkRule) {
        let id = self.rules.len() as u32;
        // Pick the token whose bucket is currently smallest (rarest), longer on ties.
        let best = rule_tokens(&rule)
            .into_iter()
            .min_by_key(|&(h, len)| (self.tokens.get(&h).map_or(0, Vec::len), usize::MAX - len));
        match best {
            Some((h, _)) => self.tokens.entry(h).or_default().push(id),
            None => self.fallback.push(id),
        }
        self.rules.push(rule);
    }

    /// Calls `f` on each candidate rule that applies to the request until it returns true.
    fn scan<'a>(&'a self, ctx: &Ctx, toks: &[u64], f: &mut impl FnMut(&'a NetworkRule) -> bool) {
        let ids = toks.iter().filter_map(|t| self.tokens.get(t)).flatten().chain(self.fallback.iter());
        for &id in ids {
            let r = &self.rules[id as usize];
            if applies(r, ctx) && f(r) {
                return;
            }
        }
    }
}

fn applies(r: &NetworkRule, c: &Ctx) -> bool {
    if r.types & c.type_bit == 0 {
        return false;
    }
    if r.third_party.is_some_and(|tp| tp != c.third_party) {
        return false;
    }
    if !r.domains_inc.is_empty() || !r.domains_exc.is_empty() {
        if r.domains_exc.iter().any(|d| host_matches(&c.src_host, d)) {
            return false;
        }
        if !r.domains_inc.is_empty() && !r.domains_inc.iter().any(|d| host_matches(&c.src_host, d)) {
            return false;
        }
    }
    pattern_matches(r, c.url, &c.lower, c.host)
}

#[derive(Default)]
pub(crate) struct Cosmetics {
    pub(crate) rules: Vec<CosmeticRule>,
    generic: Vec<u32>,
    by_host: HashMap<String, Vec<u32>>,
    pub(crate) exceptions: Vec<CosmeticRule>,
    /// Exceptions for whole pages (`$generichide`, `$elemhide`, `$document`).
    pub(crate) pages: Vec<NetworkRule>,
}

fn host_applies(host: &str, inc: &[String], exc: &[String]) -> bool {
    !exc.iter().any(|d| host_matches(host, d)) && (inc.is_empty() || inc.iter().any(|d| host_matches(host, d)))
}

/// The filter engine. Add lists with [`Engine::add_list`], then query.
#[derive(Default)]
pub struct Engine {
    blocks: Index,
    exceptions: Index,
    cosmetics: Cosmetics,
    scriptlets: Vec<ScriptletRule>,
    stats: ParseStats,
}

impl Engine {
    pub fn new() -> Engine {
        Engine::default()
    }

    /// Builds an engine from one filter list.
    pub fn from_list(text: &str) -> Engine {
        let mut e = Engine::new();
        e.add_list(text);
        e
    }

    /// Parses a filter list and adds its rules. Returns the stats for this list alone.
    pub fn add_list(&mut self, text: &str) -> ParseStats {
        let before = self.stats.clone();
        for line in text.lines() {
            match parse_line(line) {
                Parsed::Skip => {}
                Parsed::Network(r) if r.exception => {
                    self.stats.exception += 1;
                    if r.types & (T_GENERICHIDE | T_ELEMHIDE | T_DOCUMENT) != 0 {
                        self.cosmetics.pages.push(r.clone());
                    }
                    if r.types & !(T_GENERICHIDE | T_ELEMHIDE) != 0 {
                        self.exceptions.add(r);
                    }
                }
                Parsed::Network(r) => {
                    self.stats.network += 1;
                    self.blocks.add(r);
                }
                Parsed::Cosmetic(c) => self.add_cosmetic(c),
                Parsed::Scriptlet(s) => {
                    self.stats.scriptlet += 1;
                    self.scriptlets.push(s);
                }
                Parsed::Unsupported { regex } => {
                    self.stats.unsupported += 1;
                    self.stats.unsupported_regex += usize::from(regex);
                }
                Parsed::Invalid => self.stats.invalid += 1,
            }
        }
        let s = &self.stats;
        ParseStats {
            network: s.network - before.network,
            exception: s.exception - before.exception,
            cosmetic: s.cosmetic - before.cosmetic,
            scriptlet: s.scriptlet - before.scriptlet,
            unsupported: s.unsupported - before.unsupported,
            unsupported_regex: s.unsupported_regex - before.unsupported_regex,
            invalid: s.invalid - before.invalid,
        }
    }

    fn add_cosmetic(&mut self, c: CosmeticRule) {
        let cs = &mut self.cosmetics;
        if c.exception {
            self.stats.exception += 1;
            cs.exceptions.push(c);
            return;
        }
        self.stats.cosmetic += 1;
        let id = cs.rules.len() as u32;
        if c.hosts_inc.is_empty() {
            cs.generic.push(id);
        } else {
            for h in &c.hosts_inc {
                cs.by_host.entry(h.clone()).or_default().push(id);
            }
        }
        cs.rules.push(c);
    }

    /// Totals over every list added so far.
    pub fn stats(&self) -> &ParseStats {
        &self.stats
    }

    /// Scriptlet rules that were parsed. They are stored but not executed yet.
    pub fn scriptlets(&self) -> &[ScriptletRule] {
        &self.scriptlets
    }

    /// Decides what to do with a request. `source_url` is the page making the request
    /// (empty for none, which counts as first-party).
    pub fn check<'a>(&'a self, request_url: &str, source_url: &str, ty: ResourceType) -> Verdict<'a> {
        let host = host_range(request_url);
        let req_host = host_of(request_url);
        let src_host = host_of(source_url);
        let third_party =
            !src_host.is_empty() && registrable_domain(&req_host) != registrable_domain(&src_host);
        let lower = request_url.to_ascii_lowercase();
        let toks = url_tokens(&lower);
        let ctx = Ctx { url: request_url, lower, host, src_host, third_party, type_bit: ty.bit() };

        let mut hit: Option<&NetworkRule> = None;
        self.blocks.scan(&ctx, &toks, &mut |r| {
            if r.important || hit.is_none() {
                hit = Some(r);
            }
            r.important
        });
        let Some(block) = hit else {
            return Verdict { decision: Decision::NoMatch, rule: None };
        };
        if block.important {
            return Verdict { decision: Decision::Block, rule: Some(&block.text) };
        }
        let mut allow: Option<&NetworkRule> = None;
        self.exceptions.scan(&ctx, &toks, &mut |r| {
            allow = Some(r);
            true
        });
        match allow {
            Some(a) => Verdict { decision: Decision::Allow, rule: Some(&a.text) },
            None => Verdict { decision: Decision::Block, rule: Some(&block.text) },
        }
    }

    /// CSS selectors to hide on `hostname`: generic plus host-specific, minus exceptions.
    pub fn cosmetic_selectors(&self, hostname: &str) -> Vec<&str> {
        let host = hostname.trim_end_matches('.').to_ascii_lowercase();
        let cs = &self.cosmetics;
        let mut ids: Vec<u32> = cs.generic.clone();
        let mut suffix = host.as_str();
        loop {
            if let Some(v) = cs.by_host.get(suffix) {
                ids.extend(v);
            }
            match suffix.find('.') {
                Some(i) => suffix = &suffix[i + 1..],
                None => break,
            }
        }
        let mut out: Vec<&str> = Vec::new();
        for id in ids {
            let r = &cs.rules[id as usize];
            if !host_applies(&host, &r.hosts_inc, &r.hosts_exc) {
                continue;
            }
            let sel = r.selector.as_str();
            let excepted = cs
                .exceptions
                .iter()
                .any(|x| x.selector == sel && host_applies(&host, &x.hosts_inc, &x.hosts_exc));
            if !excepted && !out.contains(&sel) {
                out.push(sel);
            }
        }
        out
    }

    pub(crate) fn block_rules(&self) -> &[NetworkRule] {
        &self.blocks.rules
    }

    pub(crate) fn cosmetics(&self) -> &Cosmetics {
        &self.cosmetics
    }

    pub(crate) fn exception_rules(&self) -> &[NetworkRule] {
        &self.exceptions.rules
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ResourceType::*;

    const SRC: &str = "https://news.example.org/story";

    fn d(e: &Engine, url: &str, src: &str, t: ResourceType) -> Decision {
        e.check(url, src, t).decision
    }

    #[test]
    fn domain_anchor_and_separator() {
        let e = Engine::from_list("||ads.example.com^");
        assert_eq!(d(&e, "https://ads.example.com/x.js", SRC, Script), Decision::Block);
        assert_eq!(d(&e, "https://ads.example.com", SRC, Script), Decision::Block);
        assert_eq!(d(&e, "https://sub.ads.example.com/x", SRC, Image), Decision::Block);
        assert_eq!(d(&e, "https://ads.example.com.evil.net/x", SRC, Image), Decision::NoMatch);
        assert_eq!(d(&e, "https://notads.example.com/x", SRC, Image), Decision::NoMatch);
        assert_eq!(d(&e, "https://safe.com/?u=ads.example.com", SRC, Image), Decision::NoMatch);
    }

    #[test]
    fn substring_wildcard_and_anchors() {
        let e = Engine::from_list("/banner/*/img\n|https://start.com/\n.gif|\n/ads/*.js\n");
        assert_eq!(d(&e, "https://a.com/banner/300/img", SRC, Image), Decision::Block);
        assert_eq!(d(&e, "https://a.com/banner/img", SRC, Image), Decision::NoMatch);
        assert_eq!(d(&e, "https://start.com/p", SRC, Image), Decision::Block);
        assert_eq!(d(&e, "https://x.start.com/p", SRC, Image), Decision::NoMatch);
        assert_eq!(d(&e, "https://a.com/p.gif", SRC, Image), Decision::Block);
        assert_eq!(d(&e, "https://a.com/p.gif?x", SRC, Image), Decision::NoMatch);
        assert_eq!(d(&e, "https://a.com/ads/x/y.js", SRC, Script), Decision::Block);
    }

    #[test]
    fn caret_matches_end_and_separators_only() {
        let e = Engine::from_list("/track^");
        assert_eq!(d(&e, "https://a.com/track", SRC, Image), Decision::Block);
        assert_eq!(d(&e, "https://a.com/track?x=1", SRC, Image), Decision::Block);
        assert_eq!(d(&e, "https://a.com/tracker", SRC, Image), Decision::NoMatch);
        assert_eq!(d(&e, "https://a.com/track.js", SRC, Image), Decision::NoMatch);
    }

    #[test]
    fn case_sensitivity() {
        let e = Engine::from_list("/AdFrame/");
        assert_eq!(d(&e, "https://a.com/adframe/", SRC, Image), Decision::Block);
        let e = Engine::from_list("/ExactX$match-case");
        assert_eq!(d(&e, "https://a.com/ExactX", SRC, Image), Decision::Block);
        assert_eq!(d(&e, "https://a.com/exactx", SRC, Image), Decision::NoMatch);
    }

    #[test]
    fn resource_types() {
        let e = Engine::from_list("||a.com^$script\n||b.com^$~image\n||c.com^$document");
        assert_eq!(d(&e, "https://a.com/x", SRC, Script), Decision::Block);
        assert_eq!(d(&e, "https://a.com/x", SRC, Image), Decision::NoMatch);
        assert_eq!(d(&e, "https://b.com/x", SRC, Image), Decision::NoMatch);
        assert_eq!(d(&e, "https://b.com/x", SRC, Script), Decision::Block);
        assert_eq!(d(&e, "https://c.com/x", SRC, Document), Decision::Block);
        assert_eq!(d(&e, "https://c.com/x", SRC, Script), Decision::NoMatch);
        // no type option: everything but top-level documents
        let e = Engine::from_list("||d.com^");
        assert_eq!(d(&e, "https://d.com/", SRC, Document), Decision::NoMatch);
        assert_eq!(d(&e, "https://d.com/", SRC, SubDocument), Decision::Block);
    }

    #[test]
    fn third_party_logic() {
        let e = Engine::from_list("||t.example.org^$third-party\n||f.example.org/p^$first-party");
        // same registrable domain: first-party even across subdomains
        assert_eq!(d(&e, "https://t.example.org/x", SRC, Image), Decision::NoMatch);
        assert_eq!(d(&e, "https://t.example.org/x", "https://other.com/", Image), Decision::Block);
        assert_eq!(d(&e, "https://f.example.org/p?1", SRC, Image), Decision::Block);
        assert_eq!(d(&e, "https://f.example.org/p?1", "https://other.com/", Image), Decision::NoMatch);
        // multi-part suffix: a.co.uk vs b.co.uk are different parties
        let e = Engine::from_list("||x.co.uk^$third-party");
        assert_eq!(d(&e, "https://x.co.uk/a", "https://y.co.uk/", Image), Decision::Block);
        assert_eq!(d(&e, "https://x.co.uk/a", "https://www.x.co.uk/", Image), Decision::NoMatch);
        // no source page counts as first-party
        assert_eq!(d(&e, "https://x.co.uk/a", "", Image), Decision::NoMatch);
    }

    #[test]
    fn domain_option_include_exclude() {
        let e = Engine::from_list("||ad.net^$domain=a.com|~b.a.com");
        let t = |src: &str| d(&e, "https://ad.net/x", src, Image);
        assert_eq!(t("https://a.com/"), Decision::Block);
        assert_eq!(t("https://c.a.com/"), Decision::Block);
        assert_eq!(t("https://b.a.com/"), Decision::NoMatch);
        assert_eq!(t("https://x.b.a.com/"), Decision::NoMatch);
        assert_eq!(t("https://other.com/"), Decision::NoMatch);
        assert_eq!(t("https://nota.com/"), Decision::NoMatch);
        let e = Engine::from_list("||ad.net^$domain=~a.com");
        assert_eq!(d(&e, "https://ad.net/x", "https://a.com/", Image), Decision::NoMatch);
        assert_eq!(d(&e, "https://ad.net/x", "https://z.com/", Image), Decision::Block);
    }

    #[test]
    fn exceptions_and_important() {
        let e = Engine::from_list("||ads.com^\n@@||ads.com/ok^\n||trk.com^$important\n@@||trk.com^");
        let v = e.check("https://ads.com/ok/1", SRC, Image);
        assert_eq!((v.decision, v.rule), (Decision::Allow, Some("@@||ads.com/ok^")));
        let v = e.check("https://ads.com/bad", SRC, Image);
        assert_eq!((v.decision, v.rule), (Decision::Block, Some("||ads.com^")));
        let v = e.check("https://trk.com/p", SRC, Image);
        assert_eq!((v.decision, v.rule), (Decision::Block, Some("||trk.com^$important")));
        let v = e.check("https://fine.com/", SRC, Image);
        assert_eq!((v.decision, v.rule), (Decision::NoMatch, None));
        // an exception alone blocks nothing
        let e = Engine::from_list("@@||only.com^");
        assert_eq!(d(&e, "https://only.com/", SRC, Image), Decision::NoMatch);
    }

    #[test]
    fn important_beats_earlier_normal_match() {
        let e = Engine::from_list("||x.com^\n||x.com/p^$important\n@@||x.com^");
        let v = e.check("https://x.com/p", SRC, Image);
        assert_eq!((v.decision, v.rule), (Decision::Block, Some("||x.com/p^$important")));
        assert_eq!(d(&e, "https://x.com/q", SRC, Image), Decision::Allow);
    }

    #[test]
    fn rules_without_tokens_use_fallback() {
        let e = Engine::from_list("*^$third-party,script\n/a*b");
        assert_eq!(d(&e, "https://z.com/q", "https://y.com/", Script), Decision::Block);
        assert_eq!(d(&e, "https://z.com/q", SRC, Image), Decision::NoMatch);
    }

    #[test]
    fn stats_count_each_bucket() {
        let list = "[Adblock Plus 2.0]\n! comment\n||a.com^\n@@||b.com^\n##.ad\nx.com#@#.ad\n\
                    x.com##+js(abort-on-property-read, foo)\n/ads\\d+/\n||c.com^$nonsense\n||\nx.com##.a:has-text(Ad)\n";
        let mut e = Engine::new();
        let s = e.add_list(list);
        assert_eq!(
            s,
            ParseStats { network: 1, exception: 2, cosmetic: 1, scriptlet: 1, unsupported: 3, unsupported_regex: 1, invalid: 1 }
        );
        assert_eq!(e.stats(), &s);
        assert_eq!(e.scriptlets().len(), 1);
        let s2 = e.add_list("||d.com^");
        assert_eq!(s2.network, 1);
        assert_eq!(e.stats().network, 2);
    }

    #[test]
    fn cosmetic_lookup() {
        let e = Engine::from_list(
            "##.ad\n##.banner\nexample.com##.promo\nexample.com,~shop.example.com##.coupon\n\
             ~example.com##.not-here\nexample.com#@#.banner\nother.net#@#.ad\nonly.org##.only\n",
        );
        let mut s = e.cosmetic_selectors("www.example.com");
        s.sort();
        assert_eq!(s, [".ad", ".coupon", ".promo"]);
        let mut s = e.cosmetic_selectors("shop.example.com");
        s.sort();
        assert_eq!(s, [".ad", ".promo"]);
        let mut s = e.cosmetic_selectors("other.net");
        s.sort();
        assert_eq!(s, [".banner", ".not-here"]);
        let mut s = e.cosmetic_selectors("only.org");
        s.sort();
        assert_eq!(s, [".ad", ".banner", ".not-here", ".only"]);
        assert!(!e.cosmetic_selectors("example.org").contains(&".promo"));
    }
}
