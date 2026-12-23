//! Names for downloaded files. The site suggests the name, so it is treated as hostile: it must
//! not leave the chosen folder, name a Windows device, hide its real ending or make Explorer run
//! something just by showing the folder.

/// Ending of a file that is still being downloaded.
pub const PART: &str = ".crisp-part";
const MAX_UNITS: usize = 180;
const MAX_EXTENSION: usize = 20;

/// File types Explorer reads by itself when it shows a folder; they can point it at a server.
const READ_BY_EXPLORER: [&str; 7] = ["lnk", "scf", "url", "local", "library-ms", "search-ms", "searchconnector-ms"];

/// Characters that draw nothing or turn the reading direction, so "exe.gpj" could look like a picture.
fn invisible(c: char) -> bool {
    matches!(c, '\u{200B}'..='\u{200F}' | '\u{2028}'..='\u{202E}' | '\u{2060}'..='\u{206F}' | '\u{FEFF}' | '\u{00AD}' | '\u{061C}')
}

fn is_device(stem: &str) -> bool {
    let s = stem.trim_end().to_ascii_uppercase();
    if matches!(s.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$") {
        return true;
    }
    let mut c = s.chars();
    let head: String = c.by_ref().take(3).collect();
    (head == "COM" || head == "LPT") && matches!((c.next(), c.next()), (Some('0'..='9' | '\u{B9}' | '\u{B2}' | '\u{B3}'), None))
}

/// `name` split before its last dot (the ending keeps the dot); a leading dot is not an ending.
fn split(name: &str) -> (&str, &str) {
    match name.rfind('.') {
        Some(i) if i > 0 => name.split_at(i),
        _ => (name, ""),
    }
}

fn cut(s: &str, units: usize) -> String {
    let mut left = units;
    s.chars()
        .take_while(|c| {
            let fits = c.len_utf16() <= left;
            left = left.saturating_sub(c.len_utf16());
            fits
        })
        .collect()
}

/// A safe file name for what the site suggested; "download" when nothing is left of it.
pub fn safe(suggested: &str) -> String {
    let cleaned: String = suggested
        .chars()
        .filter(|&c| !invisible(c))
        .map(|c| if c.is_control() || r#"<>:"/\|?*"#.contains(c) { '_' } else { c })
        .collect();
    // Windows drops dots and spaces at the end, which would change the ending after the checks.
    let name = cleaned.trim().trim_end_matches(['.', ' ']);
    if name.is_empty() || name.chars().all(|c| c == '_' || c == '.') {
        return "download".into();
    }
    let (stem, ext) = split(name);
    let ext = if ext.encode_utf16().count() <= MAX_EXTENSION { ext } else { "" };
    let stem = if ext.is_empty() { name } else { stem };
    let mut out = format!("{}{ext}", cut(stem, MAX_UNITS - ext.encode_utf16().count()));
    out.truncate(out.trim_end_matches(['.', ' ']).len());
    if is_device(out.split('.').next().unwrap_or("")) || out.eq_ignore_ascii_case("desktop.ini") {
        out.insert(0, '_');
    }
    if READ_BY_EXPLORER.iter().any(|x| split(&out).1.get(1..).is_some_and(|e| e.eq_ignore_ascii_case(x))) {
        out.push_str(".download");
    }
    out
}

/// `name`, or "name (1).ext" and so on for the first one that is not `taken`.
pub fn unique(name: &str, taken: impl Fn(&str) -> bool) -> String {
    if !taken(name) {
        return name.to_string();
    }
    let (stem, ext) = split(name);
    (1..).map(|n| format!("{stem} ({n}){ext}")).find(|n| !taken(n)).unwrap_or_default()
}

/// Files that are never text, for sites that do not say what they send.
const NOT_A_PAGE: [&str; 16] = ["zip", "7z", "rar", "gz", "xz", "zst", "exe", "msi", "msix", "iso", "img", "bin", "dmg", "apk", "jar", "cab"];

#[derive(Debug, PartialEq)]
pub enum Answer {
    Show,
    Save,
    /// The site has nothing to show: the page that is there stays.
    Nothing,
}

/// A saved page belongs in a file the user opened. One that a site sends could pose as pages of others.
fn web_archive(mime: &str, path: &str) -> bool {
    let kind = ["multipart/related", "application/x-mimearchive", "message/rfc822"].iter().any(|m| mime.eq_ignore_ascii_case(m));
    kind && !path.get(..5).is_some_and(|s| s.eq_ignore_ascii_case("file:"))
}

/// What to do with a site's answer. `can_show` is WebKit's opinion of the type, which is "no" when
/// the site names none; such an answer is shown unless its address plainly names a file.
pub fn answer(status: i32, attachment: bool, mime: &str, can_show: bool, url: &str) -> Answer {
    let path = url.split(['?', '#']).next().unwrap_or("");
    let file = || path.rsplit('/').next().unwrap_or("").rsplit_once('.').is_some_and(|(_, e)| NOT_A_PAGE.iter().any(|n| e.eq_ignore_ascii_case(n)));
    match status {
        204 | 205 => Answer::Nothing,
        _ if attachment || web_archive(mime, path) => Answer::Save,
        _ if mime.is_empty() => if file() { Answer::Save } else { Answer::Show },
        _ => if can_show { Answer::Show } else { Answer::Save },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_are_shown_saved_or_ignored() {
        assert_eq!(answer(200, false, "text/html", true, "index.html"), Answer::Show);
        assert_eq!(answer(200, true, "text/html", true, "index.html"), Answer::Save);
        assert_eq!(answer(200, false, "application/zip", false, "a.zip"), Answer::Save);
        // Saved pages are only shown from this PC.
        assert_eq!(answer(200, false, "multipart/related", true, "https://a.com/x.mhtml"), Answer::Save);
        assert_eq!(answer(0, false, "Application/X-MimeArchive", true, "blob:https://a.com/1"), Answer::Save);
        assert_eq!(answer(0, false, "application/x-mimearchive", true, "file:///C:/x.mhtml"), Answer::Show);
        // No type at all.
        assert_eq!(answer(200, false, "", false, "http://a.zip/page?f=b.zip"), Answer::Show);
        assert_eq!(answer(200, false, "", false, "http://a.com/setup.EXE?v=1"), Answer::Save);
        assert_eq!(answer(200, true, "", false, "page"), Answer::Save);
        // No content.
        for status in [204, 205] {
            assert_eq!(answer(status, false, "", false, "a.zip"), Answer::Nothing);
            assert_eq!(answer(status, true, "application/zip", false, "a.zip"), Answer::Nothing);
        }
        // Addresses without a status, such as data: and file:.
        assert_eq!(answer(0, false, "text/plain", true, ""), Answer::Show);
    }

    #[test]
    fn ordinary_names_stay() {
        for n in ["report.pdf", "Crisp 0.16.0 (64-bit).zip", "archive.tar.gz", ".gitignore", "r\u{e9}sum\u{e9}.docx", "\u{65e5}\u{672c}.txt", "a & b.txt"] {
            assert_eq!(safe(n), n);
        }
    }

    #[test]
    fn cannot_leave_the_folder_or_name_a_stream() {
        assert_eq!(safe(r"..\..\evil.exe"), ".._.._evil.exe");
        assert_eq!(safe("C:/Windows/x.dll"), "C__Windows_x.dll");
        assert_eq!(safe("a.txt:hidden"), "a.txt_hidden");
        for n in ["", "   ", ".", "..", "...", "/", "\u{200B}"] {
            assert_eq!(safe(n), "download", "{n:?}");
        }
        for n in [r"\\server\share\x", "a\nb\0c.txt", "x\\", "con/../y"] {
            assert!(!safe(n).contains(['\\', '/', ':', '\n', '\0']), "{n:?}");
        }
    }

    #[test]
    fn devices_and_hidden_endings() {
        assert_eq!(safe("CON"), "_CON");
        assert_eq!(safe("nul.txt"), "_nul.txt");
        assert_eq!(safe("COM1.tar.gz"), "_COM1.tar.gz");
        assert_eq!(safe("lpt\u{B9}"), "_lpt\u{B9}");
        assert_eq!(safe("com10.txt"), "com10.txt");
        assert_eq!(safe("console.log"), "console.log");
        assert_eq!(safe("setup.exe. . "), "setup.exe");
        assert_eq!(safe("photo\u{202E}gpj.exe"), "photogpj.exe");
        assert_eq!(safe("Desktop.INI"), "_Desktop.INI");
    }

    #[test]
    fn files_explorer_reads_by_itself_get_another_ending() {
        assert_eq!(safe("free.lnk"), "free.lnk.download");
        assert_eq!(safe("x.SCF"), "x.SCF.download");
        assert_eq!(safe("x.lnk."), "x.lnk.download");
        assert_eq!(safe("x.url.txt"), "x.url.txt");
    }

    #[test]
    fn long_names_keep_their_ending() {
        let n = safe(&format!("{}.zip", "a".repeat(400)));
        assert_eq!(n.len(), MAX_UNITS);
        assert!(n.ends_with("a.zip"));
        let wide = safe(&format!("{}.zip", "\u{1F600}".repeat(400)));
        assert!(wide.encode_utf16().count() <= MAX_UNITS && wide.ends_with(".zip"));
        assert!(safe(&format!("x.{}", "b".repeat(300))).len() <= MAX_UNITS);
    }

    #[test]
    fn a_second_file_gets_a_number() {
        let there = ["a.zip", "a (1).zip", "b"];
        let taken = |n: &str| there.contains(&n);
        assert_eq!(unique("a.zip", taken), "a (2).zip");
        assert_eq!(unique("b", taken), "b (1)");
        assert_eq!(unique("c.zip", taken), "c.zip");
    }
}
