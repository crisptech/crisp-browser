//! Talks to the viewer that the engine puts into a tab with a PDF (`crates/crisp-pdf/viewer`). It zooms
//! by itself, so that the pages are drawn anew instead of stretched, and it puts one page at a time on
//! paper for the printer.

use crate::ask::Busy;
use crate::browser::wk;
use crate::print::{answer, wait_for};
use crate::webkit::{PrintPaper, Ref};
use std::ffi::c_void;
use std::ptr::null;

pub fn is_pdf(mime: &str) -> bool {
    ["application/pdf", "text/pdf"].iter().any(|m| mime.eq_ignore_ascii_case(m))
}

/// The viewer in a frame (null: the main frame) that shows a PDF. It lives as long as that document.
pub fn viewer(page: Ref, frame: Ref) -> Option<Ref> {
    // SAFETY: page is live, and so is the frame.
    unsafe {
        let frame = if frame.is_null() { (wk().WKPageGetMainFrame)(page) } else { frame };
        Some((wk().WKPageGetPDFViewerFrame)(page, frame)).filter(|v| !v.is_null())
    }
}

/// One zoom step up or down, or back to the size it opened with.
pub fn zoom(page: Ref, viewer: Ref, up: Option<bool>) {
    let script = wk().string(match up {
        Some(true) => "step(true)",
        Some(false) => "step(false)",
        None => "setZoom('auto')",
    });
    // SAFETY: page and viewer are live; WebKit copies the script.
    unsafe { (wk().WKPageCallPDFViewer)(page, viewer, script, null(), None) };
    wk().release(script);
}

unsafe extern "C" fn on_answer(result: Ref, _error: Ref, context: *const c_void) {
    // SAFETY: the result is live for this callback; the context is from wait_for<String>.
    unsafe {
        let text = !result.is_null() && (wk().WKGetTypeID)(result) == (wk().WKStringGetTypeID)();
        answer(context, if text { wk().read_string(result) } else { String::new() });
    }
}

/// Runs a script in the viewer that gives a text. None when the user cancelled, "" when it failed.
fn call(busy: &mut Busy, page: Ref, viewer: Ref, script: &str) -> Option<String> {
    let script = wk().string(script);
    // SAFETY: the caller keeps page and viewer.
    let text = wait_for(busy, |context| unsafe { (wk().WKPageCallPDFViewer)(page, viewer, script, context, Some(on_answer)) });
    wk().release(script);
    text
}

/// How many pages the PDF has; 0 when there is nothing to print.
pub fn pages(busy: &mut Busy, page: Ref, viewer: Ref) -> Option<usize> {
    call(busy, page, viewer, "return String(pages.length)").map(|n| n.parse().unwrap_or(0))
}

/// Draws page `number` (from 0) for the paper. Some(false) when it could not be.
pub fn put_on_paper(busy: &mut Busy, page: Ref, viewer: Ref, number: usize, paper: &PrintPaper, dpi: f64) -> Option<bool> {
    call(busy, page, viewer, &format!("return await onPaper({number}, {}, {}, {dpi})", paper.width, paper.height)).map(|a| a == "ready")
}

/// Gives the picture of the last page back.
pub fn done(page: Ref, viewer: Ref) {
    let script = wk().string("offPaper()");
    // SAFETY: the caller keeps page and viewer.
    unsafe { (wk().WKPageCallPDFViewer)(page, viewer, script, null(), None) };
    wk().release(script);
}
