//! Pages visited, and the address bar's suggestions from them and the bookmarks. One entry per
//! address, for 90 days and at most 10,000 pages, in one file that Windows encrypts for this user.

use crate::bookmarks::{Bookmark, one_line};
use crate::store;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

pub const FILE: &str = "history.bin";
pub const MAX_PAGES: usize = 10_000;
pub const MAX_DAYS: u64 = 90;
const DAY: u64 = 86_400;
const HEADER: &str = "crisp history 1";
/// Longer addresses (pages that keep their whole state in the address) are not recorded.
const MAX_URL: usize = 2_000;
const MAX_TITLE: usize = 300;

#[derive(Clone, Debug, PartialEq)]
pub struct Page {
    pub url: String,
    pub title: String,
    /// Last visit, in seconds since 1970.
    pub last: u64,
    pub visits: u32,
}

/// The address as history keeps it: web pages only, without a user name, password or the part
/// after "#".
pub fn clean(url: &str) -> Option<String> {
    let (scheme, rest) = url.split_once("://")?;
    if !(scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https")) || url.len() > MAX_URL {
        return None;
    }
    let rest = rest.split('#').next().unwrap_or("");
    let (host, path) = rest.split_at(rest.find(['/', '?']).unwrap_or(rest.len()));
    let host = host.rsplit('@').next().unwrap_or(host);
    (!host.is_empty()).then(|| format!("{scheme}://{host}{path}"))
}

pub struct History {
    path: PathBuf,
    /// Newest last.
    pages: Vec<Page>,
    changed: bool,
    /// The file could not be opened, so it is not written either.
    locked: bool,
    /// Size and date of the file when it was last read or written, and when that was.
    seen: Option<(u64, std::time::SystemTime)>,
    synced: u64,
}

impl History {
    pub fn new(folder: &Path) -> Self {
        History { path: folder.join(FILE), pages: Vec::new(), changed: false, locked: false, seen: None, synced: 0 }
    }

    /// Newest first.
    pub fn pages(&self) -> impl Iterator<Item = &Page> {
        self.pages.iter().rev()
    }

    /// Reads the file. One that this user cannot decrypt (copied from another PC) is set aside.
    pub fn load(&mut self, now: u64) {
        self.synced = now;
        self.seen = self.stamp();
        match std::fs::read(&self.path) {
            Ok(data) => match unpack(&data) {
                Some(pages) => self.pages = pages,
                None => self.locked = std::fs::rename(&self.path, self.path.with_extension("unreadable")).is_err(),
            },
            Err(e) => self.locked = e.kind() != std::io::ErrorKind::NotFound,
        }
        self.trim(now);
    }

    fn stamp(&self) -> Option<(u64, std::time::SystemTime)> {
        let m = std::fs::metadata(&self.path).ok()?;
        Some((m.len(), m.modified().ok()?))
    }

    /// Drops pages that are too old or too many.
    fn trim(&mut self, now: u64) {
        let before = self.pages.len();
        self.pages.retain(|p| p.last + MAX_DAYS * DAY >= now);
        let extra = self.pages.len().saturating_sub(MAX_PAGES);
        self.pages.drain(..extra);
        self.changed |= self.pages.len() != before;
    }

    /// Records a visit to an address from `clean`. `instead_of` is an address the page itself just
    /// changed into this one: if that was its only visit, this takes its place.
    pub fn visit(&mut self, url: &str, title: &str, now: u64, instead_of: Option<&str>) {
        if let Some(i) = instead_of.filter(|o| *o != url).and_then(|o| self.pages.iter().rposition(|p| p.url == o && p.visits == 1)) {
            self.pages.remove(i);
        }
        let old = self.pages.iter().rposition(|p| p.url == url).map(|i| self.pages.remove(i));
        let visits = old.as_ref().map_or(0, |p| p.visits).saturating_add(1);
        let title = match old {
            Some(p) if title.trim().is_empty() => p.title,
            _ => tidy(title),
        };
        self.pages.push(Page { url: url.to_string(), title, last: now, visits });
        self.changed = true;
        self.trim(now);
    }

    /// The page's title arrives, or changes, after the visit.
    pub fn set_title(&mut self, url: &str, title: &str) {
        let title = tidy(title);
        if title.is_empty() {
            return;
        }
        if let Some(p) = self.pages.iter_mut().rev().find(|p| p.url == url).filter(|p| p.title != title) {
            p.title = title;
            self.changed = true;
        }
    }

    pub fn remove(&mut self, urls: &[String]) {
        let before = self.pages.len();
        self.pages.retain(|p| !urls.contains(&p.url));
        self.changed |= self.pages.len() != before;
    }

    pub fn needs_saving(&self) -> bool {
        self.changed && !self.locked
    }

    /// Writes the file if something changed. Visits another Crisp window with the same profile saved
    /// meanwhile are taken over first.
    pub fn save(&mut self, now: u64) -> std::io::Result<()> {
        if !self.needs_saving() {
            return Ok(());
        }
        if self.stamp().is_some_and(|s| Some(s) != self.seen)
            && let Some(theirs) = std::fs::read(&self.path).ok().and_then(|d| unpack(&d))
        {
            let have: HashMap<&str, u64> = self.pages.iter().map(|p| (p.url.as_str(), p.last)).collect();
            let new: Vec<Page> = theirs.into_iter().filter(|p| p.last >= self.synced && have.get(p.url.as_str()).is_none_or(|&t| t < p.last)).collect();
            self.pages.retain(|p| !new.iter().any(|n| n.url == p.url));
            self.pages.extend(new);
            self.pages.sort_by_key(|p| p.last);
            self.trim(now);
        }
        let sealed = store::seal(render(&self.pages).as_bytes()).ok_or_else(|| std::io::Error::other("Windows could not encrypt it"))?;
        store::write(&self.path, &sealed)?;
        self.changed = false;
        self.seen = self.stamp();
        self.synced = now;
        Ok(())
    }

    /// Forgets everything and deletes the file.
    pub fn clear(&mut self) -> std::io::Result<()> {
        self.pages.clear();
        self.changed = false;
        self.seen = None;
        match std::fs::remove_file(&self.path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }
}

fn tidy(title: &str) -> String {
    one_line(title).chars().take(MAX_TITLE).collect()
}

fn unpack(data: &[u8]) -> Option<Vec<Page>> {
    parse(&String::from_utf8_lossy(&store::unseal(data)?))
}

fn render(pages: &[Page]) -> String {
    let mut out = format!("{HEADER}\n");
    for p in pages {
        out.push_str(&format!("{}\t{}\t{}\t{}\n", p.last, p.visits, p.url, p.title));
    }
    out
}

fn parse(text: &str) -> Option<Vec<Page>> {
    let mut lines = text.lines();
    if lines.next() != Some(HEADER) {
        return None;
    }
    let page = |l: &str| {
        let mut f = l.splitn(4, '\t');
        Some(Page { last: f.next()?.parse().ok()?, visits: f.next()?.parse().ok()?, url: f.next()?.to_string(), title: f.next()?.to_string() })
    };
    Some(lines.filter_map(page).collect())
}

// Suggestions.

#[derive(Clone, Debug, PartialEq)]
pub struct Suggestion {
    pub url: String,
    pub title: String,
    pub bookmarked: bool,
}

/// The part of an address people type: no scheme, no "www.".
pub fn short(url: &str) -> &str {
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    rest.get(..4).filter(|w| w.eq_ignore_ascii_case("www.")).map_or(rest, |_| &rest[4..])
}

/// How well one typed word fits: the start of the address is best, then the start of a word.
fn fit(word: &str, address: &str, title: &str) -> Option<u32> {
    let starts = |s: &str| s.match_indices(word).any(|(i, _)| s[..i].chars().next_back().is_none_or(|c| !c.is_alphanumeric()));
    if address.starts_with(word) {
        Some(100)
    } else if starts(address) || starts(title) {
        Some(40)
    } else if address.contains(word) || title.contains(word) {
        Some(10)
    } else {
        None
    }
}

/// The best `max` pages for what is typed so far. Every word must appear in the address or title.
pub fn suggest<'a>(typed: &str, pages: impl Iterator<Item = &'a Page>, bookmarks: &[Bookmark], now: u64, max: usize) -> Vec<Suggestion> {
    let typed = typed.trim().to_lowercase();
    let words: Vec<&str> = typed.split_whitespace().map(short).filter(|w| !w.is_empty()).collect();
    if words.is_empty() {
        return Vec::new();
    }
    let score = |url: &str, title: &str| -> Option<u32> {
        let (address, title) = (short(url).to_lowercase(), title.to_lowercase());
        let total: u32 = words.iter().map(|w| fit(w, &address, &title)).sum::<Option<u32>>()?;
        // A site's front page is wanted more often than a page deep in it.
        let front = address.split_once('/').is_none_or(|(_, path)| path.is_empty());
        Some(total / words.len() as u32 + if front { 15 } else { 0 })
    };
    let mut found: HashMap<&str, (u32, &str, bool)> = HashMap::new();
    for p in pages {
        if let Some(s) = score(&p.url, &p.title) {
            let days = now.saturating_sub(p.last) / DAY;
            let recent = 20u64.saturating_sub(days) as u32;
            found.insert(&p.url, (s + recent + 8 * p.visits.min(10), &p.title, false));
        }
    }
    for b in bookmarks {
        if let Some(s) = score(&b.url, &b.title) {
            let entry = found.entry(&b.url).or_insert((s, "", false));
            // In several folders it still counts once.
            if !entry.2 {
                *entry = (entry.0 + 50, &b.title, true);
            }
        }
    }
    let mut all: Vec<_> = found.into_iter().collect();
    all.sort_by(|a, b| b.1.0.cmp(&a.1.0).then(a.0.len().cmp(&b.0.len())).then(a.0.cmp(b.0)));
    all.truncate(max);
    all.into_iter().map(|(url, (_, title, bookmarked))| Suggestion { url: url.into(), title: title.into(), bookmarked }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: u64 = 1_766_200_000;

    fn folder(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("crisp-history-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn urls(h: &History) -> Vec<&str> {
        h.pages().map(|p| p.url.as_str()).collect()
    }

    #[test]
    fn addresses_are_cleaned() {
        assert_eq!(clean("https://a.example/x?y=1#part").unwrap(), "https://a.example/x?y=1");
        assert_eq!(clean("https://me:secret@a.example/x@y").unwrap(), "https://a.example/x@y");
        assert_eq!(clean("http://a.example?x=b@c").unwrap(), "http://a.example?x=b@c");
        for no in ["about:blank", "file:///C:/x", "data:text/html,x", "", "https://", "https://#x", &format!("https://a/{}", "x".repeat(MAX_URL))] {
            assert_eq!(clean(no), None, "{no}");
        }
    }

    #[test]
    fn one_entry_per_address() {
        let mut h = History::new(Path::new("unused"));
        h.visit("https://a/", "A", NOW, None);
        h.visit("https://b/", "", NOW + 1, None);
        h.visit("https://a/", "", NOW + 2, None);
        h.set_title("https://b/", "Bee\tand\nline");
        h.set_title("https://b/", " ");
        assert_eq!(urls(&h), ["https://a/", "https://b/"]);
        let p: Vec<_> = h.pages().cloned().collect();
        assert_eq!((p[0].title.as_str(), p[0].visits, p[0].last), ("A", 2, NOW + 2), "a title is kept until a new one comes");
        assert_eq!(p[1].title, "Bee and line");
        // A page that rewrites its own address leaves only the last one.
        h.visit("https://map/1", "Map", NOW + 3, None);
        h.visit("https://map/2", "Map", NOW + 4, Some("https://map/1"));
        h.visit("https://map/2", "Map", NOW + 5, Some("https://map/2"));
        assert_eq!(urls(&h), ["https://map/2", "https://a/", "https://b/"]);
        h.visit("https://c/", "", NOW + 6, Some("https://a/"));
        assert_eq!(h.pages().count(), 4, "a page visited before stays");
        h.remove(&["https://a/".into(), "https://c/".into()]);
        assert_eq!(urls(&h), ["https://map/2", "https://b/"]);
    }

    #[test]
    fn old_and_extra_pages_go() {
        let mut h = History::new(Path::new("unused"));
        h.visit("https://old/", "", NOW - (MAX_DAYS + 1) * DAY, None);
        h.visit("https://still/", "", NOW - (MAX_DAYS - 1) * DAY, None);
        h.visit("https://new/", "", NOW, None);
        assert_eq!(urls(&h), ["https://new/", "https://still/"]);
        for i in 0..MAX_PAGES {
            h.visit(&format!("https://many/{i}"), "", NOW + 1, None);
        }
        assert_eq!(h.pages().count(), MAX_PAGES);
        assert!(!urls(&h).contains(&"https://new/"));
    }

    #[test]
    fn saved_encrypted_and_read_back() {
        let d = folder("save");
        let mut h = History::new(&d);
        h.load(NOW);
        assert!(!h.needs_saving());
        h.visit("https://secret.example/", "Café", NOW, None);
        h.save(NOW).unwrap();
        assert!(!h.needs_saving());
        let raw = std::fs::read(d.join(FILE)).unwrap();
        assert!(!raw.windows(6).any(|w| w == b"secret"));
        let mut back = History::new(&d);
        back.load(NOW + 1);
        assert_eq!(back.pages().cloned().collect::<Vec<_>>(), h.pages().cloned().collect::<Vec<_>>());
        back.clear().unwrap();
        back.clear().unwrap();
        assert!(!d.join(FILE).exists() && back.pages().count() == 0);
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn two_browsers_with_one_profile() {
        let d = folder("two");
        let (mut a, mut b) = (History::new(&d), History::new(&d));
        a.load(NOW);
        a.visit("https://a/", "", NOW, None);
        a.save(NOW).unwrap();
        b.load(NOW + 1);
        b.visit("https://b/", "", NOW + 2, None);
        b.save(NOW + 2).unwrap();
        a.visit("https://a2/", "", NOW + 3, None);
        a.save(NOW + 3).unwrap();
        assert_eq!(urls(&a), ["https://a2/", "https://b/", "https://a/"]);
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn an_unreadable_file_is_set_aside() {
        let d = folder("unreadable");
        std::fs::write(d.join(FILE), b"not ours").unwrap();
        let mut h = History::new(&d);
        h.load(NOW);
        h.visit("https://a/", "", NOW, None);
        h.save(NOW).unwrap();
        assert_eq!(std::fs::read(d.join("history.unreadable")).unwrap(), b"not ours");
        assert!(d.join(FILE).exists());
        std::fs::remove_dir_all(&d).unwrap();
    }

    fn page(url: &str, title: &str, days: u64, visits: u32) -> Page {
        Page { url: url.into(), title: title.into(), last: NOW - days * DAY, visits }
    }

    fn mark(title: &str, url: &str) -> Bookmark {
        Bookmark { title: title.into(), url: url.into(), ..Default::default() }
    }

    fn top(typed: &str, pages: &[Page], marks: &[Bookmark]) -> Vec<String> {
        suggest(typed, pages.iter(), marks, NOW, 8).into_iter().map(|s| s.url).collect()
    }

    #[test]
    fn suggestions_in_a_useful_order() {
        let pages = [
            page("https://en.wikipedia.org/wiki/Cat", "Cat - Wikipedia", 1, 1),
            page("https://www.wikipedia.org/", "Wikipedia", 3, 2),
            page("https://news.example/how-wiki-works", "How wikis work", 0, 1),
            page("https://concatenate.example/x", "Strings", 0, 1),
        ];
        assert_eq!(top("wiki", &pages, &[])[0], "https://www.wikipedia.org/", "the start of the address wins");
        assert_eq!(top("cat", &pages, &[]), ["https://en.wikipedia.org/wiki/Cat", "https://concatenate.example/x"]);
        assert_eq!(top("wikipedia CAT", &pages, &[]), ["https://en.wikipedia.org/wiki/Cat"]);
        assert_eq!(top("https://www.wiki", &pages, &[])[0], "https://www.wikipedia.org/");
        for none in ["", "  ", "https://", "zebra", "wiki zebra"] {
            assert!(top(none, &pages, &[]).is_empty(), "{none}");
        }
        let marks = [mark("My strings", "https://concatenate.example/x"), mark("Cat shop", "https://shop.example/")];
        let s = suggest("strings", pages.iter(), &marks, NOW, 8);
        assert_eq!(s, [Suggestion { url: "https://concatenate.example/x".into(), title: "My strings".into(), bookmarked: true }], "once, under the bookmark's name");
        assert!(top("cat", &pages, &marks).contains(&"https://shop.example/".to_string()));
        assert_eq!(suggest("e", pages.iter(), &marks, NOW, 2).len(), 2);
    }

    #[test]
    fn suggestions_survive_odd_text() {
        let pages = [page("https://xn--caf-dma.example/É", "İstanbul ǅ 日本語", 0, 1)];
        for typed in ["é", "istanbul", "日本", "i̇", "ǆ", "www.", "www", "://"] {
            top(typed, &pages, &[]);
        }
        assert_eq!(top("日本", &pages, &[]).len(), 1);
    }

    #[test]
    fn a_full_history_is_fast_enough() {
        let address = |i: usize| format!("https://site{}.example/articles/{i}/some-longer-title-in-the-address", i % 500);
        let pages: Vec<Page> = (0..MAX_PAGES).map(|i| page(&address(i), &format!("Article number {i} about things people read"), (i % 90) as u64, 1)).collect();
        let t = std::time::Instant::now();
        assert_eq!(suggest("article 42", pages.iter(), &[], NOW, 8).len(), 8);
        let one = t.elapsed();
        let d = folder("full");
        let mut h = History::new(&d);
        h.pages = pages;
        h.changed = true;
        let t = std::time::Instant::now();
        h.save(NOW).unwrap();
        println!("suggest {one:?}, save {:?}, {} KB", t.elapsed(), std::fs::metadata(d.join(FILE)).unwrap().len() / 1000);
        std::fs::remove_dir_all(&d).unwrap();
    }
}
