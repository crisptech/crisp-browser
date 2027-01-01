//! What the user is told about a page's connection: the error page shown when a page fails to
//! load (most importantly a refused certificate), and the connection label in the status bar.
//!
//! There is no "continue anyway" button: a refused certificate stays refused.

/// Why a page did not load, from WebKit's error domain and code.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    /// The site's certificate failed verification (expired, wrong host, self-signed, untrusted).
    Certificate,
    /// The site's certificate, or its certificate company's, was revoked.
    Revoked,
    /// The secure connection could not be set up (old TLS version, weak cipher or key).
    SecureConnection,
    /// The site's name was not found (DNS).
    NotFound,
    /// The site did not answer.
    Unreachable,
    /// The site, or something on the way, ended the connection before the page arrived.
    Dropped,
    /// Crisp's ad and tracker blocking refused the page itself.
    Blocked,
    /// The address names a port that browsers do not open pages on.
    Port,
    /// Anything else.
    Other,
}

/// Curl codes (WebKit's network backend on Windows); see curl.h.
const CURLE_COULDNT_RESOLVE_PROXY: i32 = 5;
const CURLE_COULDNT_RESOLVE_HOST: i32 = 6;
const CURLE_COULDNT_CONNECT: i32 = 7;
const CURLE_OPERATION_TIMEDOUT: i32 = 28;
const CURLE_SSL_CONNECT_ERROR: i32 = 35;
const CURLE_ABORTED_BY_CALLBACK: i32 = 42;
const CURLE_GOT_NOTHING: i32 = 52;
const CURLE_SEND_ERROR: i32 = 55;
const CURLE_RECV_ERROR: i32 = 56;
const CURLE_SSL_CERTPROBLEM: i32 = 58;
const CURLE_SSL_CIPHER: i32 = 59;
const CURLE_PEER_FAILED_VERIFICATION: i32 = 60;
const CURLE_SSL_ISSUER_ERROR: i32 = 83;
const CURLE_SSL_PINNEDPUBKEYNOTMATCH: i32 = 90;
const CURLE_SSL_INVALIDCERTSTATUS: i32 = 91;

/// WebKit's own codes (domain "WebKitErrorDomain" on Windows); see WKErrorRef.h and APIError.h.
const WEBKIT_FRAME_LOAD_INTERRUPTED: i32 = 102;
const WEBKIT_CANNOT_USE_RESTRICTED_PORT: i32 = 103;
const WEBKIT_BLOCKED_BY_CONTENT_BLOCKER: i32 = 104;
const WEBKIT_CANCELLED: i32 = 302;

/// Sorts a failed load. `None` means no error page: the load was cancelled or replaced (the
/// user clicked Stop or went somewhere else), which is not an error.
pub fn classify(domain: &str, code: i32) -> Option<Failure> {
    match domain {
        "CurlErrorDomain" => Some(match code {
            0 | CURLE_ABORTED_BY_CALLBACK => return None,
            CURLE_PEER_FAILED_VERIFICATION | CURLE_SSL_CERTPROBLEM | CURLE_SSL_ISSUER_ERROR
            | CURLE_SSL_PINNEDPUBKEYNOTMATCH => Failure::Certificate,
            // Set by WebKit patch 0027 for a certificate on the list of revoked ones.
            CURLE_SSL_INVALIDCERTSTATUS => Failure::Revoked,
            CURLE_SSL_CONNECT_ERROR | CURLE_SSL_CIPHER => Failure::SecureConnection,
            CURLE_COULDNT_RESOLVE_HOST | CURLE_COULDNT_RESOLVE_PROXY => Failure::NotFound,
            CURLE_COULDNT_CONNECT | CURLE_OPERATION_TIMEDOUT => Failure::Unreachable,
            // WebKit patch 0041 also gives CURLE_RECV_ERROR when the site hangs up while the secure connection is set up.
            CURLE_GOT_NOTHING | CURLE_SEND_ERROR | CURLE_RECV_ERROR => Failure::Dropped,
            _ => Failure::Other,
        }),
        "WebKitErrorDomain" | "WebKitPolicyError" | "WebKitNetworkError" => match code {
            WEBKIT_FRAME_LOAD_INTERRUPTED | WEBKIT_CANCELLED => None,
            WEBKIT_BLOCKED_BY_CONTENT_BLOCKER => Some(Failure::Blocked),
            WEBKIT_CANNOT_USE_RESTRICTED_PORT => Some(Failure::Port),
            _ => Some(Failure::Other),
        },
        _ => Some(Failure::Other),
    }
}

/// Start of every error page title; the test scripts look for it.
pub const TITLE_PREFIX: &str = "Not loaded";

/// Look of Crisp's own pages: gray with raised boxes, and the dark theme's colours in dark.
pub const STYLE: &str = ":root{color-scheme:light dark;--back:#c0c0c0;--box:#fff;--ink:#000;--quiet:#555;--link:#0000a0;--up:#dfdfdf;--down:#707070}\
     @media(prefers-color-scheme:dark){:root{--back:#1c1c1c;--box:#2b2b2b;--ink:#e6e6e6;--quiet:#a8a8a8;--link:#8ab8ff;--up:#606060;--down:#080808}}\
     body{background:var(--back);color:var(--ink);font:14px Tahoma,Verdana,sans-serif;margin:0;padding:40px}\
     a{color:var(--link)}.box{max-width:620px;margin:0 auto;background:var(--box);border:2px solid;border-color:var(--up) var(--down) var(--down) var(--up);padding:24px 28px}";

/// The number the user can search for or report: "curl 60" or "WebKit 103".
fn code_text(domain: &str, code: i32) -> String {
    match domain {
        "CurlErrorDomain" => format!("curl {code}"),
        d if d.starts_with("WebKit") => format!("WebKit {code}"),
        d => format!("{d} {code}"),
    }
}

/// The error page: (title, HTML).
pub fn error_page(failure: Failure, url: &str, domain: &str, code: i32) -> (String, String) {
    let host = host_of(url);
    let (short, lead, advice) = match failure {
        Failure::Certificate => (
            "certificate refused",
            format!("Crisp refused the connection to <b>{}</b> because its security certificate could not be verified.", escape(&host)),
            "The certificate may be expired, made for a different site, or not issued by a trusted authority. \
             Someone could be pretending to be this site, so Crisp stopped before sending anything to it. \
             There is no way to continue to this page.",
        ),
        Failure::Revoked => (
            "certificate revoked",
            format!("Crisp refused the connection to <b>{}</b> because its security certificate has been revoked.", escape(&host)),
            "The company that issued this certificate has withdrawn it, for example because its key was stolen. \
             Someone could be pretending to be this site, so Crisp stopped before sending anything to it. \
             There is no way to continue to this page.",
        ),
        Failure::SecureConnection => (
            "insecure connection refused",
            format!("Crisp refused the connection to <b>{}</b> because the site only offers outdated or weak encryption.", escape(&host)),
            "The site uses an old TLS version or a weak cipher or key that Crisp does not accept. \
             There is no way to continue to this page.",
        ),
        Failure::NotFound => (
            "site not found",
            format!("Crisp could not find <b>{}</b>.", escape(&host)),
            "Check the address for typing mistakes, and check that this computer is online.",
        ),
        Failure::Unreachable => (
            "no answer",
            format!("<b>{}</b> did not answer.", escape(&host)),
            "The site may be down, or this computer may be offline. Press Reload to try again.",
        ),
        Failure::Dropped => (
            "connection dropped",
            format!("The connection to <b>{}</b> ended before the page arrived.", escape(&host)),
            "The site may be having trouble, or something on the network, such as a firewall, may be blocking it. \
             Press Reload to try again.",
        ),
        Failure::Blocked => (
            "blocked",
            format!("Crisp blocked <b>{}</b>.", escape(&host)),
            "This address is on the ad and tracker filter lists. To open it anyway, take the tick off \"Block ads on this site\" in the Menu.",
        ),
        Failure::Port => (
            "port not allowed",
            format!("Crisp does not open <b>{}</b>.", escape(&host)),
            "The number after the colon is a port used by other kinds of programs, such as mail or chat servers. \
             Browsers refuse these so that a page cannot send them commands. \
             If this is your own server, let it use another port, such as 8080.",
        ),
        Failure::Other => (
            "the page could not be loaded",
            format!("Something went wrong while Crisp loaded <b>{}</b>.", escape(&host)),
            "Press Reload to try again. If it keeps happening, the code below says what went wrong.",
        ),
    };
    let title = format!("{TITLE_PREFIX}: {short}");
    let html = notice_page(&title, &lead, advice, url, &format!("Error code: {}", escape(&code_text(domain, code))));
    (title, html)
}

/// The page in place of a site on the list of dangerous ones. The buttons are in the browser's own bar, where the
/// site cannot imitate or cover them.
pub fn danger_page(url: &str, made: &str) -> String {
    let lead = format!("Crisp did not open <b>{}</b>. It is on a list of sites known for phishing, malware or scams.", escape(&host_of(url)));
    notice_page(
        &format!("{TITLE_PREFIX}: dangerous site"),
        &lead,
        "Such a site may try to get your passwords or card details, or to make you install something harmful. \
         If you expected your bank, a shop or a parcel service here, do not use the link you followed: type their address yourself. \
         The list can be wrong. If you are sure about this site, the bar at the bottom of the window opens it.",
        url,
        &format!("HaGeZi's Threat Intelligence Feeds as of {made}. Crisp looked the site up on this PC and told no one."),
    )
}

/// `lead`, `advice` and `small` are HTML.
fn notice_page(title: &str, lead: &str, advice: &str, url: &str, small: &str) -> String {
    format!(
        "<!DOCTYPE html><html lang=\"en\"><head><meta charset=\"utf-8\">\
         <meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; style-src 'unsafe-inline'\">\
         <title>{title}</title><style>{STYLE}\
         h1{{font-size:18px;margin:0 0 14px}}p{{line-height:1.45}}\
         .url{{word-break:break-all}}.small{{color:var(--quiet);font-size:12px;margin-top:22px}}\
         </style></head><body><div class=\"box\"><h1>{title}</h1><p>{lead}</p><p>{advice}</p>\
         <p class=\"url\">{url}</p><p class=\"small\">{small}</p></div></body></html>",
        title = escape(title),
        url = escape(url),
    )
}

/// The connection label for the status bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Connection {
    /// No page, or a local page (about:, file:).
    None,
    /// HTTPS: the certificate passed verification (Crisp never loads a page that fails it).
    Secure,
    /// Plain HTTP: anyone on the network can read and change the page.
    NotSecure,
    /// The tab shows an error page.
    Refused,
}

impl Connection {
    pub fn for_url(url: &str, error: bool) -> Connection {
        if error {
            return Connection::Refused;
        }
        let lower = url.trim().to_ascii_lowercase();
        if lower.starts_with("https://") {
            Connection::Secure
        } else if lower.starts_with("http://") {
            Connection::NotSecure
        } else {
            Connection::None
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Connection::None => "",
            Connection::Secure => "Secure (HTTPS)",
            Connection::NotSecure => "Not secure (HTTP)",
            Connection::Refused => "Not loaded",
        }
    }
}

/// The site behind an address without encryption: anyone on the network between here and there can read
/// and change what goes over it. None for encrypted addresses and for this PC, which has no network
/// in between.
pub fn plain_host(url: &str) -> Option<String> {
    let url = url.trim();
    if !url.get(..7)?.eq_ignore_ascii_case("http://") {
        return None;
    }
    let host = host_of(url).to_ascii_lowercase();
    let name = if host.starts_with('[') { host.split_inclusive(']').next() } else { host.split(':').next() }.unwrap_or("").trim_end_matches('.');
    let here = name == "localhost" || name.ends_with(".localhost") || name == "[::1]" || name.parse::<std::net::Ipv4Addr>().is_ok_and(|a| a.is_loopback());
    (!here).then_some(host)
}

/// Whether to ask before a page sends what was typed into it: a form of a secure page goes to a plain
/// address. `method` is that of this request; a redirect that turned it into a GET carries
/// only what the secure site put into the address.
pub fn form_in_the_clear(page: &str, to: &str, form: bool, redirect: bool, method: &str) -> Option<String> {
    let secure = page.get(..8).is_some_and(|s| s.eq_ignore_ascii_case("https://"));
    let carries = if redirect { !method.eq_ignore_ascii_case("GET") } else { form };
    if secure && carries { plain_host(to) } else { None }
}

pub fn host_of(url: &str) -> String {
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let host = &rest[..end];
    let host = host.rsplit_once('@').map_or(host, |(_, h)| h);
    if host.is_empty() { url.to_string() } else { host.to_string() }
}

pub fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn certificate_and_handshake_errors_get_a_page() {
        assert_eq!(classify("CurlErrorDomain", 60), Some(Failure::Certificate));
        assert_eq!(classify("CurlErrorDomain", 91), Some(Failure::Revoked));
        assert_eq!(classify("CurlErrorDomain", 35), Some(Failure::SecureConnection));
        assert_eq!(classify("CurlErrorDomain", 6), Some(Failure::NotFound));
        assert_eq!(classify("CurlErrorDomain", 7), Some(Failure::Unreachable));
        assert_eq!(classify("CurlErrorDomain", 28), Some(Failure::Unreachable));
        for dropped in [52, 55, 56] {
            assert_eq!(classify("CurlErrorDomain", dropped), Some(Failure::Dropped));
        }
        assert_eq!(classify("CurlErrorDomain", 1), Some(Failure::Other));
        assert_eq!(classify("WebKitErrorDomain", 104), Some(Failure::Blocked));
        assert_eq!(classify("WebKitErrorDomain", 103), Some(Failure::Port));
    }

    #[test]
    fn plain_addresses_are_known_and_this_pc_is_not_one() {
        for (url, host) in [("http://a.example/x", "a.example"), ("HTTP://A.example:8080/", "a.example:8080"), ("http://user@a.example?q", "a.example"), ("http://127.0.0.1.evil.example/", "127.0.0.1.evil.example"),
            ("http://localhost.evil.example/", "localhost.evil.example"), ("http://192.168.1.1/", "192.168.1.1"), ("http://[2001:db8::1]:80/", "[2001:db8::1]:80"), ("http://notlocalhost/", "notlocalhost")] {
            assert_eq!(plain_host(url).as_deref(), Some(host), "{url}");
        }
        for url in ["https://a.example/", "http://localhost:3000/", "http://LOCALHOST./", "http://dev.localhost/", "http://127.0.0.1:80/", "http://127.9.9.9/", "http://[::1]:8080/", "blob:http://a.example/1", "data:,x", "about:blank", "", "http:/"] {
            assert_eq!(plain_host(url), None, "{url}");
        }
    }

    #[test]
    fn only_data_from_a_secure_page_is_asked_about() {
        let (page, plain) = ("https://a.example/form", "http://b.example/do");
        let asks = |page, to, form, redirect, method| form_in_the_clear(page, to, form, redirect, method).is_some();
        assert!(asks(page, plain, true, false, "POST"));
        assert!(asks(page, plain, true, false, "GET"));
        // The form went to a secure address, which sent it on.
        assert!(asks(page, plain, true, true, "POST"));
        assert!(!asks(page, plain, true, true, "GET"));
        // Links, secure targets, pages that are not secure to begin with, and no page at all.
        assert!(!asks(page, plain, false, false, "GET"));
        assert!(!asks(page, "https://b.example/do", true, false, "POST"));
        assert!(!asks("http://a.example/form", plain, true, false, "POST"));
        assert!(!asks("", plain, true, false, "POST"));
        assert!(!asks(page, "http://localhost:3000/do", true, false, "POST"));
    }

    #[test]
    fn cancelled_loads_get_no_page() {
        assert_eq!(classify("WebKitErrorDomain", 302), None);
        assert_eq!(classify("WebKitErrorDomain", 102), None);
        assert_eq!(classify("CurlErrorDomain", 42), None);
    }

    #[test]
    fn error_page_escapes_and_names_the_host() {
        let (title, html) = error_page(Failure::Certificate, "https://a.example/<x>?q=\"1\"", "CurlErrorDomain", 60);
        assert_eq!(title, "Not loaded: certificate refused");
        assert!(html.contains("<b>a.example</b>"));
        assert!(html.contains("https://a.example/&lt;x&gt;?q=&quot;1&quot;"));
        assert!(html.contains("Error code: curl 60<"));
        assert!(!html.contains("<x>"));
        assert!(!html.to_lowercase().contains("continue to the site"));
        let (title, html) = error_page(Failure::Revoked, "https://a.example/", "CurlErrorDomain", 91);
        assert_eq!(title, "Not loaded: certificate revoked");
        assert!(html.contains("has been revoked") && html.contains("no way to continue"));
        let (title, html) = error_page(Failure::Port, "http://a.example:6667/", "WebKitErrorDomain", 103);
        assert_eq!(title, "Not loaded: port not allowed");
        assert!(html.contains("<b>a.example:6667</b>") && html.contains("WebKit 103") && !html.contains("Reload"));
        let html = danger_page("https://a.example/<x>", "2026-12-23");
        assert!(html.contains("<title>Not loaded: dangerous site</title>") && html.contains("<b>a.example</b>") && html.contains("2026-12-23") && !html.contains("<x>"));
        let (_, html) = error_page(Failure::Other, "http://a.example/", "<x>", 1);
        assert!(html.contains("&lt;x&gt; 1") && !html.contains("<x>"));
    }

    #[test]
    fn host_of_strips_scheme_path_and_user() {
        assert_eq!(host_of("https://user@a.example:8443/p?q#f"), "a.example:8443");
        assert_eq!(host_of("about:blank"), "about:blank");
    }

    #[test]
    fn connection_labels() {
        assert_eq!(Connection::for_url("https://a.example/", false), Connection::Secure);
        assert_eq!(Connection::for_url("HTTP://a.example/", false), Connection::NotSecure);
        assert_eq!(Connection::for_url("https://a.example/", true), Connection::Refused);
        assert_eq!(Connection::for_url("about:blank", false), Connection::None);
        assert_eq!(Connection::NotSecure.label(), "Not secure (HTTP)");
    }
}
