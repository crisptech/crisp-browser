//! The browser window without its title bar and bars, over the whole screen: for a page that asked for
//! it (a video), or because the user pressed F11.
//!
//! A page that fills the screen can draw a browser of its own, so three things hold. A note of Crisp's
//! says whose page it is, in a window over the page that the page cannot reach. Esc always ends it,
//! before the page sees the key. And it ends before anything of Crisp's own is shown (browser.rs).

use crate::win32::*;
use crate::{ask, frame};
use std::cell::RefCell;
use std::ptr::null_mut;

/// How long the note stays. It comes back when the mouse goes to the top of the screen.
pub const NOTE_MS: u32 = 5_000;
/// Longer names are cut at the front: the end of a host name says whose it is.
const MAX_HOST: usize = 60;

struct Full {
    /// The user pressed F11.
    by_key: bool,
    /// The tab whose page asked.
    page: Option<usize>,
    style: isize,
    placement: WINDOWPLACEMENT,
    note: HWND,
    font: HFONT,
}

thread_local! {
    static FULL: RefCell<Option<Full>> = const { RefCell::new(None) };
}

fn with<R>(f: impl FnOnce(&mut Full) -> R) -> Option<R> {
    FULL.with(|v| v.borrow_mut().as_mut().map(f))
}

pub fn is_on() -> bool {
    with(|_| ()).is_some()
}

/// The tab whose page is full screen, if a page asked for it.
pub fn page() -> Option<usize> {
    with(|f| f.page).flatten()
}

/// What the note says. `host` is empty for a local file and for F11.
pub fn text(host: &str) -> String {
    let n = host.chars().count();
    match n {
        0 => "Full screen. Press Esc to leave.".to_string(),
        _ if n > MAX_HOST => format!("...{} is full screen. Press Esc to leave.", host.chars().skip(n - MAX_HOST).collect::<String>()),
        _ => format!("{host} is full screen. Press Esc to leave."),
    }
}

/// Covers the screen that the window is on. `page` is the tab whose page asked, None the user's F11.
pub fn enter(h: HWND, page: Option<usize>, host: &str, scale: f64) -> bool {
    if let Some(note) = with(|f| {
        f.by_key |= page.is_none();
        f.page = page.or(f.page);
        f.note
    }) {
        set_text(note, &text(host));
        place_note(h, scale);
        return true;
    }
    const NEAREST: u32 = 2;
    const SS_CENTER: u32 = 1;
    const SS_CENTERIMAGE: u32 = 0x200;
    let mut placement = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
    let mut screen = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, rcMonitor: RECT::default(), rcWork: RECT::default(), dwFlags: 0 };
    // SAFETY: live window; the structs carry their size. The note is owned by the window, so it stays
    // above it and goes with it.
    unsafe {
        if GetWindowPlacement(h, &mut placement) == 0 || GetMonitorInfoW(MonitorFromWindow(h, NEAREST), &mut screen) == 0 {
            return false;
        }
        let style = GetWindowLongPtrW(h, GWL_STYLE);
        let (class, words) = (wide("STATIC"), wide(text(host)));
        let note = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            class.as_ptr(),
            words.as_ptr(),
            WS_POPUP | WS_BORDER | SS_CENTER | SS_CENTERIMAGE | SS_NOPREFIX,
            0,
            0,
            10,
            10,
            h,
            null_mut(),
            GetModuleHandleW(std::ptr::null()),
            null_mut(),
        );
        if note.is_null() {
            return false;
        }
        let font = ui_font(15.0 * scale, 700);
        SendMessageW(note, WM_SETFONT, font as usize, 0);
        FULL.with(|v| *v.borrow_mut() = Some(Full { by_key: page.is_none(), page, style, placement, note, font }));
        frame::set_bare(h, true);
        SetWindowLongPtrW(h, GWL_STYLE, style & !(WS_OVERLAPPEDWINDOW as isize));
        let r = screen.rcMonitor;
        SetWindowPos(h, null_mut(), r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_FRAMECHANGED);
    }
    place_note(h, scale);
    true
}

/// Shows the note at the top of the window, in the middle.
fn place_note(h: HWND, scale: f64) {
    let Some((note, font)) = with(|f| (f.note, f.font)) else { return };
    let px = |v: f64| (v * scale).round() as i32;
    let mut r = RECT::default();
    // SAFETY: live windows and a live font.
    unsafe {
        GetWindowRect(h, &mut r);
        let (w, height) = ask::text_size(h, font, &window_text(note), i32::MAX / 2);
        let w = (w + px(48.0)).min(r.right - r.left);
        SetWindowPos(note, null_mut(), (r.left + r.right - w) / 2, r.top + px(24.0), w, height + px(20.0), SWP_NOACTIVATE | SWP_SHOWWINDOW);
        InvalidateRect(note, std::ptr::null(), 1);
    }
}

pub fn hide_note() {
    if let Some(note) = with(|f| f.note) {
        // SAFETY: live window.
        unsafe { ShowWindow(note, SW_HIDE) };
    }
}

/// The mouse is at the top of the screen: the note comes back. Returns whether it was hidden.
pub fn show_note_again(h: HWND, scale: f64) -> bool {
    let hidden = with(|f| f.note).is_some_and(|n| {
        // SAFETY: plain query.
        unsafe { IsWindowVisible(n) == 0 }
    });
    if hidden {
        place_note(h, scale);
    }
    hidden
}

/// The page had enough. True when the window has to leave full screen, false when F11 keeps it.
pub fn page_left(tab: usize) -> bool {
    with(|f| {
        if f.page != Some(tab) {
            return false;
        }
        f.page = None;
        !f.by_key
    }) == Some(true)
}

/// Gives the window its frame, size and place back. Returns the tab whose page still thinks it is full screen.
pub fn leave(h: HWND) -> Option<usize> {
    let f = FULL.with(|v| v.borrow_mut().take())?;
    // SAFETY: live windows; the placement is the one Windows gave. The font goes after its window.
    unsafe {
        DestroyWindow(f.note);
        DeleteObject(f.font);
        frame::set_bare(h, false);
        SetWindowLongPtrW(h, GWL_STYLE, f.style);
        SetWindowPlacement(h, &f.placement);
        SetWindowPos(h, null_mut(), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_FRAMECHANGED);
    }
    f.page
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_note_names_the_site() {
        assert_eq!(text("video.test"), "video.test is full screen. Press Esc to leave.");
        assert_eq!(text(""), "Full screen. Press Esc to leave.");
        let long = format!("bank.test.{}.evil.test", "a".repeat(200));
        let shown = text(&long);
        assert!(shown.starts_with("...aaa") && shown.contains(".evil.test is full screen"), "{shown}");
        assert!(!shown.contains("bank.test"));
        assert!(text(&"é".repeat(100)).chars().count() < 110, "no panic inside a character");
    }
}
