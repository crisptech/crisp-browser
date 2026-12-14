//! Known owners of hostnames. Google is flagged because the project rule is
//! zero Google contact. The list is bundled and matched offline; it is never
//! fetched, since fetching it would itself be a connection.

/// Domains owned and operated by Google (Alphabet), matched on the domain or any subdomain.
pub const GOOGLE_DOMAINS: &[&str] = &[
    "google.com", "googleapis.com", "gstatic.com", "googleusercontent.com", "googlevideo.com",
    "googlesyndication.com", "googleadservices.com", "googletagmanager.com", "googletagservices.com",
    "google-analytics.com", "googleoptimize.com", "doubleclick.net", "2mdn.net", "admob.com",
    "youtube.com", "youtu.be", "ytimg.com", "youtube-nocookie.com", "ggpht.com", "gvt1.com", "gvt2.com",
    "gvt3.com", "1e100.net", "android.com", "googlesource.com", "golang.org", "withgoogle.com",
    "recaptcha.net", "firebaseio.com", "firebase.com", "firebaseapp.com", "app-measurement.com",
    "crashlytics.com", "googlemail.com", "gmail.com", "goo.gl", "g.co", "blogger.com", "blogspot.com",
    "chromium.org", "chrome.com", "googledrive.com", "googlecode.com", "appspot.com", "web.app",
    "goog", "google",
];

/// True if `host` is a Google domain or a subdomain of one. Country domains such
/// as google.de and google.co.uk count too.
pub fn is_google(host: &str) -> bool {
    let h = host.trim_end_matches('.').to_ascii_lowercase();
    if GOOGLE_DOMAINS.iter().any(|d| h == *d || h.ends_with(&format!(".{d}"))) {
        return true;
    }
    // google.<cc> and google.co(m).<cc>
    let labels: Vec<&str> = h.split('.').collect();
    labels.windows(2).any(|w| w[0] == "google" && w[1].len() == 2)
        || labels.windows(3).any(|w| w[0] == "google" && (w[1] == "co" || w[1] == "com") && w[2].len() == 2)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flags_google_domains_and_subdomains() {
        for h in ["google.com", "www.google.com", "fonts.googleapis.com", "r3---sn-abc.googlevideo.com", "safebrowsing.googleapis.com", "www.youtube.com", "i.ytimg.com", "google.de", "www.google.co.uk", "accounts.google.com.br", "stats.g.doubleclick.net", "GOOGLE.COM."] {
            assert!(is_google(h), "{h} should be Google");
        }
    }

    #[test]
    fn does_not_flag_lookalikes() {
        for h in ["notgoogle.com", "google.com.evil.example", "googlefan.org", "wikipedia.org", "safebrowsing.brave.com", "duckduckgo.com", "goog.example"] {
            assert!(!is_google(h), "{h} should not be Google");
        }
    }
}
