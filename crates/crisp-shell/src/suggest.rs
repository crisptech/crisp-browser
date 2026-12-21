//! The list under the address bar while typing: pages from history and bookmarks, nothing else. What
//! is typed is not sent anywhere until Enter.

use crate::history::{Suggestion, short};
use crate::win32::*;
use std::cell::RefCell;
use std::ptr::null_mut;

pub const MAX: usize = 8;

struct Popup {
    list: HWND,
    items: Vec<Suggestion>,
}

thread_local! {
    static POPUP: RefCell<Option<Popup>> = const { RefCell::new(None) };
}

/// The list, if it is showing.
pub fn hwnd() -> Option<HWND> {
    POPUP.with(|p| p.borrow().as_ref().filter(|p| !p.items.is_empty()).map(|p| p.list))
}

fn line(s: &Suggestion) -> String {
    let address = short(&s.url).trim_end_matches('/');
    let mark = if s.bookmarked { "  (bookmark)" } else { "" };
    if s.title.is_empty() { format!("{address}{mark}") } else { format!("{}  -  {address}{mark}", s.title) }
}

/// Shows `items` under the address box, with none chosen. An empty list hides it.
pub fn show(owner: HWND, under: HWND, font: HFONT, items: Vec<Suggestion>) {
    if items.is_empty() {
        return hide();
    }
    let list = POPUP.with(|p| p.borrow().as_ref().map(|p| p.list)).unwrap_or_else(|| create(owner));
    if list.is_null() {
        return;
    }
    let lines: Vec<Vec<u16>> = items.iter().map(|s| wide(line(s))).collect();
    POPUP.with(|p| *p.borrow_mut() = Some(Popup { list, items }));
    let mut r = RECT::default();
    // SAFETY: live windows; the texts outlive the synchronous messages. The list never takes the
    // focus, so typing goes on in the address box.
    unsafe {
        SendMessageW(list, WM_SETFONT, font as usize, 0);
        SendMessageW(list, LB_RESETCONTENT, 0, 0);
        for l in &lines {
            SendMessageW(list, LB_ADDSTRING, 0, l.as_ptr() as isize);
        }
        let row = SendMessageW(list, LB_GETITEMHEIGHT, 0, 0).max(1) as i32;
        GetWindowRect(under, &mut r);
        SetWindowPos(list, null_mut(), r.left, r.bottom, r.right - r.left, row * lines.len() as i32 + 2, SWP_NOACTIVATE | SWP_SHOWWINDOW);
        InvalidateRect(list, std::ptr::null(), 1);
    }
}

fn create(owner: HWND) -> HWND {
    let class = wide("LISTBOX");
    // SAFETY: a standard control with valid strings, owned by the browser window and destroyed
    // with it.
    unsafe {
        CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST,
            class.as_ptr(),
            std::ptr::null(),
            WS_POPUP | WS_BORDER | LBS_NOINTEGRALHEIGHT,
            0,
            0,
            10,
            10,
            owner,
            null_mut(),
            GetModuleHandleW(std::ptr::null()),
            null_mut(),
        )
    }
}

pub fn hide() {
    let list = POPUP.with(|p| {
        p.borrow_mut().as_mut().filter(|p| !p.items.is_empty()).map(|p| {
            p.items.clear();
            p.list
        })
    });
    if let Some(h) = list {
        // SAFETY: live window.
        unsafe { ShowWindow(h, SW_HIDE) };
    }
}

/// Moves the choice with the arrow keys; beyond either end none is chosen.
pub fn step(down: bool) {
    let Some(list) = hwnd() else { return };
    let count = POPUP.with(|p| p.borrow().as_ref().map_or(0, |p| p.items.len())) as isize;
    // SAFETY: live list. -1 stands for none, both here and in the control.
    unsafe {
        let at = SendMessageW(list, LB_GETCURSEL, 0, 0);
        let to = if down { (at + 2) % (count + 1) - 1 } else { (at + 1 + count) % (count + 1) - 1 };
        SendMessageW(list, LB_SETCURSEL, to as usize, 0);
    }
}

/// The address of the chosen line.
pub fn chosen() -> Option<String> {
    let list = hwnd()?;
    // SAFETY: live list.
    let at = unsafe { SendMessageW(list, LB_GETCURSEL, 0, 0) };
    item(at)
}

fn item(at: isize) -> Option<String> {
    POPUP.with(|p| p.borrow().as_ref()?.items.get(usize::try_from(at).ok()?).map(|s| s.url.clone()))
}

/// Mouse messages to the list, which are handled here so it never takes the focus: moving over a
/// line chooses it, clicking returns its address.
pub fn mouse(msg: &MSG) -> Option<String> {
    // SAFETY: live list; the position is the message's own.
    let at = unsafe { SendMessageW(msg.hwnd, LB_ITEMFROMPOINT, 0, msg.lParam) };
    // The high word says the point is outside the lines.
    let at = if at >> 16 == 0 { at } else { -1 };
    match msg.message {
        // SAFETY: as above.
        WM_MOUSEMOVE => unsafe {
            if SendMessageW(msg.hwnd, LB_GETCURSEL, 0, 0) != at {
                SendMessageW(msg.hwnd, LB_SETCURSEL, at as usize, 0);
            }
            None
        },
        WM_LBUTTONUP => item(at),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines() {
        let s = |title: &str, url: &str, bookmarked| line(&Suggestion { url: url.into(), title: title.into(), bookmarked });
        assert_eq!(s("Cat", "https://www.example.com/cat", false), "Cat  -  example.com/cat");
        assert_eq!(s("", "https://example.com/", true), "example.com  (bookmark)");
    }
}
