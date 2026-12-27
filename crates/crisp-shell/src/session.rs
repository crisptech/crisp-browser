//! The open tabs, kept for the next start: after an update, after a crash, and at every start when the
//! user wants that. One file in the private folder that Windows encrypts for this user. It holds
//! addresses, titles and zoom. What Back and Forward lead to is not in it: WebKit cannot write that down
//! on Windows.

use crate::bookmarks::one_line;
use crate::store;
use std::fs::File;
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

pub const FILE: &str = "tabs.bin";
const LOCK: &str = "tabs.lock";
const HEADER: &str = "crisp tabs 1";
const MAX_TABS: usize = 500;
/// Longer addresses (pages that keep their whole state in the address) are left out.
const MAX_URL: usize = 8_000;
const MAX_TITLE: usize = 300;

/// How Crisp ended when the file was written.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum End {
    /// It was still running. Found at a start, this means that it crashed or was stopped.
    #[default]
    Running,
    /// The user closed it.
    Closed,
    /// It restarts by itself, for an update.
    Restart,
}

const ENDS: [(End, &str); 3] = [(End::Running, "running"), (End::Closed, "closed"), (End::Restart, "restart")];

#[derive(Clone, Debug, PartialEq)]
pub struct Saved {
    pub url: String,
    pub title: String,
    pub zoom: u32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Session {
    pub end: End,
    pub active: usize,
    pub tabs: Vec<Saved>,
}

/// Web pages and local files. The address loses a user name and password, but keeps what is after "#":
/// some sites are nowhere without it.
pub fn clean(url: &str) -> Option<String> {
    let (scheme, rest) = url.split_once("://")?;
    let is = |s: &str| scheme.eq_ignore_ascii_case(s);
    if url.len() > MAX_URL || url.contains(char::is_control) || !(is("http") || is("https") || is("file")) {
        return None;
    }
    let (host, path) = rest.split_at(rest.find(['/', '?', '#']).unwrap_or(rest.len()));
    let host = host.rsplit('@').next().unwrap_or(host);
    (is("file") || !host.is_empty()).then(|| format!("{scheme}://{host}{path}"))
}

impl Session {
    /// The tabs in order, with the one that is shown. Tabs with nothing worth keeping are left out.
    pub fn new(tabs: impl Iterator<Item = (String, String, u32)>, shown: usize) -> Session {
        let mut s = Session::default();
        for (i, (url, title, zoom)) in tabs.enumerate() {
            let Some(url) = clean(&url).filter(|_| s.tabs.len() < MAX_TABS) else { continue };
            if i <= shown {
                s.active = s.tabs.len();
            }
            s.tabs.push(Saved { url, title: one_line(&title).chars().take(MAX_TITLE).collect(), zoom });
        }
        s
    }

    /// Whether the same tabs are open. Titles do not count: some pages change theirs every second.
    pub fn same_tabs(&self, other: &Session) -> bool {
        self.active == other.active && self.tabs.len() == other.tabs.len() && self.tabs.iter().zip(&other.tabs).all(|(a, b)| a.url == b.url && a.zoom == b.zoom)
    }

    fn render(&self) -> String {
        let end = ENDS.iter().find(|e| e.0 == self.end).map_or("", |e| e.1);
        let mut out = format!("{HEADER}\n{end}\t{}\t{}\n", self.active, self.tabs.len());
        for t in &self.tabs {
            out.push_str(&format!("{}\t{}\t{}\n", t.zoom, t.url, t.title));
        }
        out
    }

    /// None for anything that `render` did not write as a whole.
    fn parse(text: &str) -> Option<Session> {
        let mut lines = text.lines();
        if lines.next()? != HEADER {
            return None;
        }
        let mut first = lines.next()?.split('\t');
        let word = first.next()?;
        let end = ENDS.iter().find(|e| e.1 == word)?.0;
        let (active, count): (usize, usize) = (first.next()?.parse().ok()?, first.next()?.parse().ok()?);
        let tabs = lines
            .map(|l| {
                let mut parts = l.splitn(3, '\t');
                let zoom = parts.next()?.parse().ok().filter(|z| (25..=500).contains(z))?;
                Some(Saved { zoom, url: parts.next().and_then(clean)?, title: parts.next()?.to_string() })
            })
            .collect::<Option<Vec<_>>>()?;
        (tabs.len() == count && count <= MAX_TABS && (active < count || count == 0)).then_some(Session { end, active, tabs })
    }
}

/// The file, for the first Crisp that opens a profile. A second one with the same profile has none, so
/// that it cannot write its tabs over the first one's.
pub struct Keeper {
    path: PathBuf,
    /// Held open, which keeps others out until this process ends, however it ends.
    _lock: File,
    /// What the file holds.
    written: Option<Session>,
}

impl Keeper {
    pub fn new(folder: &Path) -> Option<Keeper> {
        let lock = File::options().write(true).create(true).truncate(false).share_mode(0).open(folder.join(LOCK)).ok()?;
        Some(Keeper { path: folder.join(FILE), _lock: lock, written: None })
    }

    /// Takes what the last run left. The file is gone afterwards unless Crisp crashed: then it stays until
    /// the user has answered, or something else is written.
    pub fn take(&mut self) -> Option<Session> {
        let found = std::fs::read(&self.path).ok().and_then(|d| store::unseal(&d)).and_then(|d| Session::parse(std::str::from_utf8(&d).ok()?));
        let found = found.filter(|s| !s.tabs.is_empty());
        if found.as_ref().is_none_or(|s| s.end != End::Running) {
            let _ = self.forget();
        }
        found
    }

    /// Writes the tabs if they are not what the file holds.
    pub fn save(&mut self, s: Session) -> std::io::Result<()> {
        if self.written.as_ref().is_some_and(|w| w.end == s.end && w.same_tabs(&s)) {
            return Ok(());
        }
        let sealed = store::seal(s.render().as_bytes()).ok_or_else(|| std::io::Error::other("Windows could not encrypt it"))?;
        store::write(&self.path, &sealed)?;
        self.written = Some(s);
        Ok(())
    }

    /// Deletes the file.
    pub fn forget(&mut self) -> std::io::Result<()> {
        self.written = None;
        match std::fs::remove_file(&self.path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }

    /// The file is gone, and the tabs that are open now are not written until something changes.
    pub fn forget_until_changed(&mut self, now: Session) -> std::io::Result<()> {
        self.forget()?;
        self.written = Some(now);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session(urls: &[&str], shown: usize) -> Session {
        Session::new(urls.iter().map(|u| (u.to_string(), format!("Title of\t{u}\nsecond line"), 100)), shown)
    }

    fn folder(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("crisp-session-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn only_what_can_be_opened_again() {
        let s = session(&["https://a.test/x#part", "", "about:blank", "javascript:alert(1)", "https://me:secret@b.test/", "file:///C:/a.html", "data:text/html,x"], 4);
        assert_eq!(s.tabs.iter().map(|t| t.url.as_str()).collect::<Vec<_>>(), ["https://a.test/x#part", "https://b.test/", "file:///C:/a.html"]);
        assert_eq!(s.active, 1, "the same tab is shown, though others were left out");
        assert_eq!(s.tabs[0].title, "Title of https://a.test/x#part second line");
        assert_eq!(session(&["", "https://a.test/"], 0).active, 0);
        assert_eq!(clean(&format!("https://a.test/{}", "x".repeat(9_000))), None);
        assert_eq!(clean("https://a.test/\nhttps://b.test/"), None);
        assert_eq!(clean("https://a.test?q=me@b.test").as_deref(), Some("https://a.test?q=me@b.test"));
    }

    #[test]
    fn comes_back_as_it_was() {
        for end in [End::Running, End::Closed, End::Restart] {
            let s = Session { end, ..session(&["https://a.test/", "https://b.test/ü?q=1&r=%20", "http://c.test/"], 2) };
            assert_eq!(Session::parse(&s.render()), Some(s));
        }
        let empty = Session::default();
        assert_eq!(Session::parse(&empty.render()), Some(empty));
    }

    #[test]
    fn damaged_cut_off_or_newer_files_give_nothing() {
        let text = session(&["https://a.test/", "https://b.test/", "https://c.test/"], 1).render();
        let whole = Session::parse(&text);
        for i in (0..text.len()).filter(|&i| text.is_char_boundary(i)) {
            let cut = Session::parse(&text[..i]);
            assert!(cut.is_none() || cut.as_ref().map(|c| c.tabs.len()) == whole.as_ref().map(|w| w.tabs.len()), "cut at {i}");
        }
        for bad in [text.replace("tabs 1", "tabs 2"), text.replace("running", "sleeping"), text.replace("\t1\t3", "\t9\t3"), text.replace("\t1\t3", "\t1\t4"), text.replace("100\thttps://b", "100\tjavascript:b"), text.replace("100\t", "7\t"), String::new()] {
            assert_eq!(Session::parse(&bad), None, "{bad}");
        }
    }

    #[test]
    fn the_file() {
        let d = folder("file");
        let mut k = Keeper::new(&d).unwrap();
        assert!(Keeper::new(&d).is_none(), "one Crisp per profile keeps its tabs");
        assert_eq!(k.take(), None);
        let s = session(&["https://secret.test/page", "https://b.test/"], 1);
        k.save(s.clone()).unwrap();
        let data = std::fs::read(d.join(FILE)).unwrap();
        assert!(!data.windows(6).any(|w| w == b"secret"), "encrypted");
        // A new title alone writes nothing.
        let mut titled = s.clone();
        titled.tabs[0].title = "3 new messages".into();
        k.save(titled).unwrap();
        assert_eq!(std::fs::read(d.join(FILE)).unwrap(), data);
        drop(k);

        // Still running when it ended: kept until the user answers.
        let mut k = Keeper::new(&d).unwrap();
        assert_eq!(k.take(), Some(s.clone()));
        assert!(d.join(FILE).exists());
        // A restart or a normal end is read once.
        k.save(Session { end: End::Restart, ..s.clone() }).unwrap();
        assert_eq!(k.take().map(|s| s.end), Some(End::Restart));
        assert!(!d.join(FILE).exists());
        // Forgotten: only a change writes again.
        k.save(s.clone()).unwrap();
        k.forget_until_changed(s.clone()).unwrap();
        k.save(s.clone()).unwrap();
        assert!(!d.join(FILE).exists());
        k.save(session(&["https://b.test/"], 0)).unwrap();
        assert!(d.join(FILE).exists());
        // Rubbish is removed.
        std::fs::write(d.join(FILE), b"rubbish").unwrap();
        assert_eq!(k.take(), None);
        assert!(!d.join(FILE).exists());
        drop(k);
        std::fs::remove_dir_all(&d).unwrap();
    }
}
