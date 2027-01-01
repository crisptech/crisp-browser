//! Export of the rules as WebKit content rule lists (JSON): one for requests, one for hiding elements.

use crate::engine::Engine;
use crate::matcher::host_matches;
use crate::parse::{CosmeticRule, NetworkRule, ResourceType, DEFAULT_TYPES, T_DOCUMENT, T_ELEMHIDE, T_GENERICHIDE, T_SUBDOCUMENT};
use std::collections::{BTreeMap, HashMap};

/// How many rules made it into an export.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ExportStats {
    pub exported: usize,
    /// Rules WebKit cannot express (non-ASCII pattern, mixed include/exclude domains,
    /// only types without a WebKit equivalent; for hiding, an exception for part of a rule's sites).
    pub skipped: usize,
}

/// Escapes a string for use inside a JSON string literal (without the quotes).
fn json_escape(s: &str) -> String {
    let mut o = String::with_capacity(s.len() + 2);
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
            c if (c as u32) < 0x20 => o.push_str(&format!("\\u{:04x}", c as u32)),
            c => o.push(c),
        }
    }
    o
}

fn json_list(items: &[String]) -> String {
    let v: Vec<String> = items.iter().map(|s| format!("\"{}\"", json_escape(s))).collect();
    format!("[{}]", v.join(","))
}

/// WebKit `url-filter` regex for the rule's pattern, or None if inexpressible.
fn url_filter(r: &NetworkRule) -> Option<String> {
    if !r.pattern.is_ascii() {
        return None;
    }
    let mut s = String::new();
    if r.anchor_domain {
        s.push_str(r"^[^:]+:(//)?([^/]+\.)?");
    } else if r.anchor_start {
        s.push('^');
    }
    for c in r.pattern.chars() {
        match c {
            '*' => s.push_str(".*"),
            // WebKit has no alternation, so "separator or end of URL" becomes "separator".
            // WebKit always sees a path ("https://a.com/"), so the end case rarely matters.
            '^' => s.push_str("[^a-zA-Z0-9_.%-]"),
            '.' | '+' | '?' | '(' | ')' | '[' | ']' | '{' | '}' | '|' | '\\' | '$' => {
                s.push('\\');
                s.push(c);
            }
            c => s.push(c),
        }
    }
    if r.anchor_end {
        s.push('$');
    }
    if s.is_empty() {
        s.push_str(".*");
    }
    Some(s)
}

/// WebKit resource-type names (and optional load-context) for a type mask.
/// Mapping follows WebKit's documented names; it has not been run against a live WebKit yet.
fn types_json(mask: u16) -> Option<(Option<String>, Option<&'static str>)> {
    if mask == DEFAULT_TYPES {
        return Some((None, None)); // omitted: see to_webkit_json docs
    }
    if mask == T_SUBDOCUMENT {
        return Some((Some(r#"["document"]"#.to_string()), Some(r#"["child-frame"]"#)));
    }
    use ResourceType::*;
    let map: &[(ResourceType, &[&str])] = &[
        (Script, &["script"]),
        (Image, &["image", "svg-document"]),
        (Stylesheet, &["style-sheet"]),
        (XmlHttpRequest, &["raw", "fetch"]),
        (Font, &["font"]),
        (Media, &["media"]),
        (WebSocket, &["websocket"]),
        (Ping, &["ping"]),
        (Other, &["other"]),
        (Document, &["document"]),
    ];
    let names: Vec<String> = map
        .iter()
        .filter(|(t, _)| mask & t.bit() != 0)
        .flat_map(|(_, n)| n.iter().map(|s| s.to_string()))
        .collect();
    if names.is_empty() {
        return None;
    }
    Some((Some(json_list(&names)), None))
}

fn rule_json(r: &NetworkRule) -> Option<String> {
    let filter = url_filter(r)?;
    let (types, ctx) = types_json(r.types)?;
    if !r.domains_inc.is_empty() && !r.domains_exc.is_empty() {
        return None;
    }
    let mut t = format!("\"url-filter\":\"{}\"", json_escape(&filter));
    if r.match_case {
        t.push_str(",\"url-filter-is-case-sensitive\":true");
    }
    if let Some(ty) = types {
        t.push_str(&format!(",\"resource-type\":{ty}"));
    }
    match r.third_party {
        Some(true) => t.push_str(",\"load-type\":[\"third-party\"]"),
        Some(false) => t.push_str(",\"load-type\":[\"first-party\"]"),
        None => {}
    }
    if let Some(c) = ctx {
        t.push_str(&format!(",\"load-context\":{c}"));
    }
    let wild = |ds: &[String]| ds.iter().map(|d| format!("*{d}")).collect::<Vec<_>>();
    if !r.domains_inc.is_empty() {
        t.push_str(&format!(",\"if-domain\":{}", json_list(&wild(&r.domains_inc))));
    } else if !r.domains_exc.is_empty() {
        t.push_str(&format!(",\"unless-domain\":{}", json_list(&wild(&r.domains_exc))));
    }
    let action = if r.exception { "ignore-previous-rules" } else { "block" };
    Some(format!("{{\"trigger\":{{{t}}},\"action\":{{\"type\":\"{action}\"}}}}"))
}

/// The addresses of a host and those below it. "example.*" stands for every ending.
fn host_filter(host: &str) -> String {
    let (name, end) = match host.strip_suffix(".*") {
        Some(n) => (n, r"\.[^/:]+"),
        None => (host, ""),
    };
    format!(r"^[^:]+://([^/]+\.)?{}{end}[:/]", name.replace('.', r"\."))
}

/// The condition of a hiding rule, None when WebKit cannot express it. `exceptions` are those for its selector.
/// The inner None: it applies everywhere.
fn hiding_condition(r: &CosmeticRule, exceptions: &[&CosmeticRule]) -> Option<Option<String>> {
    // An exception with an "all but" list, or for every site: rather hide too little.
    if exceptions.iter().any(|x| x.hosts_inc.is_empty() || !x.hosts_exc.is_empty()) {
        return None;
    }
    let mut not: Vec<&str> = r.hosts_exc.iter().chain(exceptions.iter().flat_map(|x| &x.hosts_inc)).map(String::as_str).collect();
    not.sort();
    not.dedup();
    let (word, mut hosts) = if r.hosts_inc.is_empty() {
        if not.is_empty() {
            return Some(None);
        }
        ("unless", not)
    } else {
        let on: Vec<&str> = r.hosts_inc.iter().map(String::as_str).filter(|h| !not.iter().any(|n| host_matches(h, n))).collect();
        // One trigger cannot say "this site, but not that part of it".
        if on.is_empty() || not.iter().any(|n| on.iter().any(|h| host_matches(n, h))) {
            return None;
        }
        ("if", on)
    };
    hosts.sort();
    hosts.dedup();
    if hosts.iter().any(|h| !h.is_ascii() || h.trim_end_matches(".*").contains('*')) {
        return None;
    }
    Some(Some(if hosts.iter().any(|h| h.ends_with(".*")) {
        format!("\"{word}-top-url\":{}", json_list(&hosts.iter().map(|h| host_filter(h)).collect::<Vec<_>>()))
    } else {
        format!("\"{word}-domain\":{}", json_list(&hosts.iter().map(|h| format!("*{h}")).collect::<Vec<_>>()))
    }))
}

fn hiding_json(trigger: &str, selector: &str) -> String {
    format!(
        "{{\"trigger\":{{\"url-filter\":\".*\"{trigger}}},\"action\":{{\"type\":\"css-display-none\",\"selector\":\"{}\"}}}}",
        json_escape(selector)
    )
}

/// Tests of the attributes of one element, the last one a selector asks about: `a[href^="https://ad."][href*="id="] > img`.
#[derive(Clone, Copy)]
struct AttributeTests<'a> {
    before: &'a str,
    attribute: &'a str,
    /// How the attribute begins, if that is the first test.
    beginning: Option<&'a str>,
    /// All the tests, and those after the beginning.
    all: &'a str,
    others: &'a str,
    after: &'a str,
}

/// Takes a selector apart if it is no more than such tests; `None` for anything more involved.
fn attribute_tests(selector: &str) -> Option<AttributeTests<'_>> {
    let name = |s: &str| s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
    let start = selector.find('[')?;
    let (before, mut rest) = selector.split_at(start);
    let (mut first, mut others) = (None, "");
    while let Some(test) = rest.strip_prefix('[') {
        let (attribute, value) = test.split_once("=\"")?;
        let operator = attribute.bytes().last().filter(|b| b"^$*".contains(b));
        let attribute = &attribute[..attribute.len() - operator.is_some() as usize];
        let (value, next) = value.split_once("\"]")?;
        if attribute.is_empty() || !name(attribute) || value.is_empty() || !value.bytes().all(|b| (b' '..=b'~').contains(&b) && b != b'"' && b != b'\\') {
            return None;
        }
        if first.is_none() {
            (first, others) = (Some((attribute, (operator == Some(b'^')).then_some(value))), next);
        }
        rest = next;
    }
    let (attribute, beginning) = first?;
    (name(before) && matches!(rest, "" | " > img" | " img")).then(|| AttributeTests {
        before,
        attribute,
        beginning,
        all: &selector[start..selector.len() - rest.len()],
        others: &others[..others.len() - rest.len()],
        after: rest,
    })
}

/// Tests that together say "one of these", for sorted pairs of how the attribute begins and what else is asked. EasyList has more
/// than 200 such rules for links alone, and every link on a page was compared with each of them. Pairs that share a beginning are
/// asked for that first.
fn beginning_tests(attribute: &str, pairs: &[(&str, &str)], shared: usize) -> Vec<String> {
    let test = |v: &str, others: &str| format!("[{attribute}^=\"{v}\"]{others}");
    let mut out = Vec::new();
    let mut rest = pairs;
    while let Some(&(first, others)) = rest.first() {
        let Some(next) = first.as_bytes().get(shared) else {
            out.push(test(first, others));
            // Without more to ask, one that ends here covers all that go on from it.
            if others.is_empty() {
                return out;
            }
            rest = &rest[1..];
            continue;
        };
        let n = rest.iter().take_while(|(v, _)| v.as_bytes().get(shared) == Some(next)).count();
        let (group, later) = rest.split_at(n);
        rest = later;
        if n < 3 {
            out.extend(group.iter().map(|(v, o)| test(v, o)));
            continue;
        }
        let same = first.bytes().zip(group[n - 1].0.bytes()).take_while(|(a, b)| a == b).count();
        let inner = beginning_tests(attribute, group, same);
        out.push(if same == first.len() && others.is_empty() { test(first, "") } else { format!("{}:is({})", test(&first[..same], ""), inner.join(",")) });
    }
    out
}

/// The rules for every site that only test attributes, as few selectors that hide the same.
fn merge_attribute_tests(rules: &[AttributeTests]) -> Vec<String> {
    // By what is around the tests, then by the attribute: how it begins, and all other tests.
    type Tests<'a> = BTreeMap<&'a str, (Vec<(&'a str, &'a str)>, Vec<&'a str>)>;
    let mut places: BTreeMap<(&str, &str), Tests> = BTreeMap::new();
    for r in rules {
        let (beginnings, plain) = places.entry((r.before, r.after)).or_default().entry(r.attribute).or_default();
        match r.beginning {
            Some(value) => beginnings.push((value, r.others)),
            None => plain.push(r.all),
        }
    }
    let mut out = Vec::new();
    for ((before, after), attributes) in places {
        let mut everywhere = Vec::new();
        for (attribute, (mut beginnings, plain)) in attributes {
            beginnings.sort_unstable();
            beginnings.dedup();
            let mut tests: Vec<_> = beginning_tests(attribute, &beginnings, 0).into_iter().chain(plain.iter().map(ToString::to_string)).collect();
            // One rule for all of them is cheaper. WebKit looks rules up by the attribute they ask for, but not by one that SVG can
            // animate, or `style`: those it tries on every element, so they go together whatever they ask for.
            if matches!(attribute, "class" | "href" | "style") {
                everywhere.extend(tests);
            } else if tests.len() == 1 {
                out.push(format!("{before}{}{after}", tests.remove(0)));
            } else {
                out.push(format!("{before}[{attribute}]:is({}){after}", tests.join(",")));
            }
        }
        match everywhere.as_slice() {
            [] => {}
            [one] => out.push(format!("{before}{one}{after}")),
            more => out.push(format!("{before}:is({}){after}", more.join(","))),
        }
    }
    out
}

impl Engine {
    /// The element hiding rules as a content rule list of their own.
    ///
    /// The order carries meaning. First the rules for every site: WebKit makes one style sheet of those without a
    /// condition and shares it between pages. Then the pages where they must stay off (`$generichide`), then the
    /// rules for single sites, then the pages where nothing may be hidden. The conditions go by the address of the
    /// tab, also inside frames.
    pub fn to_webkit_hiding_json(&self) -> (String, ExportStats) {
        let c = self.cosmetics();
        let mut excepted: HashMap<&str, Vec<&CosmeticRule>> = HashMap::new();
        for x in &c.exceptions {
            excepted.entry(&x.selector).or_default().push(x);
        }
        let (mut everywhere, mut sites) = (Vec::new(), Vec::new());
        let mut attributes = Vec::new();
        let mut st = ExportStats::default();
        for r in &c.rules {
            let Some(condition) = hiding_condition(r, excepted.get(r.selector.as_str()).map_or(&[], Vec::as_slice)) else {
                st.skipped += 1;
                continue;
            };
            st.exported += 1;
            if let (None, Some(tests)) = (&condition, attribute_tests(&r.selector)) {
                attributes.push(tests);
                continue;
            }
            // Only a page's own load needs the conditional ones; the others would be looked at for every request.
            let trigger = condition.map_or(String::new(), |c| format!(",\"resource-type\":[\"document\"],{c}"));
            let rule = hiding_json(&trigger, &r.selector);
            if r.hosts_inc.is_empty() { &mut everywhere } else { &mut sites }.push(rule);
        }
        everywhere.extend(merge_attribute_tests(&attributes).iter().map(|selector| hiding_json("", selector)));
        let mut stops = |types: u16| {
            let mut out = Vec::new();
            for r in c.pages.iter().filter(|r| r.types & types != 0) {
                match url_filter(r).filter(|_| r.domains_inc.is_empty() && r.domains_exc.is_empty()) {
                    // For every request, not only the page's own: any of them can bring the shared style sheet.
                    Some(f) => {
                        out.push(format!("{{\"trigger\":{{\"url-filter\":\".*\",\"if-top-url\":[\"{}\"]}},\"action\":{{\"type\":\"ignore-previous-rules\"}}}}", json_escape(&f)));
                        st.exported += 1;
                    }
                    None => st.skipped += 1,
                }
            }
            out
        };
        let (no_general, nothing) = (stops(T_GENERICHIDE), stops(T_ELEMHIDE | T_DOCUMENT));
        let all: Vec<String> = [everywhere, no_general, sites, nothing].concat();
        (format!("[{}]", all.join(",")), st)
    }

    /// Network rules as a WebKit content rule list. See [`Engine::to_webkit_json_with_stats`].
    pub fn to_webkit_json(&self) -> String {
        self.to_webkit_json_with_stats().0
    }

    /// Exports network rules and counts those that could not be expressed.
    ///
    /// Order is normal blocks, then exceptions (`ignore-previous-rules`), then `important`
    /// blocks, which matches the engine's precedence. Rules without a type option omit
    /// `resource-type`, so unlike [`Engine::check`] they also apply to top-level navigations.
    /// A trailing `^` matches a separator only, not the bare end of the URL.
    pub fn to_webkit_json_with_stats(&self) -> (String, ExportStats) {
        let mut out = Vec::new();
        let mut st = ExportStats::default();
        let ordered = self
            .block_rules()
            .iter()
            .filter(|r| !r.important)
            .chain(self.exception_rules())
            .chain(self.block_rules().iter().filter(|r| r.important));
        for r in ordered {
            match rule_json(r) {
                Some(j) => {
                    out.push(j);
                    st.exported += 1;
                }
                None => st.skipped += 1,
            }
        }
        (format!("[{}]", out.join(",")), st)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escaper() {
        assert_eq!(json_escape("a\"b\\c\n\u{1}"), "a\\\"b\\\\c\\n\\u0001");
    }

    #[test]
    fn domain_anchor_rule() {
        let e = Engine::from_list("||ads.example.com^");
        assert_eq!(
            e.to_webkit_json(),
            r#"[{"trigger":{"url-filter":"^[^:]+:(//)?([^/]+\\.)?ads\\.example\\.com[^a-zA-Z0-9_.%-]"},"action":{"type":"block"}}]"#
        );
    }

    #[test]
    fn options_and_exception_order() {
        let e = Engine::from_list(
            "@@||a.com/ok$script\n||t.com^$third-party,image,domain=x.com|y.com\n/ad*.js|$match-case,~third-party\n",
        );
        let (j, st) = e.to_webkit_json_with_stats();
        assert_eq!(st, ExportStats { exported: 3, skipped: 0 });
        let want = concat!(
            r#"[{"trigger":{"url-filter":"^[^:]+:(//)?([^/]+\\.)?t\\.com[^a-zA-Z0-9_.%-]","resource-type":["image","svg-document"],"load-type":["third-party"],"if-domain":["*x.com","*y.com"]},"action":{"type":"block"}},"#,
            r#"{"trigger":{"url-filter":"/ad.*\\.js$","url-filter-is-case-sensitive":true,"load-type":["first-party"]},"action":{"type":"block"}},"#,
            r#"{"trigger":{"url-filter":"^[^:]+:(//)?([^/]+\\.)?a\\.com/ok","resource-type":["script"]},"action":{"type":"ignore-previous-rules"}}]"#,
        );
        assert_eq!(j, want);
    }

    #[test]
    fn important_goes_last_and_unless_domain() {
        let e = Engine::from_list("||i.com^$important\n@@||i.com^\n||b.com^$domain=~z.com\n");
        let j = e.to_webkit_json();
        let (b, ex, i) = (j.find("b\\\\.com").unwrap(), j.find("ignore-previous").unwrap(), j.find("i\\\\.com[^a-z").unwrap());
        assert!(b < ex);
        assert!(j.rfind("\"block\"").unwrap() > ex);
        assert!(i > 0);
        assert!(j.contains(r#""unless-domain":["*z.com"]"#));
    }

    #[test]
    fn subdocument_only_and_unexportable() {
        let e = Engine::from_list("||f.com^$subdocument\n||m.com^$domain=a.com|~b.a.com\n||é.com^\n");
        let (j, st) = e.to_webkit_json_with_stats();
        assert_eq!(st, ExportStats { exported: 1, skipped: 2 });
        assert!(j.contains(r#""resource-type":["document"],"load-context":["child-frame"]"#));
    }

    #[test]
    fn hiding_rules_in_order() {
        let e = Engine::from_list(
            "b.com,www.a.com##.site\n##.ad\n@@||quiet.com^$generichide\n##.promo\nshop.com#@#.promo\n@@||off.com/x$elemhide\n~c.com##.but\n",
        );
        let (j, st) = e.to_webkit_hiding_json();
        assert_eq!(st, ExportStats { exported: 6, skipped: 0 });
        let want = concat!(
            r#"[{"trigger":{"url-filter":".*"},"action":{"type":"css-display-none","selector":".ad"}},"#,
            r#"{"trigger":{"url-filter":".*","resource-type":["document"],"unless-domain":["*shop.com"]},"action":{"type":"css-display-none","selector":".promo"}},"#,
            r#"{"trigger":{"url-filter":".*","resource-type":["document"],"unless-domain":["*c.com"]},"action":{"type":"css-display-none","selector":".but"}},"#,
            r#"{"trigger":{"url-filter":".*","if-top-url":["^[^:]+:(//)?([^/]+\\.)?quiet\\.com[^a-zA-Z0-9_.%-]"]},"action":{"type":"ignore-previous-rules"}},"#,
            r#"{"trigger":{"url-filter":".*","resource-type":["document"],"if-domain":["*b.com","*www.a.com"]},"action":{"type":"css-display-none","selector":".site"}},"#,
            r#"{"trigger":{"url-filter":".*","if-top-url":["^[^:]+:(//)?([^/]+\\.)?off\\.com/x"]},"action":{"type":"ignore-previous-rules"}}]"#,
        );
        assert_eq!(j, want);
        // They stop hiding, not blocking.
        assert_eq!(e.to_webkit_json(), "[]");
    }

    #[test]
    fn hiding_exceptions_for_sites() {
        let one = |l: &str| Engine::from_list(l).to_webkit_hiding_json();
        // The site with the exception leaves the rule, the others stay.
        let (j, st) = one("a.com,b.com##.x\nb.com#@#.x\n");
        assert!(j.contains(r#""if-domain":["*a.com"]"#) && !j.contains("b.com"), "{j}");
        assert_eq!(st, ExportStats { exported: 1, skipped: 0 });
        // Nothing is hidden where WebKit cannot say it exactly.
        for l in ["a.com##.x\na.com#@#.x\n", "a.com##.x\nshop.a.com#@#.x\n", "a.com,~shop.a.com##.x\n", "##.x\n#@#.x\n", "a.*.com##.x\n"] {
            assert_eq!(one(l), ("[]".to_string(), ExportStats { exported: 0, skipped: 1 }), "{l}");
        }
        // Every ending of a name.
        let (j, _) = one("b.com,shop.*##a[href=\"/ad\"]\n");
        assert!(j.contains(r#""if-top-url":["^[^:]+://([^/]+\\.)?b\\.com[:/]","^[^:]+://([^/]+\\.)?shop\\.[^/:]+[:/]"]"#), "{j}");
        assert!(j.contains(r#""selector":"a[href=\"/ad\"]""#), "{j}");
    }

    #[test]
    fn attribute_tests_are_merged() {
        let merged = |selectors: &[&str]| merge_attribute_tests(&selectors.iter().map(|s| attribute_tests(s).expect(s)).collect::<Vec<_>>());
        // By their shared beginnings, and in one rule for the attributes WebKit would try on every element.
        assert_eq!(
            merged(&[
                r#"a[href^="https://b.com/"]"#, r#"a[href^="https://a.com/x"][href*="id="]"#, r#"a[href^="https://a.net/"]"#, r#"a[href^="https://a.org/"]"#,
                r#"a[href*="/go?"]"#, r#"[id^="ad-"]"#, r#"[id="ad"]"#, r#"a[href^="https://b.com/"] > img"#,
            ]),
            [
                r#"[id]:is([id^="ad-"],[id="ad"])"#,
                r#"a:is([href^="https://"]:is([href^="https://a."]:is([href^="https://a.com/x"][href*="id="],[href^="https://a.net/"],[href^="https://a.org/"]),[href^="https://b.com/"]),[href*="/go?"])"#,
                r#"a[href^="https://b.com/"] > img"#,
            ]
        );
        // What begins with a shorter one needs no test of its own, unless the shorter one asks for more.
        assert_eq!(merged(&[r#"[id^="ad-1"]"#, r#"[id^="ad"]"#, r#"[id^="ad-2"]"#, r#"[id^="b"]"#]), [r#"[id]:is([id^="ad"],[id^="b"])"#]);
        assert_eq!(
            merged(&[r#"[id^="ad-1"]"#, r#"[id^="ad"][class="x"]"#, r#"[id^="ad-2"]"#]),
            [r#"[id^="ad"]:is([id^="ad"][class="x"],[id^="ad-1"],[id^="ad-2"])"#]
        );
        for other in [r#"a[href^="/x" i]"#, "[data-ad]", r#".x[id^="a"]"#, r#"a[title="\"]"]"#, r#"a[href^="x"]:not(.y)"#, r#"a[href~="x"]"#, r#"a[href=""]"#, ".x", r#"p[id="a"] > b"#] {
            assert!(attribute_tests(other).is_none(), "{other}");
        }
        // Every rule still counts, and one with an exception for a site stays on its own.
        let (j, st) = Engine::from_list("##a[href^=\"//a\"]\n##a[href^=\"//b\"]\n##a[href^=\"//d\"]\nd.com#@#a[href^=\"//d\"]\n").to_webkit_hiding_json();
        assert_eq!(st, ExportStats { exported: 3, skipped: 0 });
        assert!(j.contains(r#""selector":"a:is([href^=\"//a\"],[href^=\"//b\"])""#) && j.contains(r#""unless-domain":["*d.com"]"#), "{j}");
    }

    #[test]
    fn empty_engine() {
        assert_eq!(Engine::new().to_webkit_hiding_json().0, "[]");
        assert_eq!(Engine::new().to_webkit_json(), "[]");
    }
}
