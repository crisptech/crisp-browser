//! Bookmarks, kept in the HTML format every browser exports and imports (Netscape's, from 1996), so
//! the file works without Crisp too.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

pub const FILE: &str = "bookmarks.html";
/// Between folder names where they are shown or typed on one line.
pub const FOLDER_GAP: &str = " / ";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Bookmark {
    pub title: String,
    pub url: String,
    /// The folders it is in, outermost first; empty for none.
    pub folder: Vec<String>,
    /// When it was added, in seconds since 1970; 0 when not known.
    pub added: u64,
}

/// Pages that can be bookmarked and imported. Others (javascript:, or another browser's own pages)
/// either run code or mean nothing here.
pub fn can_keep(url: &str) -> bool {
    ["http://", "https://", "file://"].iter().any(|s| url.get(..s.len()).is_some_and(|u| u.eq_ignore_ascii_case(s)))
}

pub fn folder_text(folder: &[String]) -> String {
    folder.join(FOLDER_GAP)
}

/// The folders in use, by name, as they are shown.
pub fn folders(list: &[Bookmark]) -> Vec<String> {
    let mut out: Vec<String> = list.iter().filter(|b| !b.folder.is_empty()).map(|b| folder_text(&b.folder)).collect();
    out.sort_by_key(|f| f.to_lowercase());
    out.dedup();
    out
}

pub fn parse_folder(text: &str) -> Vec<String> {
    text.split(FOLDER_GAP.trim()).map(str::trim).filter(|s| !s.is_empty()).map(str::to_string).collect()
}

// Reading.

/// Reads a bookmarks file. Anything not understood is skipped.
pub fn parse(html: &str) -> Vec<Bookmark> {
    let mut out = Vec::new();
    let mut folders: Vec<Option<String>> = Vec::new();
    // The heading before a list names that list.
    let mut heading: Option<String> = None;
    let mut rest = html;
    while let Some(at) = rest.find('<') {
        rest = &rest[at + 1..];
        if let Some(r) = rest.strip_prefix("!--") {
            rest = r.find("-->").map_or("", |e| &r[e + 3..]);
            continue;
        }
        let Some((tag, after)) = split_tag(rest) else { break };
        rest = after;
        let name = tag.split(|c: char| c.is_whitespace()).next().unwrap_or("").to_ascii_lowercase();
        match name.as_str() {
            "dl" => folders.push(heading.take()),
            "/dl" => {
                folders.pop();
            }
            "h3" => {
                let (text, after) = text_until(rest, "</h3");
                heading = Some(text);
                rest = after;
            }
            "a" => {
                let (title, after) = text_until(rest, "</a");
                rest = after;
                if let Some(url) = attribute(tag, "href").filter(|u| !u.trim().is_empty()) {
                    out.push(Bookmark {
                        title,
                        url: url.trim().to_string(),
                        folder: folders.iter().flatten().filter(|f| !f.is_empty()).cloned().collect(),
                        added: attribute(tag, "add_date").and_then(|d| d.trim().parse().ok()).unwrap_or(0),
                    });
                }
            }
            _ => {}
        }
    }
    out
}

/// Splits after the ">" that ends a tag; one inside quotes does not.
fn split_tag(s: &str) -> Option<(&str, &str)> {
    let mut quote = None;
    for (i, b) in s.bytes().enumerate() {
        match (quote, b) {
            (Some(q), _) if b == q => quote = None,
            (Some(_), _) => {}
            (None, b'"' | b'\'') => quote = Some(b),
            (None, b'>') => return Some((&s[..i], &s[i + 1..])),
            _ => {}
        }
    }
    None
}

/// The text up to the closing tag `end`, on one line and without tags in it.
fn text_until<'a>(s: &'a str, end: &str) -> (String, &'a str) {
    let found = s.match_indices('<').find(|(i, _)| s.as_bytes()[*i..].get(..end.len()).is_some_and(|t| t.eq_ignore_ascii_case(end.as_bytes())));
    let (inner, rest) = found.map_or((s, ""), |(i, _)| (&s[..i], &s[i..]));
    let mut text = String::new();
    let mut in_tag = false;
    for c in inner.chars() {
        match c {
            '<' => in_tag = true,
            '>' if in_tag => in_tag = false,
            _ if !in_tag => text.push(c),
            _ => {}
        }
    }
    (one_line(&unescape(&text)), rest)
}

/// The value of attribute `name` in a tag's text.
fn attribute(tag: &str, name: &str) -> Option<String> {
    let mut rest = tag.trim_start_matches(|c: char| !c.is_whitespace());
    loop {
        rest = rest.trim_start();
        let first = rest.chars().next()?;
        let end = rest.find(|c: char| c == '=' || c.is_whitespace()).unwrap_or(rest.len());
        let key = &rest[..end];
        let after = rest[end..].trim_start();
        let Some(v) = after.strip_prefix('=') else {
            rest = if end == 0 { &rest[first.len_utf8()..] } else { after };
            continue;
        };
        let v = v.trim_start();
        let (value, after) = match v.chars().next() {
            Some(q @ ('"' | '\'')) => v[1..].split_once(q).unwrap_or((&v[1..], "")),
            _ => v.split_at(v.find(char::is_whitespace).unwrap_or(v.len())),
        };
        if key.eq_ignore_ascii_case(name) {
            return Some(unescape(value));
        }
        rest = after;
    }
}

fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let known = rest.as_bytes().iter().take(12).position(|&b| b == b';').and_then(|end| {
            let c = match &rest[1..end] {
                "amp" => '&',
                "lt" => '<',
                "gt" => '>',
                "quot" => '"',
                "apos" => '\'',
                "nbsp" => ' ',
                n => {
                    let n = n.strip_prefix('#')?;
                    char::from_u32(match n.strip_prefix(['x', 'X']) {
                        Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                        None => n.parse().ok()?,
                    })?
                }
            };
            Some((c, end + 1))
        });
        let (c, used) = known.unwrap_or(('&', 1));
        out.push(c);
        rest = &rest[used..];
    }
    out.push_str(rest);
    out
}

/// Control characters and line breaks become single spaces.
pub fn one_line(s: &str) -> String {
    s.split(|c: char| c.is_whitespace() || c.is_control()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ")
}

// Writing.

pub fn render(list: &[Bookmark]) -> String {
    let mut out = String::from(
        "<!DOCTYPE NETSCAPE-Bookmark-file-1>\n<META HTTP-EQUIV=\"Content-Type\" CONTENT=\"text/html; charset=UTF-8\">\n<TITLE>Bookmarks</TITLE>\n<H1>Bookmarks</H1>\n<DL><p>\n",
    );
    let all: Vec<&Bookmark> = list.iter().collect();
    render_folder(&all, 0, &mut out);
    out.push_str("</DL><p>\n");
    out
}

/// Writes the bookmarks whose first `depth` folders are the same: first those right in that
/// folder, then each folder in it, in the order they first appear.
fn render_folder(list: &[&Bookmark], depth: usize, out: &mut String) {
    let pad = "    ".repeat(depth + 1);
    for b in list.iter().filter(|b| b.folder.len() == depth) {
        out.push_str(&format!("{pad}<DT><A HREF=\"{}\" ADD_DATE=\"{}\">{}</A>\n", escape(&b.url), b.added, escape(&b.title)));
    }
    let mut done: HashSet<&str> = HashSet::new();
    for b in list {
        let Some(name) = b.folder.get(depth) else { continue };
        if !done.insert(name) {
            continue;
        }
        let inside: Vec<&Bookmark> = list.iter().copied().filter(|x| x.folder.get(depth) == Some(name)).collect();
        out.push_str(&format!("{pad}<DT><H3>{}</H3>\n{pad}<DL><p>\n", escape(name)));
        render_folder(&inside, depth + 1, out);
        out.push_str(&format!("{pad}</DL><p>\n"));
    }
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

// The list and its file.

/// What an import did.
#[derive(Debug, Default, PartialEq)]
pub struct Imported {
    pub added: usize,
    /// Already there, with the same address in the same folder.
    pub known: usize,
    /// Not pages Crisp can open.
    pub skipped: usize,
}

type Stamp = Option<(u64, std::time::SystemTime)>;

pub struct Bookmarks {
    path: PathBuf,
    list: Vec<Bookmark>,
    /// Size and date of the file when it was last read or written.
    seen: Stamp,
}

impl Bookmarks {
    pub fn new(folder: &Path) -> Self {
        Bookmarks { path: folder.join(FILE), list: Vec::new(), seen: None }
    }

    pub fn list(&self) -> &[Bookmark] {
        &self.list
    }

    fn stamp(&self) -> Stamp {
        let m = std::fs::metadata(&self.path).ok()?;
        Some((m.len(), m.modified().ok()?))
    }

    /// Reads the file if it changed since (another Crisp window may use the same profile).
    pub fn refresh(&mut self) -> Result<(), String> {
        let now = self.stamp();
        if now.is_some() && now == self.seen {
            return Ok(());
        }
        match std::fs::read(&self.path) {
            Ok(data) => {
                let text = String::from_utf8(data).map_err(|_| format!("{} is damaged.", self.path.display()))?;
                self.list = parse(&text);
                self.seen = now;
                Ok(())
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                self.list.clear();
                self.seen = None;
                Ok(())
            }
            Err(e) => Err(format!("{} cannot be read: {e}", self.path.display())),
        }
    }

    /// Changes the list and saves it. Nothing changes when the file cannot be read or written: a
    /// file that is only locked for a moment must not be replaced by an empty list.
    pub fn change<R>(&mut self, f: impl FnOnce(&mut Vec<Bookmark>) -> R) -> Result<R, String> {
        self.refresh()?;
        let mut list = self.list.clone();
        let out = f(&mut list);
        if list != self.list {
            crate::store::write(&self.path, render(&list).as_bytes()).map_err(|e| format!("The bookmarks could not be saved: {e}"))?;
            self.list = list;
            self.seen = self.stamp();
        }
        Ok(out)
    }
}

/// Adds bookmarks from another browser's file, leaving out what is already there.
pub fn import(list: &mut Vec<Bookmark>, more: Vec<Bookmark>) -> Imported {
    let mut done = Imported::default();
    let mut known: HashSet<(String, Vec<String>)> = list.iter().map(|b| (b.url.clone(), b.folder.clone())).collect();
    for b in more {
        if !can_keep(&b.url) {
            done.skipped += 1;
        } else if known.insert((b.url.clone(), b.folder.clone())) {
            done.added += 1;
            list.push(b);
        } else {
            done.known += 1;
        }
    }
    done
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mark(title: &str, url: &str, folder: &[&str]) -> Bookmark {
        Bookmark { title: title.into(), url: url.into(), folder: folder.iter().map(|s| s.to_string()).collect(), added: 1_700_000_000 }
    }

    /// The shape Chromium browsers write.
    const CHROMIUM: &str = r##"<!DOCTYPE NETSCAPE-Bookmark-file-1>
<!-- This is an automatically generated file.
     It will be read and overwritten.
     DO NOT EDIT! <A HREF="https://no.example/">no</A> -->
<META HTTP-EQUIV="Content-Type" CONTENT="text/html; charset=UTF-8">
<TITLE>Bookmarks</TITLE>
<H1>Bookmarks</H1>
<DL><p>
    <DT><H3 ADD_DATE="1600000000" LAST_MODIFIED="1600000001" PERSONAL_TOOLBAR_FOLDER="true">Bookmarks bar</H3>
    <DL><p>
        <DT><A HREF="https://example.com/?a=1&amp;b=2" ADD_DATE="1600000002" ICON="data:image/png;base64,iVBORw0KGgo=">Tom &amp; Jerry&#39;s &lt;page&gt;</A>
        <DT><H3 ADD_DATE="1600000003">Recipes</H3>
        <DL><p>
            <DT><A HREF="https://soup.example/" ADD_DATE="1600000004">Soupe &#xE0; l'oignon</A>
        </DL><p>
        <DT><A HREF="javascript:alert(1)">Bookmarklet</A>
    </DL><p>
    <DT><A HREF="https://plain.example/">Plain</A>
</DL><p>
"##;

    #[test]
    fn reads_what_chromium_browsers_export() {
        let b = parse(CHROMIUM);
        assert_eq!(b.len(), 4);
        assert_eq!((b[0].title.as_str(), b[0].url.as_str(), b[0].added), ("Tom & Jerry's <page>", "https://example.com/?a=1&b=2", 1_600_000_002));
        assert_eq!(b[0].folder, ["Bookmarks bar"]);
        assert_eq!((b[1].title.as_str(), folder_text(&b[1].folder).as_str()), ("Soupe à l'oignon", "Bookmarks bar / Recipes"));
        assert_eq!((b[3].title.as_str(), b[3].folder.len(), b[3].added), ("Plain", 0, 0));
        let mut list = vec![mark("Mine", "https://plain.example/", &[])];
        assert_eq!(import(&mut list, b.clone()), Imported { added: 2, known: 1, skipped: 1 });
        assert_eq!(import(&mut list, b), Imported { added: 0, known: 3, skipped: 1 });
        assert_eq!(list[0].title, "Mine", "a bookmark that is there keeps its name");
    }

    #[test]
    fn odd_markup() {
        let b = parse("<dl><dt><a add_date=5 href='https://a.example/?x=\">\"'>One\n  <b>bold</b></a><DT><A NAME=x>none</A><dt><a href=https://b.example/>Two");
        assert_eq!(b.len(), 2);
        assert_eq!((b[0].url.as_str(), b[0].title.as_str(), b[0].added), ("https://a.example/?x=\">\"", "One bold", 5));
        assert_eq!((b[1].url.as_str(), b[1].title.as_str()), ("https://b.example/", "Two"));
        for s in ["", "<", "<a", "<a href", "<a href=", "<a href=\"", "</dl></dl><dl>", "&#xFFFFFFFF;", "<a href=\"x\">é&", "<a =é= href=\"https://x/\">&é;"] {
            parse(s);
        }
        assert_eq!(unescape("&amp;lt; &bogus; &#233; &"), "&lt; &bogus; é &");
    }

    #[test]
    fn what_is_written_reads_back() {
        let list = vec![
            mark("Root \"quoted\" & <b>", "https://a.example/?q=\"<>&amp;", &[]),
            mark("", "https://b.example/", &[]),
            mark("Deep", "https://c.example/", &["One / two", "Three & four"]),
            mark("Shallow", "https://d.example/", &["One / two"]),
            mark("Café 日本", "file:///C:/x%20y.html", &["日本"]),
        ];
        let mut back = parse(&render(&list));
        assert_eq!(back.len(), 5);
        // Those right in a folder come before the folders in it.
        back.swap(2, 3);
        assert_eq!(back, list);
        assert_eq!(render(&parse(&render(&list))), render(&list));
    }

    #[test]
    fn folders_as_text() {
        assert_eq!(parse_folder(" Food / Soups /  "), ["Food", "Soups"]);
        assert!(parse_folder("  ").is_empty());
        assert_eq!(folder_text(&parse_folder("A/B")), "A / B");
    }

    #[test]
    fn only_pages() {
        for ok in ["https://a/", "HTTP://a/", "file:///C:/x"] {
            assert!(can_keep(ok), "{ok}");
        }
        for no in ["javascript:alert(1)", "chrome://settings", "data:text/html,x", "about:blank", "", "http", "é"] {
            assert!(!can_keep(no), "{no}");
        }
    }

    #[test]
    fn saving_never_loses_a_file() {
        let d = std::env::temp_dir().join(format!("crisp-bookmarks-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let mut one = Bookmarks::new(&d);
        one.change(|l| l.push(mark("A", "https://a.example/", &[]))).unwrap();
        // Another Crisp with the same profile adds one; both stay.
        let mut two = Bookmarks::new(&d);
        two.change(|l| l.push(mark("Bee", "https://b.example/", &[]))).unwrap();
        one.change(|l| l.push(mark("C", "https://c.example/", &[]))).unwrap();
        assert_eq!(one.list().iter().map(|b| b.title.as_str()).collect::<Vec<_>>(), ["A", "Bee", "C"]);
        // A damaged file is left as it is, and so is the list.
        std::fs::write(d.join(FILE), [0xFF, 0xFE, 0x00, 0x41]).unwrap();
        assert!(one.change(|l| l.clear()).is_err());
        assert_eq!(std::fs::read(d.join(FILE)).unwrap(), [0xFF, 0xFE, 0x00, 0x41]);
        assert_eq!(one.list().len(), 3);
        // A file that cannot be opened, too.
        std::fs::remove_file(d.join(FILE)).unwrap();
        std::fs::create_dir(d.join(FILE)).unwrap();
        assert!(one.change(|l| l.clear()).is_err());
        assert_eq!(one.list().len(), 3);
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn a_large_file_is_read_quickly() {
        let icon = "A".repeat(2000);
        let one = format!("<DT><A HREF=\"https://x.example/\" ICON=\"data:image/png;base64,{icon}\">x</A>\n");
        let big = one.repeat(10_000);
        let t = std::time::Instant::now();
        assert_eq!(parse(&big).len(), 10_000);
        let ms = t.elapsed().as_millis();
        println!("{} MB in {ms} ms", big.len() / 1_000_000);
        assert!(ms < 5_000);
        // Many opening tags without an end must not take quadratic time.
        let t = std::time::Instant::now();
        parse(&"<a href=x>".repeat(100_000));
        assert!(t.elapsed().as_millis() < 5_000);
    }
}
