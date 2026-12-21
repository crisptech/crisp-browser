//! Turns what the user typed in the address bar into a URL to load.

/// Search used when the address bar text is not a web address.
/// DuckDuckGo: no Google contact and no account needed.
pub const SEARCH_URL: &str = "https://duckduckgo.com/?q=";

/// Schemes that are loaded exactly as typed.
const SCHEMES: [&str; 6] = ["http://", "https://", "about:", "file:", "data:", "view-source:"];

/// Returns the URL to load for `input`, or `None` when there is nothing to load.
///
/// - A known scheme is kept as is.
/// - Something that looks like a host (`example.com`, `localhost:8080`, `10.0.0.1/x`) gets
///   `https://`, or `http://` for local addresses.
/// - Anything else becomes a search.
pub fn resolve(input: &str) -> Option<String> {
    let text = input.trim();
    if text.is_empty() {
        return None;
    }
    let lower = text.to_ascii_lowercase();
    if SCHEMES.iter().any(|s| lower.starts_with(s)) {
        return Some(text.to_string());
    }
    if !text.contains(char::is_whitespace) {
        let host = text.split(['/', '?', '#']).next().unwrap_or("");
        let name = host.rsplit_once(':').map_or(host, |(h, port)| {
            if !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit()) { h } else { host }
        });
        let name = name.to_ascii_lowercase();
        if is_local(&name) {
            return Some(format!("http://{text}"));
        }
        if looks_like_host(&name) {
            return Some(format!("https://{text}"));
        }
    }
    Some(format!("{SEARCH_URL}{}", encode_query(text)))
}

fn is_local(name: &str) -> bool {
    name == "localhost" || name.ends_with(".localhost") || name == "127.0.0.1" || name == "[::1]"
}

fn looks_like_host(name: &str) -> bool {
    let labels: Vec<&str> = name.split('.').collect();
    if labels.len() < 2 || labels.iter().any(|l| l.is_empty()) {
        return false;
    }
    let ok_label = |l: &&str| l.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
    if !labels.iter().all(ok_label) {
        return false;
    }
    // The last label must be a name (com, org, uk) or the whole thing an IPv4 address.
    let tld = labels[labels.len() - 1];
    let ipv4 = labels.len() == 4 && labels.iter().all(|l| l.parse::<u8>().is_ok());
    ipv4 || tld.bytes().all(|b| b.is_ascii_alphabetic())
}

/// Form encoding for a search query: unreserved bytes kept, space as `+`, the rest `%XX`.
fn encode_query(text: &str) -> String {
    let mut out = String::with_capacity(text.len() * 3);
    for b in text.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => out.push(b as char),
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// The site an address belongs to, as "example.com" or "localhost:3000", for windows that name who
/// is asking. None for a page that is not from a site.
pub fn site(url: &str) -> Option<&str> {
    let (scheme, rest) = url.split_once("://")?;
    if !scheme.eq_ignore_ascii_case("http") && !scheme.eq_ignore_ascii_case("https") {
        return None;
    }
    let host = rest.split(['/', '?', '#']).next()?.rsplit('@').next()?;
    (!host.is_empty()).then_some(host)
}

/// Short label for a tab: the title, or the URL when there is no title yet.
pub fn tab_label(title: &str, url: &str) -> String {
    const MAX: usize = 24;
    let text = if title.trim().is_empty() { url } else { title.trim() };
    let text = if text.is_empty() { "New Tab" } else { text };
    if text.chars().count() <= MAX {
        text.to_string()
    } else {
        let cut: String = text.chars().take(MAX - 3).collect();
        format!("{}...", cut.trim_end())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_known_schemes() {
        assert_eq!(resolve("https://example.com/a b").unwrap(), "https://example.com/a b");
        assert_eq!(resolve("  about:blank ").unwrap(), "about:blank");
        assert_eq!(resolve("HTTP://Example.com").unwrap(), "HTTP://Example.com");
        assert_eq!(resolve("file:///C:/x.html").unwrap(), "file:///C:/x.html");
    }

    #[test]
    fn adds_https_to_hosts() {
        assert_eq!(resolve("example.com").unwrap(), "https://example.com");
        assert_eq!(resolve("en.wikipedia.org/wiki/Cat").unwrap(), "https://en.wikipedia.org/wiki/Cat");
        assert_eq!(resolve("bbc.co.uk?x=1").unwrap(), "https://bbc.co.uk?x=1");
        assert_eq!(resolve("example.com:8443/x").unwrap(), "https://example.com:8443/x");
        assert_eq!(resolve("10.0.0.1/admin").unwrap(), "https://10.0.0.1/admin");
    }

    #[test]
    fn local_addresses_use_http() {
        assert_eq!(resolve("localhost:3000").unwrap(), "http://localhost:3000");
        assert_eq!(resolve("127.0.0.1/x").unwrap(), "http://127.0.0.1/x");
        assert_eq!(resolve("app.localhost").unwrap(), "http://app.localhost");
    }

    #[test]
    fn everything_else_is_a_search() {
        assert_eq!(resolve("cats").unwrap(), format!("{SEARCH_URL}cats"));
        assert_eq!(resolve("how are you").unwrap(), format!("{SEARCH_URL}how+are+you"));
        assert_eq!(resolve("c++ & rust").unwrap(), format!("{SEARCH_URL}c%2B%2B+%26+rust"));
        assert_eq!(resolve("example.com is down").unwrap(), format!("{SEARCH_URL}example.com+is+down"));
        assert_eq!(resolve("v1.2").unwrap(), format!("{SEARCH_URL}v1.2"));
        assert_eq!(resolve("1.2.3").unwrap(), format!("{SEARCH_URL}1.2.3"));
        assert_eq!(resolve("café").unwrap(), format!("{SEARCH_URL}caf%C3%A9"));
    }

    #[test]
    fn empty_input_loads_nothing() {
        assert_eq!(resolve(""), None);
        assert_eq!(resolve("   "), None);
    }

    #[test]
    fn sites() {
        assert_eq!(site("https://a.example/b?c"), Some("a.example"));
        assert_eq!(site("http://bank.example@127.0.0.1:8080?x"), Some("127.0.0.1:8080"));
        for none in ["file:///C:/x", "about:blank", "data:text/html,x", "https://", ""] {
            assert_eq!(site(none), None, "{none}");
        }
    }

    #[test]
    fn labels_are_short() {
        assert_eq!(tab_label("Cat - Wikipedia", "https://x"), "Cat - Wikipedia");
        assert_eq!(tab_label("", "https://example.com"), "https://example.com");
        assert_eq!(tab_label("", ""), "New Tab");
        let long = tab_label("A very long page title that keeps going", "");
        assert_eq!(long, "A very long page titl...");
        assert_eq!(long.chars().count(), 24);
    }
}
