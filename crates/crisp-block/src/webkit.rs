//! Export of network rules as a WebKit content rule list (JSON).

use crate::engine::Engine;
use crate::parse::{NetworkRule, ResourceType, DEFAULT_TYPES, T_SUBDOCUMENT};

/// How many network rules made it into the export.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ExportStats {
    pub exported: usize,
    /// Rules WebKit cannot express (non-ASCII pattern, mixed include/exclude domains,
    /// only types without a WebKit equivalent).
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

impl Engine {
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
    fn empty_engine() {
        assert_eq!(Engine::new().to_webkit_json(), "[]");
    }
}
