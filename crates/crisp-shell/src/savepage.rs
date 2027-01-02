//! Saves a page as a file: everything in one web archive (.mhtml), only its HTML, or a PDF. A page that is
//! a picture or a text is saved as it came. The archive is made in the page's process from what it has
//! already loaded, so saving asks the site for nothing.

use crate::ask::{Busy, notice};
use crate::browser::{main_hwnd, wk};
use crate::downloads;
use crate::filedialog::{self, ALL_FILES, Kind};
use crate::filename;
use crate::pdf;
use crate::print::{self, Printed, data_bytes, on_data, wait_for};
use crate::webkit::Ref;
use std::ffi::c_void;
use std::path::{Path, PathBuf};

const ARCHIVE: Kind = ("Web page, one file", "*.mhtml;*.mht");
const HTML: Kind = ("Web page, HTML only", "*.html;*.htm");
const PDF: Kind = ("PDF", "*.pdf");

pub fn is_html(mime: &str) -> bool {
    ["text/html", "application/xhtml+xml", "multipart/related", "application/x-mimearchive", "message/rfc822"].iter().any(|m| mime.eq_ignore_ascii_case(m))
}

/// The first ending of a kind, without the dot.
fn ending<'a>(kind: Kind<'a>) -> &'a str {
    kind.1.split(';').next().unwrap_or("").trim_start_matches("*.")
}

/// The chosen path with an ending that fits its kind, and whether one had to be added (Windows did not
/// ask about that file then).
fn with_ending(path: PathBuf, kind: Kind) -> (PathBuf, bool) {
    let has = |e: &str| path.extension().is_some_and(|x| x.eq_ignore_ascii_case(e));
    if kind == ALL_FILES || kind.1.split(';').any(|p| has(p.trim_start_matches("*."))) {
        return (path, false);
    }
    let mut p = path.into_os_string();
    p.push(".");
    p.push(ending(kind));
    (p.into(), true)
}

/// A name for the file: the page's title, or what its address ends with.
fn suggest(title: &str, url: &str, ending: Option<&str>) -> String {
    let path = url.split(['?', '#']).next().unwrap_or("").split_once("://").map_or("", |p| p.1);
    let last = path.split_once('/').map_or("", |p| p.1).rsplit('/').next().unwrap_or("");
    match ending {
        Some(e) => {
            let host = path.split('/').next().unwrap_or("");
            let name = [title, last, host].into_iter().map(str::trim).find(|n| !n.is_empty()).unwrap_or("page");
            filename::safe(&format!("{}.{e}", name.trim_end_matches(&format!(".{e}"))))
        }
        None => filename::safe(last),
    }
}

/// Asks where, then saves. `only_pdf` is the Save as PDF entry of the menu.
pub fn save(what: Printed, page: Ref, mime: &str, title: &str, url: &str, only_pdf: bool) {
    let kinds: &[Kind] = match (only_pdf, is_html(mime)) {
        _ if pdf::is_pdf(mime) => &[PDF],
        (true, _) => &[PDF],
        (_, true) => &[ARCHIVE, HTML, PDF],
        _ => &[ALL_FILES],
    };
    let end = (kinds[0] != ALL_FILES).then(|| ending(kinds[0]));
    let name = suggest(title, url, end);
    let heading = if only_pdf { "Save as PDF" } else { "Save page" };
    let folder = downloads::folder();
    let Some((path, chosen)) = filedialog::save_as(main_hwnd(), heading, kinds, folder.as_deref(), &name, end.unwrap_or("")) else { return };
    let kind = kinds[chosen.min(kinds.len() - 1)];
    let (path, added) = with_ending(path, kind);
    let made = match kind {
        PDF if pdf::is_pdf(mime) => original(page),
        PDF => print::pdf(&what).map(|r| r.map_err(str::to_string)),
        ARCHIVE => archive(page),
        _ => original(page),
    };
    let Some(made) = made else { return };
    if let Err(e) = made.and_then(|data| write(&path, &data, !added)) {
        notice(main_hwnd(), &e);
    }
}

fn write(path: &Path, data: &[u8], replace: bool) -> Result<(), String> {
    downloads::save_marked(path, data, replace).map(|_| ()).map_err(|e| format!("The page could not be saved: {e}"))
}

unsafe extern "C" fn on_archive(data: Ref, _error: Ref, context: *const c_void) {
    // SAFETY: data is live for this callback; the context is from wait_for<Vec<u8>>.
    unsafe { print::answer(context, data_bytes(data)) };
}

const NOTHING: &str = "The page could not be saved: there is nothing to save.";

/// None when the user cancelled.
fn archive(page: Ref) -> Option<Result<Vec<u8>, String>> {
    let mut busy = Busy::new("Save page", "Saving the page...")?;
    // SAFETY: the page is retained by the caller's Printed.
    let data: Vec<u8> = wait_for(&mut busy, |context| unsafe { (wk().WKPageGetContentsAsMHTMLData)(page, context, on_archive) })?;
    Some(if data.is_empty() { Err(NOTHING.into()) } else { Ok(data) })
}

/// The file as the site sent it.
fn original(page: Ref) -> Option<Result<Vec<u8>, String>> {
    let mut busy = Busy::new("Save page", "Saving the page...")?;
    // SAFETY: as above; the main frame lives as long as its page.
    let data: Vec<u8> = wait_for(&mut busy, |context| unsafe { (wk().WKPageGetMainResourceData)(page, (wk().WKPageGetMainFrame)(page), on_data, context) })?;
    Some(if data.is_empty() { Err(NOTHING.into()) } else { Ok(data) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        assert_eq!(suggest("News: today/tomorrow", "https://a.example/x", Some("mhtml")), "News_ today_tomorrow.mhtml");
        assert_eq!(suggest("", "https://a.example/docs/intro?x=1#top", Some("pdf")), "intro.pdf");
        assert_eq!(suggest(" ", "https://a.example/", Some("mhtml")), "a.example.mhtml");
        assert_eq!(suggest("report.pdf", "", Some("pdf")), "report.pdf");
        assert_eq!(suggest("cat.png 300x200", "https://a.example/i/cat.png?w=3", None), "cat.png");
        assert_eq!(suggest("", "https://a.example/", None), "download");
        assert_eq!(suggest("../../CON", "", Some("html")), ".._.._CON.html");
    }

    #[test]
    fn endings() {
        let p = |s: &str, k| with_ending(PathBuf::from(s), k);
        assert_eq!(p("C:\\a.mhtml", ARCHIVE), ("C:\\a.mhtml".into(), false));
        assert_eq!(p("C:\\a.MHT", ARCHIVE), ("C:\\a.MHT".into(), false));
        assert_eq!(p("C:\\a.mhtml", PDF), ("C:\\a.mhtml.pdf".into(), true));
        assert_eq!(p("C:\\v1.2 notes", HTML), ("C:\\v1.2 notes.html".into(), true));
        assert_eq!(p("C:\\cat", ALL_FILES), ("C:\\cat".into(), false));
    }
}
