//! Filter list line parser.

/// Resource type of a request, as named by filter options.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResourceType {
    Script,
    Image,
    Stylesheet,
    XmlHttpRequest,
    SubDocument,
    Font,
    Media,
    WebSocket,
    Ping,
    Other,
    Document,
}

impl ResourceType {
    pub(crate) fn bit(self) -> u16 {
        1 << (self as u16)
    }

    fn from_name(n: &str) -> Option<ResourceType> {
        Some(match n {
            "script" => Self::Script,
            "image" => Self::Image,
            "stylesheet" | "css" => Self::Stylesheet,
            "xmlhttprequest" | "xhr" => Self::XmlHttpRequest,
            "subdocument" | "frame" => Self::SubDocument,
            "font" => Self::Font,
            "media" => Self::Media,
            "websocket" => Self::WebSocket,
            "ping" => Self::Ping,
            "other" => Self::Other,
            "document" | "doc" => Self::Document,
            _ => return None,
        })
    }
}

pub(crate) const T_DOCUMENT: u16 = 1 << (ResourceType::Document as u16);
pub(crate) const T_SUBDOCUMENT: u16 = 1 << (ResourceType::SubDocument as u16);
/// Not request types: an exception with one of these switches element hiding off on the pages it matches,
/// the rules for every site (`generichide`) or all of them (`elemhide`).
pub(crate) const T_GENERICHIDE: u16 = 1 << 11;
pub(crate) const T_ELEMHIDE: u16 = 1 << 12;
/// Rules without type options apply to everything except top-level documents.
pub(crate) const DEFAULT_TYPES: u16 = ((1 << 11) - 1) & !T_DOCUMENT;

/// A parsed network (request blocking or exception) rule.
#[derive(Debug, Clone)]
pub struct NetworkRule {
    /// The original line.
    pub text: String,
    pub exception: bool,
    /// Pattern body with anchors removed (lowercased unless `match_case`).
    pub pattern: String,
    pub anchor_start: bool,
    pub anchor_end: bool,
    pub anchor_domain: bool,
    pub match_case: bool,
    /// Bit set of [`ResourceType`] values the rule applies to.
    pub types: u16,
    /// `Some(true)` third-party only, `Some(false)` first-party only.
    pub third_party: Option<bool>,
    pub domains_inc: Vec<String>,
    pub domains_exc: Vec<String>,
    pub important: bool,
}

/// An element hiding rule (`example.com##.ad` or `#@#` exception).
#[derive(Debug, Clone)]
pub struct CosmeticRule {
    pub hosts_inc: Vec<String>,
    pub hosts_exc: Vec<String>,
    pub selector: String,
    pub exception: bool,
}

/// A scriptlet injection rule (`example.com##+js(name, arg)`). Stored, not run yet.
#[derive(Debug, Clone)]
pub struct ScriptletRule {
    pub hosts_inc: Vec<String>,
    pub hosts_exc: Vec<String>,
    /// Text between `+js(` and the closing `)`.
    pub body: String,
    pub exception: bool,
}

/// Counts of what a parse saw. Every non-comment line lands in exactly one bucket.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ParseStats {
    /// Network blocking rules accepted.
    pub network: usize,
    /// Exception rules accepted (network `@@` and cosmetic `#@#`).
    pub exception: usize,
    /// Cosmetic hiding rules accepted.
    pub cosmetic: usize,
    /// Scriptlet rules stored (not executed).
    pub scriptlet: usize,
    /// Valid but unsupported lines (regex rules, unknown options, procedural cosmetics).
    pub unsupported: usize,
    /// Of `unsupported`, how many were regex rules.
    pub unsupported_regex: usize,
    /// Malformed lines.
    pub invalid: usize,
}

pub(crate) enum Parsed {
    Skip,
    Network(NetworkRule),
    Cosmetic(CosmeticRule),
    Scriptlet(ScriptletRule),
    Unsupported { regex: bool },
    Invalid,
}

const UNSUPPORTED_MARKERS: &[&str] = &["#@?#", "#@$#", "#?#", "#$#", "#%#"];
const PROCEDURAL: &[&str] = &[
    ":has-text(", ":xpath(", ":matches-css", ":upward(", ":remove(", ":style(", ":-abp-",
    ":contains(", ":min-text-length(", ":watch-attr(", ":others(", ":nth-ancestor(",
    ":matches-attr(", ":matches-path(", ":matches-media(", ":not(:has-text",
];

pub(crate) fn parse_line(line: &str) -> Parsed {
    let line = line.trim();
    if line.is_empty() || line.starts_with('!') || (line.starts_with('[') && line.ends_with(']')) {
        return Parsed::Skip;
    }
    if let Some(p) = parse_cosmetic(line) {
        return p;
    }
    parse_network(line)
}

fn host_list(s: &str) -> (Vec<String>, Vec<String>) {
    let (mut inc, mut exc) = (Vec::new(), Vec::new());
    for h in s.split(',').map(str::trim).filter(|h| !h.is_empty()) {
        match h.strip_prefix('~') {
            Some(x) => exc.push(x.to_ascii_lowercase()),
            None => inc.push(h.to_ascii_lowercase()),
        }
    }
    (inc, exc)
}

fn parse_cosmetic(line: &str) -> Option<Parsed> {
    for (i, _) in line.match_indices('#') {
        let rest = &line[i..];
        let left = &line[..i];
        if !left.chars().all(|c| c.is_ascii_alphanumeric() || ".-_,~*".contains(c)) {
            return None;
        }
        let (marker, exception) = if rest.starts_with("#@#") {
            ("#@#", true)
        } else if rest.starts_with("##") {
            ("##", false)
        } else if UNSUPPORTED_MARKERS.iter().any(|m| rest.starts_with(m)) {
            return Some(Parsed::Unsupported { regex: false });
        } else {
            continue;
        };
        let sel = rest[marker.len()..].trim();
        if sel.is_empty() {
            return Some(Parsed::Invalid);
        }
        let (hosts_inc, hosts_exc) = host_list(left);
        if let Some(body) = sel.strip_prefix("+js(").and_then(|s| s.strip_suffix(')')) {
            return Some(Parsed::Scriptlet(ScriptletRule {
                hosts_inc,
                hosts_exc,
                body: body.to_string(),
                exception,
            }));
        }
        if sel.starts_with('^') || PROCEDURAL.iter().any(|p| sel.contains(p)) {
            return Some(Parsed::Unsupported { regex: false });
        }
        return Some(Parsed::Cosmetic(CosmeticRule {
            hosts_inc,
            hosts_exc,
            selector: sel.to_string(),
            exception,
        }));
    }
    None
}

fn parse_network(line: &str) -> Parsed {
    let mut s = line;
    let mut exception = false;
    if let Some(r) = s.strip_prefix("@@") {
        exception = true;
        s = r;
    }
    let (pat, opts) = match s.rfind('$') {
        Some(i) if !s[i + 1..].contains('/') => (&s[..i], Some(&s[i + 1..])),
        _ => (s, None),
    };

    let mut rule = NetworkRule {
        text: line.to_string(),
        exception,
        pattern: String::new(),
        anchor_start: false,
        anchor_end: false,
        anchor_domain: false,
        match_case: false,
        types: DEFAULT_TYPES,
        third_party: None,
        domains_inc: Vec::new(),
        domains_exc: Vec::new(),
        important: false,
    };
    let (mut inc, mut exc) = (0u16, 0u16);
    if let Some(opts) = opts {
        for o in opts.split(',').map(str::trim).filter(|o| !o.is_empty()) {
            let (neg, name) = match o.strip_prefix('~') {
                Some(n) => (true, n),
                None => (false, o),
            };
            let lname = name.to_ascii_lowercase();
            if let Some(list) = lname.strip_prefix("domain=") {
                for d in list.split('|').filter(|d| !d.is_empty()) {
                    match d.strip_prefix('~') {
                        Some(x) => rule.domains_exc.push(x.to_string()),
                        None => rule.domains_inc.push(d.to_string()),
                    }
                }
                continue;
            }
            match lname.as_str() {
                "third-party" | "3p" => rule.third_party = Some(!neg),
                "first-party" | "1p" => rule.third_party = Some(neg),
                "match-case" if !neg => rule.match_case = true,
                "important" if !neg => rule.important = true,
                "generichide" | "ghide" if exception && !neg => inc |= T_GENERICHIDE,
                "elemhide" | "ehide" if exception && !neg => inc |= T_ELEMHIDE,
                n => match ResourceType::from_name(n) {
                    Some(t) if neg => exc |= t.bit(),
                    Some(t) => inc |= t.bit(),
                    None => return Parsed::Unsupported { regex: false },
                },
            }
        }
    }
    rule.types = (if inc == 0 { DEFAULT_TYPES } else { inc }) & !exc;

    let mut p = pat;
    if p.len() >= 2 && p.starts_with('/') && p.ends_with('/') {
        let inner = &p[1..p.len() - 1];
        if !inner.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') {
            return Parsed::Unsupported { regex: true };
        }
        p = inner; // a regex of plain characters is just a substring match
    } else {
        if let Some(r) = p.strip_prefix("||") {
            rule.anchor_domain = true;
            p = r;
        } else if let Some(r) = p.strip_prefix('|') {
            rule.anchor_start = true;
            p = r;
        }
        if let Some(r) = p.strip_suffix('|') {
            rule.anchor_end = true;
            p = r;
        }
        if !rule.anchor_start && !rule.anchor_domain {
            p = p.trim_start_matches('*');
        }
        if !rule.anchor_end {
            p = p.trim_end_matches('*');
        }
    }
    if p.chars().any(char::is_whitespace) || (p.is_empty() && (opts.is_none() || rule.anchor_domain)) {
        return Parsed::Invalid;
    }
    rule.pattern = if rule.match_case { p.to_string() } else { p.to_ascii_lowercase() };
    Parsed::Network(rule)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn net(l: &str) -> NetworkRule {
        match parse_line(l) {
            Parsed::Network(r) => r,
            _ => panic!("not a network rule: {l}"),
        }
    }

    #[test]
    fn skips_comments_headers_blank() {
        for l in ["", "   ", "! Title: x", "[Adblock Plus 2.0]"] {
            assert!(matches!(parse_line(l), Parsed::Skip), "{l}");
        }
    }

    #[test]
    fn anchors_and_wildcards() {
        let r = net("||ads.example.com^");
        assert!(r.anchor_domain && !r.anchor_start && r.pattern == "ads.example.com^");
        let r = net("|https://x.com/a|");
        assert!(r.anchor_start && r.anchor_end && r.pattern == "https://x.com/a");
        let r = net("/banners/*");
        assert_eq!(r.pattern, "/banners/");
        assert!(!r.exception);
        assert!(net("@@||good.com^").exception);
    }

    #[test]
    fn type_options() {
        assert_eq!(net("||a.com^$script,image").types, ResourceType::Script.bit() | ResourceType::Image.bit());
        assert_eq!(net("||a.com^$~script").types, DEFAULT_TYPES & !ResourceType::Script.bit());
        assert_eq!(net("||a.com^$document").types, T_DOCUMENT);
        assert_eq!(net("||a.com^$xhr").types, ResourceType::XmlHttpRequest.bit());
        assert_eq!(net("||a.com^").types, DEFAULT_TYPES);
    }

    #[test]
    fn party_and_flags() {
        assert_eq!(net("||a.com^$third-party").third_party, Some(true));
        assert_eq!(net("||a.com^$3p").third_party, Some(true));
        assert_eq!(net("||a.com^$~third-party").third_party, Some(false));
        assert_eq!(net("||a.com^$first-party").third_party, Some(false));
        assert_eq!(net("||a.com^$1p").third_party, Some(false));
        assert_eq!(net("||a.com^$~1p").third_party, Some(true));
        let r = net("||a.com^$match-case,important");
        assert!(r.match_case && r.important);
    }

    #[test]
    fn domain_option() {
        let r = net("||a.com^$domain=x.com|~y.x.com");
        assert_eq!(r.domains_inc, ["x.com"]);
        assert_eq!(r.domains_exc, ["y.x.com"]);
    }

    #[test]
    fn unsupported_and_invalid() {
        assert!(matches!(parse_line("||a.com^$redirect=noop.js"), Parsed::Unsupported { regex: false }));
        assert!(matches!(parse_line(r"/ads\d+/"), Parsed::Unsupported { regex: true }));
        assert!(matches!(parse_line("example.com#?#div:has(.x)"), Parsed::Unsupported { .. }));
        assert!(matches!(parse_line("example.com##div:has-text(Ad)"), Parsed::Unsupported { .. }));
        assert!(matches!(parse_line("||^"), Parsed::Network(_)));
        assert!(matches!(parse_line("||"), Parsed::Invalid));
        assert!(matches!(parse_line("a.com##"), Parsed::Invalid));
    }

    #[test]
    fn exceptions_that_stop_hiding() {
        assert_eq!(net("@@||a.com^$generichide").types, T_GENERICHIDE);
        assert_eq!(net("@@||a.com^$elemhide,script").types, T_ELEMHIDE | ResourceType::Script.bit());
        for l in ["||a.com^$generichide", "@@||a.com^$~elemhide"] {
            assert!(matches!(parse_line(l), Parsed::Unsupported { .. }), "{l}");
        }
    }

    #[test]
    fn plain_regex_is_substring() {
        let r = net("/banner/");
        assert_eq!(r.pattern, "banner");
    }

    #[test]
    fn cosmetic_and_scriptlets() {
        match parse_line("example.com,~sub.example.com##.ad-box") {
            Parsed::Cosmetic(c) => {
                assert_eq!(c.hosts_inc, ["example.com"]);
                assert_eq!(c.hosts_exc, ["sub.example.com"]);
                assert_eq!(c.selector, ".ad-box");
                assert!(!c.exception);
            }
            _ => panic!(),
        }
        match parse_line("##.ad") {
            Parsed::Cosmetic(c) => assert!(c.hosts_inc.is_empty()),
            _ => panic!(),
        }
        match parse_line("example.com#@#.ad") {
            Parsed::Cosmetic(c) => assert!(c.exception),
            _ => panic!(),
        }
        match parse_line("example.com##+js(set-constant, ads, false)") {
            Parsed::Scriptlet(s) => assert_eq!(s.body, "set-constant, ads, false"),
            _ => panic!(),
        }
    }
}
