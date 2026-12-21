//! What a new tab shows: bookmarks and the pages visited last, from this PC only. The page has no
//! scripts and may load nothing (its security policy says so); it is only links.

use crate::address;
use crate::security::{STYLE, escape};

const MAX_BOOKMARKS: usize = 24;
const MAX_RECENT: usize = 12;

/// The page. Both lists are (title, address); `keep` is false when history is off.
pub fn page<'a>(bookmarks: impl Iterator<Item = (&'a str, &'a str)>, recent: impl Iterator<Item = (&'a str, &'a str)>, keep: bool) -> String {
    let bookmarks = links(bookmarks, MAX_BOOKMARKS, "No bookmarks yet. Press Ctrl+D on a page to add it here.");
    let none = if keep { "Pages you visit appear here." } else { "History is off. Turn it on in the History window (Ctrl+H)." };
    let recent = links(recent, MAX_RECENT, none);
    format!(
        "<!DOCTYPE html><html lang=\"en\"><head><meta charset=\"utf-8\">\
         <meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; style-src 'unsafe-inline'\">\
         <meta name=\"referrer\" content=\"no-referrer\"><style>{STYLE}\
         .lists{{display:flex;flex-wrap:wrap;gap:20px;max-width:940px;margin:0 auto;align-items:flex-start}}\
         .lists .box{{flex:1 1 340px;min-width:0;margin:0;padding:14px 18px;box-sizing:border-box}}\
         h2{{font-size:14px;margin:0 0 8px}}ul{{list-style:none;margin:0;padding:0}}\
         li{{padding:3px 0;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}}\
         li span{{color:var(--quiet);font-size:12px;margin-left:8px}}p{{margin:0}}\
         </style></head><body><div class=\"lists\"><section class=\"box\"><h2>Bookmarks</h2>{bookmarks}</section>\
         <section class=\"box\"><h2>Recent pages</h2>{recent}</section></div></body></html>"
    )
}

fn links<'a>(items: impl Iterator<Item = (&'a str, &'a str)>, max: usize, none: &str) -> String {
    let rows: String = items
        .filter_map(|(title, url)| {
            // Only web pages: a bookmark can hold other kinds of address.
            let site = address::site(url)?;
            let name = if title.trim().is_empty() { url } else { title };
            Some(format!("<li><a href=\"{}\">{}</a><span>{}</span></li>", escape(url), escape(name), escape(site)))
        })
        .take(max)
        .collect();
    if rows.is_empty() { format!("<p>{none}</p>") } else { format!("<ul>{rows}</ul>") }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_links_and_escapes_them() {
        let marks = [("Cats & <b>dogs</b>", "https://a.example/?q=\"1\"&b=2"), ("Bad", "javascript:alert(1)"), ("", "http://b.example:8080/x")];
        let html = page(marks.into_iter(), std::iter::empty(), true);
        assert!(html.contains("<a href=\"https://a.example/?q=&quot;1&quot;&amp;b=2\">Cats &amp; &lt;b&gt;dogs&lt;/b&gt;</a><span>a.example</span>"));
        assert!(html.contains(">http://b.example:8080/x</a><span>b.example:8080</span>"));
        assert!(!html.contains("javascript:") && !html.contains("<script"));
        assert!(html.contains("default-src 'none'"));
        assert!(html.contains("Pages you visit appear here."));
        assert!(!html.contains("<title"), "an empty title keeps the tab called New Tab");
    }

    #[test]
    fn says_when_there_is_nothing() {
        let html = page(std::iter::empty(), std::iter::empty(), false);
        assert!(html.contains("No bookmarks yet") && html.contains("History is off"));
        let many: Vec<String> = (0..100).map(|i| format!("https://{i}.example/")).collect();
        let html = page(std::iter::empty(), many.iter().map(|u| ("", u.as_str())), true);
        assert_eq!(html.matches("<li>").count(), MAX_RECENT);
    }
}
