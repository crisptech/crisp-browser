//! URL helpers and pattern matching.

use crate::parse::NetworkRule;

/// Two-label public suffixes handled by the registrable domain heuristic. This is a small
/// built-in list, not the full Public Suffix List, so unusual suffixes are treated as
/// ordinary two-label domains (which can make unrelated sites look same-party).
const MULTI_SUFFIXES: &[&str] = &[
    "co.uk", "org.uk", "ac.uk", "gov.uk", "com.au", "net.au", "org.au", "co.jp", "ne.jp", "or.jp",
    "co.nz", "co.in", "com.br", "com.cn", "com.mx", "co.za", "com.tr", "co.kr", "github.io",
    "gitlab.io", "herokuapp.com", "blogspot.com", "netlify.app", "pages.dev", "vercel.app",
    "cloudfront.net", "azurewebsites.net", "appspot.com",
];

/// Byte range of the host in `url` (lowercase not applied), without userinfo and port.
pub(crate) fn host_range(url: &str) -> (usize, usize) {
    let Some(i) = url.find("://") else { return (0, 0) };
    let start = i + 3;
    let end = url[start..].find(['/', '?', '#']).map_or(url.len(), |e| start + e);
    let auth = &url[start..end];
    let mut hs = start;
    if let Some(at) = auth.rfind('@') {
        hs = start + at + 1;
    }
    let mut he = end;
    if url[hs..he].starts_with('[') {
        if let Some(c) = url[hs..he].find(']') {
            he = hs + c + 1;
        }
    } else if let Some(c) = url[hs..he].rfind(':') {
        he = hs + c;
    }
    (hs, he)
}

/// Lowercase host of a URL, or an empty string if it has none.
pub fn host_of(url: &str) -> String {
    let (s, e) = host_range(url);
    url[s..e].trim_end_matches('.').to_ascii_lowercase()
}

/// Simple eTLD+1: the last two labels, or three when the last two form a known
/// multi-part suffix. IP addresses and single-label hosts are returned unchanged.
pub fn registrable_domain(host: &str) -> &str {
    if host.is_empty() || host.contains(':') || host.chars().all(|c| c.is_ascii_digit() || c == '.') {
        return host;
    }
    let starts: Vec<usize> = std::iter::once(0).chain(host.match_indices('.').map(|(i, _)| i + 1)).collect();
    let n = starts.len();
    if n < 2 {
        return host;
    }
    let two = &host[starts[n - 2]..];
    if n >= 3 && MULTI_SUFFIXES.contains(&two) { &host[starts[n - 3]..] } else { two }
}

/// True if `host` equals `domain` or is a subdomain of it.
pub(crate) fn host_matches(host: &str, domain: &str) -> bool {
    host == domain
        || (host.len() > domain.len() && host.ends_with(domain) && host.as_bytes()[host.len() - domain.len() - 1] == b'.')
}

fn is_sep(b: u8) -> bool {
    !(b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.' | b'%'))
}

fn match_here(mut p: &[u8], u: &[u8], mut i: usize, end: bool) -> bool {
    loop {
        match p.first() {
            None => return !end || i == u.len(),
            Some(b'*') => {
                let rest = &p[1..];
                return (i..=u.len()).any(|k| match_here(rest, u, k, end));
            }
            Some(b'^') => {
                if i == u.len() {
                    p = &p[1..];
                } else if is_sep(u[i]) {
                    p = &p[1..];
                    i += 1;
                } else {
                    return false;
                }
            }
            Some(&c) => {
                if i < u.len() && u[i] == c {
                    p = &p[1..];
                    i += 1;
                } else {
                    return false;
                }
            }
        }
    }
}

/// Does the rule's pattern match the URL? `lower` is the ASCII-lowercased `url`.
pub(crate) fn pattern_matches(rule: &NetworkRule, url: &str, lower: &str, host: (usize, usize)) -> bool {
    let u = if rule.match_case { url } else { lower }.as_bytes();
    let p = rule.pattern.as_bytes();
    if rule.anchor_domain {
        let mut pos = host.0;
        loop {
            if match_here(p, u, pos, rule.anchor_end) {
                return true;
            }
            match u[pos..host.1].iter().position(|&b| b == b'.') {
                Some(d) => pos += d + 1,
                None => return false,
            }
        }
    }
    if rule.anchor_start {
        return match_here(p, u, 0, rule.anchor_end);
    }
    let first = p.first().copied().filter(|&c| c != b'*' && c != b'^');
    (0..=u.len()).any(|i| first.is_none_or(|c| i < u.len() && u[i] == c) && match_here(p, u, i, rule.anchor_end))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hosts() {
        assert_eq!(host_of("https://User:pw@Ads.Example.com:8080/a?b#c"), "ads.example.com");
        assert_eq!(host_of("http://[::1]:80/x"), "[::1]");
        assert_eq!(host_of("data:text/plain,hi"), "");
        assert_eq!(host_of("https://a.com?x=1"), "a.com");
    }

    #[test]
    fn registrable() {
        assert_eq!(registrable_domain("a.b.example.com"), "example.com");
        assert_eq!(registrable_domain("example.com"), "example.com");
        assert_eq!(registrable_domain("localhost"), "localhost");
        assert_eq!(registrable_domain("www.bbc.co.uk"), "bbc.co.uk");
        assert_eq!(registrable_domain("foo.github.io"), "foo.github.io");
        assert_eq!(registrable_domain("a.foo.github.io"), "foo.github.io");
        assert_eq!(registrable_domain("shop.site.com.au"), "site.com.au");
        assert_eq!(registrable_domain("10.0.0.1"), "10.0.0.1");
    }

    #[test]
    fn host_suffix() {
        assert!(host_matches("a.b.com", "b.com"));
        assert!(host_matches("b.com", "b.com"));
        assert!(!host_matches("ab.com", "b.com"));
    }
}
