//! The right-click menu of a page. WebKit proposes entries for what was clicked; Crisp shows
//! only the ones it knows, in its own words and order. An entry WebKit adds later, or one Crisp
//! must not offer (its "Search Web" goes to Google), never appears by itself.

/// WebKit's entries that Crisp passes on (WKContextMenuItemTypes.h).
pub mod tag {
    pub const DOWNLOAD_LINK: u32 = 2;
    pub const COPY_LINK: u32 = 3;
    pub const DOWNLOAD_IMAGE: u32 = 5;
    pub const COPY_IMAGE: u32 = 6;
    pub const COPY: u32 = 8;
    pub const BACK: u32 = 9;
    pub const FORWARD: u32 = 10;
    pub const STOP: u32 = 11;
    pub const RELOAD: u32 = 12;
    pub const CUT: u32 = 13;
    pub const PASTE: u32 = 14;
    /// Crisp's own entries start at WebKit's kWKContextMenuItemBaseApplicationTag.
    pub const OPEN_LINK: u32 = 10_001;
    pub const OPEN_IMAGE: u32 = 10_002;
    pub const FIND: u32 = 10_003;
    pub const SAVE_PAGE: u32 = 10_004;
    pub const PRINT: u32 = 10_005;
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Entry {
    Item(u32, &'static str),
    Separator,
}

/// A web page must not be able to have a local file opened or saved by getting its link
/// right-clicked: the browser loads what the menu opens with its own rights. Only web addresses
/// qualify, and local files when the page is itself a local file.
pub fn may_open(url: &str, page: &str) -> bool {
    let is = |u: &str, scheme: &str| u.get(..scheme.len()).is_some_and(|s| s.eq_ignore_ascii_case(scheme));
    is(url, "https://") || is(url, "http://") || (is(url, "file:") && is(page, "file:"))
}

/// The menu for what was clicked. `proposed` are WebKit's entries, `link` and `image` the
/// addresses under the mouse (empty when there is none) and `page` the address of the page.
pub fn build(proposed: &[u32], link: &str, image: &str, page: &str) -> Vec<Entry> {
    let has = |t: u32| proposed.contains(&t);
    let web = |u: &str| may_open(u, page) && !u.get(..5).is_some_and(|s| s.eq_ignore_ascii_case("file:"));
    let mut groups: Vec<Vec<Entry>> = Vec::new();
    let mut group = |items: &[(bool, u32, &'static str)]| {
        let g: Vec<Entry> = items.iter().filter(|i| i.0).map(|i| Entry::Item(i.1, i.2)).collect();
        if !g.is_empty() {
            groups.push(g);
        }
    };
    group(&[
        (may_open(link, page), tag::OPEN_LINK, "Open link in new tab"),
        (has(tag::DOWNLOAD_LINK) && web(link), tag::DOWNLOAD_LINK, "Save link as..."),
        (has(tag::COPY_LINK), tag::COPY_LINK, "Copy link address"),
    ]);
    group(&[
        (may_open(image, page), tag::OPEN_IMAGE, "Open picture in new tab"),
        (has(tag::DOWNLOAD_IMAGE) && (web(image) || image.starts_with("data:")), tag::DOWNLOAD_IMAGE, "Save picture as..."),
        (has(tag::COPY_IMAGE), tag::COPY_IMAGE, "Copy picture"),
    ]);
    group(&[
        (has(tag::CUT), tag::CUT, "Cut"),
        (has(tag::COPY), tag::COPY, "Copy"),
        (has(tag::PASTE), tag::PASTE, "Paste"),
    ]);
    group(&[
        (has(tag::BACK), tag::BACK, "Back"),
        (has(tag::FORWARD), tag::FORWARD, "Forward"),
        (has(tag::STOP), tag::STOP, "Stop"),
        (has(tag::RELOAD), tag::RELOAD, "Reload"),
    ]);
    let on_page = has(tag::RELOAD) || has(tag::STOP);
    group(&[
        (on_page, tag::SAVE_PAGE, "Save page as..."),
        (on_page, tag::PRINT, "Print..."),
        (on_page, tag::FIND, "Find in page..."),
    ]);
    groups.join(&Entry::Separator)
}

#[cfg(test)]
mod tests {
    use super::*;

    const WEB: &str = "https://example.com/page";

    fn titles(e: &[Entry]) -> Vec<&'static str> {
        e.iter().map(|e| if let Entry::Item(_, t) = e { *t } else { "-" }).collect()
    }

    #[test]
    fn a_page_a_link_and_a_picture() {
        assert_eq!(titles(&build(&[9, 12], "", "", WEB)), ["Back", "Reload", "-", "Save page as...", "Print...", "Find in page..."]);
        assert_eq!(titles(&build(&[106, 1, 2, 3], "https://a.example/x", "", WEB)), ["Open link in new tab", "Save link as...", "Copy link address"]);
        assert_eq!(
            titles(&build(&[106, 1, 2, 3, 0, 4, 5, 6], "https://a.example/x", "https://a.example/x.png", WEB)),
            ["Open link in new tab", "Save link as...", "Copy link address", "-", "Open picture in new tab", "Save picture as...", "Copy picture"]
        );
        assert_eq!(titles(&build(&[5, 6], "", "data:image/png;base64,AA", WEB)), ["Save picture as...", "Copy picture"]);
    }

    #[test]
    fn no_entry_crisp_does_not_know() {
        // Every tag WebKit has: the menu holds only the ones listed above, and never Search Web (21).
        let all: Vec<u32> = (0..200).collect();
        let allowed = [2, 3, 5, 6, 8, 9, 10, 11, 12, 13, 14, tag::OPEN_LINK, tag::OPEN_IMAGE, tag::FIND, tag::SAVE_PAGE, tag::PRINT];
        let menu = build(&all, "https://a.example", "https://a.example/i.png", WEB);
        for e in &menu {
            if let Entry::Item(t, _) = e {
                assert!(allowed.contains(t), "unexpected entry {t}");
            }
        }
        assert_eq!(build(&[21, 0, 57], "", "", WEB), [], "Search Web and Inspect Element alone give no menu");
    }

    #[test]
    fn web_pages_cannot_open_or_save_local_files() {
        for link in ["file:///C:/Windows/win.ini", "FILE:///C:/x", "javascript:alert(1)", "data:text/html,x", "about:blank", ""] {
            assert!(!may_open(link, WEB), "{link}");
            assert_eq!(titles(&build(&[1, 2, 3], link, link, WEB)), ["Copy link address"], "{link}");
        }
        assert!(may_open("file:///C:/docs/b.html", "file:///C:/docs/a.html"));
        assert!(may_open("HTTPS://example.com", WEB));
        assert!(!may_open("httpsé", WEB), "no panic inside a character");
    }

    #[test]
    fn text_fields() {
        assert_eq!(titles(&build(&[13, 8, 14, 35], "", "", WEB)), ["Cut", "Copy", "Paste"]);
    }
}
