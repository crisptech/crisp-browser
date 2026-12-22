//! Crisp's own message box: a text, optional fields to fill in, and one or two buttons. Used for
//! what Crisp has to say or ask, for a page's alert(), confirm() and prompt(), and for naming
//! bookmarks.

use crate::browser::main_hwnd;
use crate::win32::*;
use crate::{frame, theme};
use std::cell::RefCell;
use std::ptr::{null, null_mut};

const IDOK_COMMAND: u16 = IDOK as u16;
const ID_FIRST_FIELD: u16 = 340;
/// As in Windows' own message box.
const ID_MESSAGE: u16 = 0xFFFF;
/// A page decides the message, so the box must not grow beyond the screen.
const MAX_MESSAGE: usize = 1_500;
const MAX_LINES: usize = 16;

/// A line to fill in. With `choices` it is a list that also takes something new.
pub struct Field<'a> {
    pub label: &'a str,
    pub value: &'a str,
    pub choices: Option<&'a [String]>,
}

struct Open {
    hwnd: HWND,
    fields: Vec<HWND>,
    /// Set when the box closes: the texts, or None for Cancel.
    answer: Option<Option<Vec<String>>>,
}

thread_local! {
    /// More than one can be open: a page in another tab may ask while a box is up.
    static OPEN: RefCell<Vec<Open>> = const { RefCell::new(Vec::new()) };
}

fn with<R>(h: HWND, f: impl FnOnce(&mut Open) -> R) -> Option<R> {
    OPEN.with(|o| o.borrow_mut().iter_mut().find(|o| o.hwnd == h).map(f))
}

/// The message cut to a size that fits the screen.
fn shorten(message: &str) -> String {
    let lines: Vec<&str> = message.lines().take(MAX_LINES + 1).collect();
    let mut text: String = lines[..lines.len().min(MAX_LINES)].join("\r\n");
    let cut = text.char_indices().nth(MAX_MESSAGE).map(|(i, _)| i);
    if let Some(i) = cut {
        text.truncate(i);
    }
    if cut.is_some() || lines.len() > MAX_LINES {
        text.push_str("...");
    }
    text
}

/// Says something and waits for OK.
pub fn notice(owner: HWND, text: &str) {
    show(owner, "Crisp", text, &[], &["OK"], 0);
}

/// Asks before something that cannot be taken back. Enter chooses `no`.
pub fn confirm(owner: HWND, text: &str, yes: &str, no: &str) -> bool {
    show(owner, "Crisp", text, &[], &[yes, no], 1).is_some()
}

/// A page's alert() (`question` false) or confirm().
pub fn page_box(title: &str, text: &str, question: bool) -> bool {
    show(main_hwnd(), title, text, &[], if question { &["OK", "Cancel"] } else { &["OK"] }, 0).is_some()
}

/// Shows fields to fill in. None means Cancel.
pub fn ask(owner: HWND, title: &str, message: &str, fields: &[Field]) -> Option<Vec<String>> {
    show(owner, title, message, fields, &["OK", "Cancel"], 0)
}

/// Shows the box and waits. The first button gives the texts of the fields, the second None.
/// `owner` and the browser window take no input meanwhile. Without fields the keyboard starts on
/// button number `focus`.
fn show(owner: HWND, title: &str, message: &str, fields: &[Field], labels: &[&str], focus: usize) -> Option<Vec<String>> {
    // SAFETY: Win32 window creation with NUL-terminated strings; every handle used is alive until
    // DestroyWindow below, and the font until the window that uses it is gone.
    unsafe {
        let instance = GetModuleHandleW(null());
        let class = wide("CrispAsk");
        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            style: 0,
            lpfnWndProc: wndproc,
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: instance,
            hIcon: null_mut(),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW as *const u16),
            hbrBackground: null_mut(),
            lpszMenuName: null(),
            lpszClassName: class.as_ptr(),
            hIconSm: null_mut(),
        };
        RegisterClassExW(&wc);
        let scale = theme::scale(GetDpiForWindow(owner));
        let px = |v: f64| (v * scale).round() as i32;
        let caption = wide(title);
        let hwnd = CreateWindowExW(WS_EX_DLGMODALFRAME, class.as_ptr(), caption.as_ptr(), WS_POPUP | WS_CAPTION | WS_SYSMENU | WS_CLIPCHILDREN, 0, 0, 100, 100, owner, null_mut(), instance, null_mut());
        if hwnd.is_null() {
            return None;
        }
        let font = ui_font(11.0 * scale, 400);
        let child = |class: &str, text: &str, style: u32, ex: u32, id: u16, r: [i32; 4]| -> HWND {
            let (cl, tx) = (wide(class), wide(text));
            let h = CreateWindowExW(ex, cl.as_ptr(), tx.as_ptr(), WS_CHILD | WS_VISIBLE | style, r[0], r[1], r[2], r[3], hwnd, id as usize as HMENU, instance, null_mut());
            SendMessageW(h, WM_SETFONT, font as usize, 1);
            h
        };
        let (pad, width, row) = (px(12.0), px(430.0), px(22.0));
        let mut y = frame::title_height(scale) + pad;
        let message = shorten(message);
        if !message.is_empty() {
            let h = text_size(hwnd, font, &message, width - 2 * pad).1.min(px(320.0));
            child("STATIC", &message, SS_LEFT | SS_NOPREFIX | SS_EDITCONTROL, 0, ID_MESSAGE, [pad, y, width - 2 * pad, h]);
            y += h + px(10.0);
        }
        let label_w = if fields.iter().any(|f| !f.label.is_empty()) { px(56.0) } else { 0 };
        let mut edits = Vec::new();
        for (i, f) in fields.iter().enumerate() {
            if label_w > 0 {
                child("STATIC", f.label, SS_LEFT, 0, 0, [pad, y + px(4.0), label_w, row - px(4.0)]);
            }
            let (id, x, w) = (ID_FIRST_FIELD + i as u16, pad + label_w, width - 2 * pad - label_w);
            let e = match f.choices {
                Some(choices) => {
                    // The height counts the open list.
                    let e = child("COMBOBOX", "", WS_TABSTOP | WS_VSCROLL | CBS_DROPDOWN | CBS_AUTOHSCROLL, 0, id, [x, y, w, row * 9]);
                    SendMessageW(e, CB_LIMITTEXT, 0, 0);
                    for c in choices {
                        let c = wide(c);
                        SendMessageW(e, CB_ADDSTRING, 0, c.as_ptr() as isize);
                    }
                    e
                }
                None => {
                    let e = child("EDIT", "", WS_TABSTOP | ES_AUTOHSCROLL, WS_EX_CLIENTEDGE, id, [x, y, w, row]);
                    SendMessageW(e, EM_SETLIMITTEXT, 0, 0);
                    e
                }
            };
            set_text(e, f.value);
            edits.push(e);
            y += row + px(8.0);
        }
        y += px(4.0);
        let bh = px(24.0);
        let mut x = width - pad;
        let mut buttons = Vec::new();
        for (i, label) in labels.iter().enumerate().rev() {
            let bw = (text_size(hwnd, font, label, width).0 + px(24.0)).max(px(80.0));
            x -= bw;
            let (style, id) = if i == 0 { (BS_DEFPUSHBUTTON, IDOK_COMMAND) } else { (BS_PUSHBUTTON, IDCANCEL as u16) };
            buttons.insert(0, (label, id, style, [x, y, bw, bh]));
            x -= px(8.0);
        }
        // Made from left to right, the order in which Tab goes through them.
        let buttons: Vec<HWND> = buttons.into_iter().map(|(label, id, style, r)| child("BUTTON", label, WS_TABSTOP | style, 0, id, r)).collect();
        y += bh + pad;
        frame::install(hwnd);

        // Centred on its owner, with the frame Windows draws around the inside.
        let (mut outer, mut inner, mut around) = (RECT::default(), RECT::default(), RECT::default());
        GetWindowRect(hwnd, &mut outer);
        GetClientRect(hwnd, &mut inner);
        GetWindowRect(owner, &mut around);
        let w = width + (outer.right - outer.left) - inner.right;
        let h = y + (outer.bottom - outer.top) - inner.bottom;
        let left = around.left + (around.right - around.left - w) / 2;
        let top = (around.top + (around.bottom - around.top - h) / 3).max(0);
        SetWindowPos(hwnd, null_mut(), left, top, w, h, SWP_NOZORDER | SWP_NOACTIVATE);
        frame::fit(hwnd);

        let first = edits.first().copied();
        OPEN.with(|o| o.borrow_mut().push(Open { hwnd, fields: edits, answer: None }));
        // EnableWindow says whether the window took no input already; then it stays that way.
        let mut disabled = vec![owner];
        if main_hwnd() != owner {
            disabled.push(main_hwnd());
        }
        disabled.retain(|&h| EnableWindow(h, 0) == 0);
        ShowWindow(hwnd, SW_SHOW);
        match first {
            Some(e) => {
                SetFocus(e);
                SendMessageW(e, EM_SETSEL, 0, -1);
            }
            None => {
                SetFocus(buttons[focus.min(buttons.len() - 1)]);
            }
        }

        let mut msg: MSG = std::mem::zeroed();
        while with(hwnd, |o| o.answer.is_none()) == Some(true) {
            if GetMessageW(&mut msg, null_mut(), 0, 0) <= 0 {
                // The browser is ending: let its own loop see that too.
                PostQuitMessage(msg.wParam as i32);
                break;
            }
            if !theme::dialog_message(hwnd, &msg) {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        // Before the box goes, or Windows would activate another program's window.
        for h in disabled {
            EnableWindow(h, 1);
        }
        let closed = OPEN.with(|o| {
            let mut o = o.borrow_mut();
            o.iter().position(|o| o.hwnd == hwnd).map(|i| o.remove(i))
        });
        DestroyWindow(hwnd);
        DeleteObject(font);
        closed.and_then(|o| o.answer).flatten()
    }
}

/// Width and height of a text broken into lines of at most `width`.
pub unsafe fn text_size(hwnd: HWND, font: HFONT, text: &str, width: i32) -> (i32, i32) {
    const DT_EDITCONTROL: u32 = 0x2000;
    let w = wide(text);
    let mut r = RECT { left: 0, top: 0, right: width, bottom: 0 };
    // SAFETY: the device context is released after the old font is put back.
    unsafe {
        let dc = GetDC(hwnd);
        let old = SelectObject(dc, font);
        DrawTextW(dc, w.as_ptr(), -1, &mut r, DT_WORDBREAK | DT_CALCRECT | DT_NOPREFIX | DT_EDITCONTROL);
        SelectObject(dc, old);
        ReleaseDC(hwnd, dc);
    }
    (r.right, r.bottom)
}

unsafe extern "system" fn wndproc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if let Some(r) = frame::handle(h, msg, wp, lp) {
        return r;
    }
    match msg {
        WM_COMMAND if (wp >> 16) as u16 == BN_CLICKED && wp as u16 == IDOK_COMMAND => {
            let fields = with(h, |o| o.fields.clone()).unwrap_or_default();
            let texts = fields.into_iter().map(window_text).collect();
            with(h, |o| o.answer = Some(Some(texts)));
        }
        WM_COMMAND if (wp >> 16) as u16 == BN_CLICKED && wp as i32 == IDCANCEL => {
            with(h, |o| o.answer = Some(None));
        }
        WM_CLOSE | WM_DESTROY => {
            with(h, |o| o.answer.get_or_insert(None).is_some());
        }
        // SAFETY: default handling for everything else.
        _ => return unsafe { DefWindowProcW(h, msg, wp, lp) },
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_messages_are_cut() {
        assert_eq!(shorten("Line one\nHow many?"), "Line one\r\nHow many?");
        assert_eq!(shorten(""), "");
        let many = shorten(&"x\n".repeat(100));
        assert_eq!(many.lines().count(), MAX_LINES);
        assert!(many.ends_with("x..."));
        let long = shorten(&"é".repeat(5_000));
        assert_eq!(long.chars().count(), MAX_MESSAGE + 3);
    }
}
