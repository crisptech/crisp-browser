//! "Choose file" buttons. The page only says what kinds it would like; the user picks in Windows' own
//! window, whose title names the site. The browser process then opens those files read-only and hands
//! them to WebKit's sandboxed network process (patch 0029). The page learns their names, sizes and
//! dates, not the folder, and nothing else on the disk.

use crate::address;
use crate::ask::notice;
use crate::browser::{self, main_hwnd, wk};
use crate::filedialog::{self, ALL_FILES};
use crate::webkit::Ref;
use std::ffi::c_void;
use std::path::Path;

/// WKPageUIClient's runOpenPanel. Must answer the listener once.
pub unsafe extern "C" fn on_open_panel(page: Ref, frame: Ref, parameters: Ref, listener: Ref, info: *const c_void) {
    let wk = wk();
    // SAFETY: all objects are live for this callback, and WebKit holds the listener while it waits;
    // copied arrays and URLs are released after use.
    unsafe {
        (wk.WKRetain)(listener);
        let mut urls: Vec<Ref> = Vec::new();
        if (wk.WKOpenPanelParametersGetAllowsDirectories)(parameters) {
            notice(main_hwnd(), "This page asks for a whole folder. Crisp cannot send folders yet.");
        } else {
            let url = if frame.is_null() { wk.take_url((wk.WKPageCopyActiveURL)(page)) } else { wk.take_url((wk.WKFrameCopyURL)(frame)) };
            let title = format!("Upload to {}", address::site(&url).unwrap_or("this page"));
            let wanted = patterns(&strings((wk.WKOpenPanelParametersCopyAcceptedMIMETypes)(parameters)), &strings((wk.WKOpenPanelParametersCopyAcceptedFileExtensions)(parameters)));
            let wanted = wanted.join(";");
            let kinds = [("Files this page asks for", wanted.as_str()), ALL_FILES];
            let kinds = if wanted.is_empty() { &kinds[1..] } else { &kinds[..] };
            let files = filedialog::open(main_hwnd(), &title, kinds, (wk.WKOpenPanelParametersGetAllowsMultipleFiles)(parameters));
            urls = files.iter().filter_map(|f| file_url(f)).map(|u| wk.url(&u)).collect();
            if urls.len() < files.len() {
                notice(main_hwnd(), "A file whose name has characters Crisp cannot use was left out.");
            }
        }
        if urls.is_empty() {
            (wk.WKOpenPanelResultListenerCancel)(listener);
        } else {
            browser::files_picked(info as usize);
            // The arrays take over the references.
            let files = (wk.WKArrayCreateAdoptingValues)(urls.as_ptr(), urls.len());
            let types = (wk.WKArrayCreateAdoptingValues)(std::ptr::null(), 0);
            (wk.WKOpenPanelResultListenerChooseFiles)(listener, files, types);
            wk.release(files);
            wk.release(types);
        }
        wk.release(listener);
    }
}

/// Reads and releases a +1 array of strings.
fn strings(array: Ref) -> Vec<String> {
    let wk = wk();
    if array.is_null() {
        return Vec::new();
    }
    // SAFETY: a live array of WKStrings.
    let out = unsafe { (0..(wk.WKArrayGetSize)(array)).map(|i| wk.read_string((wk.WKArrayGetItemAtIndex)(array, i))).collect() };
    wk.release(array);
    out
}

/// The form WebKit turns back into the same path: it takes everything after "file:///".
fn file_url(path: &Path) -> Option<String> {
    let mut out = String::from("file:///");
    for b in path.to_str()?.replace('\\', "/").bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' | b'/' | b':' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    Some(out)
}

/// File name endings for the types pages ask for most. Others are found under "All files".
const TYPES: [(&str, &str); 34] = [
    ("image/jpeg", "jpg jpeg"),
    ("image/png", "png"),
    ("image/gif", "gif"),
    ("image/webp", "webp"),
    ("image/avif", "avif"),
    ("image/heic", "heic heif"),
    ("image/svg+xml", "svg"),
    ("image/bmp", "bmp"),
    ("image/tiff", "tif tiff"),
    ("image/x-icon", "ico"),
    ("video/mp4", "mp4 m4v"),
    ("video/webm", "webm"),
    ("video/quicktime", "mov"),
    ("video/x-matroska", "mkv"),
    ("video/x-msvideo", "avi"),
    ("audio/mpeg", "mp3"),
    ("audio/mp4", "m4a"),
    ("audio/wav", "wav"),
    ("audio/ogg", "ogg opus"),
    ("audio/flac", "flac"),
    ("text/plain", "txt"),
    ("text/csv", "csv"),
    ("text/html", "html htm"),
    ("text/calendar", "ics"),
    ("application/json", "json"),
    ("application/xml", "xml"),
    ("application/pdf", "pdf"),
    ("application/zip", "zip"),
    ("application/rtf", "rtf"),
    ("application/msword", "doc"),
    ("application/vnd.ms-excel", "xls"),
    ("application/vnd.openxmlformats-officedocument.wordprocessingml.document", "docx"),
    ("application/vnd.openxmlformats-officedocument.spreadsheetml.sheet", "xlsx"),
    ("application/vnd.openxmlformats-officedocument.presentationml.presentation", "pptx"),
];

/// What the page asks for as patterns, such as "*.png". Empty when it names a type that is not in
/// the list, because then the choice would hide files it takes.
fn patterns(types: &[String], endings: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut add = |e: &str| {
        let p = format!("*.{}", e.to_ascii_lowercase());
        if !out.contains(&p) {
            out.push(p);
        }
    };
    for e in endings {
        let e = e.trim().trim_start_matches('.');
        if !e.is_empty() && e.len() <= 20 && e.chars().all(|c| c.is_alphanumeric() || "._-+".contains(c)) {
            add(e);
        }
    }
    for t in types {
        let t = t.trim().to_ascii_lowercase();
        let group = t.strip_suffix('*').filter(|g| g.ends_with('/'));
        let known: Vec<&str> = TYPES.iter().filter(|(name, _)| group.map_or(*name == t, |g| name.starts_with(g))).flat_map(|(_, e)| e.split(' ')).collect();
        if known.is_empty() {
            return Vec::new();
        }
        known.into_iter().for_each(&mut add);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_the_page_asks_for() {
        let p = |t: &[&str], e: &[&str]| patterns(&t.iter().map(|s| s.to_string()).collect::<Vec<_>>(), &e.iter().map(|s| s.to_string()).collect::<Vec<_>>()).join(";");
        assert_eq!(p(&["image/png"], &[".txt"]), "*.txt;*.png");
        assert_eq!(p(&["image/jpeg", "IMAGE/PNG"], &[".JPG"]), "*.jpg;*.jpeg;*.png");
        assert!(p(&["image/*"], &[]).starts_with("*.jpg;*.jpeg;*.png;*.gif"));
        assert!(!p(&["image/*"], &[]).contains("mp4"));
        assert_eq!(p(&["image/png", "application/x-unknown"], &[]), "", "unknown types show everything");
        assert_eq!(p(&[], &[".a;b", ". ", "..", ".tar.gz"]), "*.tar.gz");
        assert_eq!(p(&["*/*"], &[]), "");
        assert_eq!(p(&[], &[]), "");
    }

    #[test]
    fn paths_as_urls() {
        assert_eq!(file_url(Path::new(r"C:\My files\a#1 100%.txt")).unwrap(), "file:///C:/My%20files/a%231%20100%25.txt");
        assert_eq!(file_url(Path::new("C:\\caf\u{e9}?.txt")).unwrap(), "file:///C:/caf%C3%A9%3F.txt");
        // A share: WebKit drops one slash and gives Windows "//server/share/a.txt".
        assert_eq!(file_url(Path::new(r"\\server\share\a.txt")).unwrap(), "file://///server/share/a.txt");
        use std::os::windows::ffi::OsStringExt;
        assert_eq!(file_url(Path::new(&std::ffi::OsString::from_wide(&[0x43, 0x3A, 0x5C, 0xD800]))), None);
    }
}
