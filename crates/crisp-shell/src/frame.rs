//! Crisp's own title bar, with minimize, maximize and close, for each of its windows.
//!
//! Windows still owns the window: moving, resizing, snapping, the window menu (Alt+Space or a right
//! click) and the animations all work as usual. Only the top part belongs to the window's own area
//! and is drawn here, and Windows is told what is where in it (WM_NCHITTEST).

use crate::theme::{self, off_screen};
use crate::win32::*;
use std::cell::RefCell;
use std::ptr::null_mut;

/// Heights at 100%.
const HEIGHT: f64 = 24.0;
const BUTTON: (f64, f64) = (20.0, 17.0);

#[derive(Clone, Copy)]
struct Frame {
    hwnd: HWND,
    active: bool,
    /// The button the mouse went down on, and whether it is still over it.
    pressed: Option<(isize, bool)>,
    scale: f64,
    /// No title bar and no frame: the window covers the screen (fullscreen.rs).
    bare: bool,
}

thread_local! {
    static FRAMES: RefCell<Vec<Frame>> = const { RefCell::new(Vec::new()) };
}

fn with<R>(h: HWND, f: impl FnOnce(&mut Frame) -> R) -> Option<R> {
    FRAMES.with(|v| v.borrow_mut().iter_mut().find(|x| x.hwnd == h).map(f))
}

fn scale_of(h: HWND) -> f64 {
    // SAFETY: plain query.
    theme::scale(unsafe { GetDpiForWindow(h) })
}

fn height(h: HWND) -> i32 {
    if with(h, |f| f.bare) == Some(true) { 0 } else { title_height(scale_of(h)) }
}

/// Takes the title bar and the frame away, or gives them back. The caller moves the window right after.
pub fn set_bare(h: HWND, bare: bool) {
    with(h, |f| f.bare = bare);
}

/// Gives a new window the title bar and Crisp's colours. Its controls must exist already.
pub fn install(h: HWND) {
    FRAMES.with(|v| v.borrow_mut().push(Frame { hwnd: h, active: false, pressed: None, scale: scale_of(h), bare: false }));
    theme::window(h);
    theme::controls(h);
    // SAFETY: live window; makes Windows ask for the frame's size again.
    unsafe { SetWindowPos(h, null_mut(), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED) };
    if style(h) & WS_THICKFRAME != 0 {
        fit(h);
    }
}

/// The part of the window below the title bar.
pub fn client(h: HWND) -> RECT {
    let mut r = RECT::default();
    // SAFETY: live window.
    unsafe { GetClientRect(h, &mut r) };
    r.top = height(h).min(r.bottom);
    r
}

/// The buttons a window with this style has, from the right: what they are and where.
fn buttons(style: u32, width: i32, scale: f64) -> Vec<(isize, RECT)> {
    let px = |v: f64| (v * scale).round() as i32;
    let (w, h) = (px(BUTTON.0), px(BUTTON.1));
    let top = (px(HEIGHT) - h) / 2;
    let mut right = width - px(3.0);
    let mut out = Vec::new();
    for (what, needs, gap) in [(HTCLOSE, WS_SYSMENU, px(2.0)), (HTMAXBUTTON, WS_MAXIMIZEBOX, 0), (HTMINBUTTON, WS_MINIMIZEBOX, 0)] {
        if style & needs != 0 {
            out.push((what, RECT { left: right - w, top, right, bottom: top + h }));
            right -= w + gap;
        }
    }
    out
}

fn style(h: HWND) -> u32 {
    // SAFETY: plain query.
    unsafe { GetWindowLongPtrW(h, GWL_STYLE) as u32 }
}

/// What is at a point of the window's own area.
fn hit(x: i32, y: i32, width: i32, style: u32, scale: f64, edge: i32) -> isize {
    if y >= title_height(scale) {
        return HTCLIENT;
    }
    if y < edge {
        return if x < 2 * edge { HTTOPLEFT } else if x >= width - 2 * edge { HTTOPRIGHT } else { HTTOP };
    }
    let list = buttons(style, width, scale);
    // The buttons reach the top and right edges, so a maximized window closes from its corner.
    list.iter().find(|(what, r)| x >= r.left && (x < r.right || *what == HTCLOSE)).map_or(HTCAPTION, |b| b.0)
}

fn hit_test(h: HWND, x: i32, y: i32) -> isize {
    let mut rc = RECT::default();
    // SAFETY: live window.
    let edge = unsafe {
        GetClientRect(h, &mut rc);
        if style(h) & WS_THICKFRAME != 0 && IsZoomed(h) == 0 { (4.0 * GetDpiForWindow(h) as f64 / 96.0).round() as i32 } else { 0 }
    };
    hit(x, y, rc.right, style(h), scale_of(h), edge)
}

fn redraw(h: HWND) {
    let mut r = RECT::default();
    // SAFETY: live window.
    unsafe {
        GetClientRect(h, &mut r);
        r.bottom = height(h);
        InvalidateRect(h, &r, 0);
    }
}

fn point(lp: LPARAM) -> POINT {
    POINT { x: lp as i16 as i32, y: (lp >> 16) as i16 as i32 }
}

/// Called first by the window procedure of each Crisp window. Some means the message is dealt with.
pub fn handle(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
    let me = with(h, |f| *f)?;
    // SAFETY: Windows' own handling, for the message it sent.
    let windows = || unsafe { DefWindowProcW(h, msg, wp, lp) };
    let button = matches!(wp as isize, HTCLOSE | HTMAXBUTTON | HTMINBUTTON);
    // SAFETY: lParam is what each message documents; all windows are live.
    unsafe {
        match msg {
            WM_NCCALCSIZE if me.bare => Some(0),
            WM_NCHITTEST if me.bare => Some(HTCLIENT),
            WM_NCCALCSIZE if wp != 0 => {
                let p = &mut *(lp as *mut NCCALCSIZE_PARAMS);
                let top = p.rgrc[0].top;
                let r = windows();
                // A maximized window reaches beyond the screen by the width of its frame.
                let dpi = GetDpiForWindow(h);
                let beyond = if IsZoomed(h) != 0 { GetSystemMetricsForDpi(SM_CYSIZEFRAME, dpi) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi) } else { 0 };
                p.rgrc[0].top = top + beyond;
                Some(r)
            }
            WM_NCHITTEST => {
                let r = windows();
                if r != HTCLIENT {
                    return Some(r);
                }
                let mut p = point(lp);
                ScreenToClient(h, &mut p);
                Some(hit_test(h, p.x, p.y))
            }
            WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK if button => {
                with(h, |f| f.pressed = Some((wp as isize, true)));
                SetCapture(h);
                redraw(h);
                Some(0)
            }
            WM_NCLBUTTONUP if button => Some(0),
            WM_MOUSEMOVE => {
                let (what, was) = me.pressed?;
                let p = point(lp);
                let over = hit_test(h, p.x, p.y) == what && p.y >= 0;
                if over != was {
                    with(h, |f| f.pressed = Some((what, over)));
                    redraw(h);
                }
                Some(0)
            }
            WM_LBUTTONUP => {
                let (what, over) = me.pressed?;
                with(h, |f| f.pressed = None);
                ReleaseCapture();
                redraw(h);
                if over {
                    let command = match what {
                        HTCLOSE => SC_CLOSE,
                        HTMINBUTTON => SC_MINIMIZE,
                        _ if IsZoomed(h) != 0 => SC_RESTORE,
                        _ => SC_MAXIMIZE,
                    };
                    PostMessageW(h, WM_SYSCOMMAND, command, 0);
                }
                Some(0)
            }
            WM_CAPTURECHANGED => {
                with(h, |f| f.pressed = None)?;
                redraw(h);
                None
            }
            WM_NCACTIVATE => {
                with(h, |f| f.active = wp != 0);
                redraw(h);
                // -1: Windows need not draw its own title bar.
                Some(DefWindowProcW(h, msg, wp, -1))
            }
            WM_SETTEXT => {
                let r = windows();
                redraw(h);
                Some(r)
            }
            // Two messages Windows sends itself to draw its title bar, for example after WM_SETTEXT.
            0x00AE | 0x00AF => Some(0),
            WM_PAINT => {
                let mut ps: PAINTSTRUCT = std::mem::zeroed();
                let dc = BeginPaint(h, &mut ps);
                let mut rc = RECT::default();
                GetClientRect(h, &mut rc);
                rc.bottom = height(h);
                if ps.rcPaint.top < rc.bottom {
                    off_screen(dc, rc, |dc| draw(h, &me, dc, rc));
                }
                EndPaint(h, &ps);
                Some(0)
            }
            WM_ERASEBKGND => {
                let r = client(h);
                theme::fill(wp as HDC, 0, r.top, r.right, r.bottom, theme::palette().face);
                Some(1)
            }
            WM_SIZE => {
                redraw(h);
                None
            }
            WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX | WM_CTLCOLORBTN | WM_CTLCOLORSTATIC => theme::control_colors(msg, wp as HDC),
            WM_DRAWITEM => theme::draw_button(lp).then_some(1),
            WM_NOTIFY => {
                let hdr = &*(lp as *const NMHDR);
                (hdr.code == NM_CUSTOMDRAW && class_name(hdr.hwndFrom) == "SysListView32").then(|| theme::draw_rows(lp, |_| false))
            }
            WM_SETTINGCHANGE | WM_THEMECHANGED | WM_SYSCOLORCHANGE => {
                theme::reread();
                let now = scale_of(h);
                if with(h, |f| std::mem::replace(&mut f.scale, now)) != Some(now) {
                    // A new text size is handled like a move to a screen with another DPI.
                    let mut r = RECT::default();
                    GetWindowRect(h, &mut r);
                    let dpi = GetDpiForWindow(h) as usize;
                    SendMessageW(h, WM_DPICHANGED, dpi | dpi << 16, &r as *const _ as isize);
                }
                None
            }
            WM_DPICHANGED => {
                let new = theme::scale(wp as u32 & 0xFFFF);
                with(h, |f| f.scale = new);
                None
            }
            WM_NCDESTROY => {
                FRAMES.with(|v| v.borrow_mut().retain(|x| x.hwnd != h));
                None
            }
            _ => None,
        }
    }
}

fn draw(h: HWND, me: &Frame, dc: HDC, rc: RECT) {
    let p = theme::palette();
    let scale = scale_of(h);
    let px = |v: f64| (v * scale).round() as i32;
    let (ends, ink) = if me.active { (p.caption, p.caption_text) } else { (p.caption_off, p.caption_off_text) };
    let step = px(4.0).max(1);
    for x in (0..rc.right).step_by(step as usize) {
        fill_between(dc, x, (x + step).min(rc.right), rc.bottom, ends, x as f64 / rc.right as f64);
    }
    let list = buttons(style(h), rc.right, scale);
    let title = RECT { left: px(8.0), top: 0, right: list.last().map_or(rc.right, |b| b.1.left) - px(8.0), bottom: rc.bottom };
    let font = ui_font(11.0 * scale, 700);
    // SAFETY: the font is selected out again before it is deleted.
    unsafe {
        let old = SelectObject(dc, font);
        theme::text(dc, &window_text(h), title, ink, DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS);
        SelectObject(dc, old);
        DeleteObject(font);
    }
    // SAFETY: plain query.
    let zoomed = unsafe { IsZoomed(h) } != 0;
    for (what, r) in list {
        let down = me.pressed == Some((what, true));
        theme::fill(dc, r.left, r.top, r.right, r.bottom, p.face);
        theme::bevel(dc, r, down);
        sign(dc, what, r, zoomed, px(1.0).max(1), down as i32, p.text);
    }
}

fn fill_between(dc: HDC, left: i32, right: i32, bottom: i32, ends: [u32; 2], at: f64) {
    let part = |shift: u32| {
        let v = |c: u32| (c >> shift & 0xFF) as f64;
        ((v(ends[0]) + (v(ends[1]) - v(ends[0])) * at).round() as u32) << shift
    };
    theme::fill(dc, left, 0, right, bottom, part(0) | part(8) | part(16));
}

/// The sign on a button, drawn in a box of 10 by 9 units: a bar, a window, two windows, a cross.
fn sign(dc: HDC, what: isize, r: RECT, zoomed: bool, u: i32, moved: i32, ink: u32) {
    let (x, y) = ((r.left + r.right - 10 * u) / 2 + moved, (r.top + r.bottom - 9 * u) / 2 + moved);
    let bar = |l: i32, t: i32, w: i32, h: i32| theme::fill(dc, x + l * u, y + t * u, x + (l + w) * u, y + (t + h) * u, ink);
    let window = |l: i32, t: i32, w: i32, h: i32| {
        bar(l, t, w, 2);
        bar(l, t, 1, h);
        bar(l + w - 1, t, 1, h);
        bar(l, t + h - 1, w, 1);
    };
    match what {
        HTMINBUTTON => bar(1, 7, 7, 2),
        HTMAXBUTTON if !zoomed => window(0, 0, 10, 9),
        HTMAXBUTTON => {
            // The one behind shows only where the one in front does not cover it.
            bar(3, 0, 7, 2);
            bar(3, 0, 1, 3);
            bar(9, 0, 1, 6);
            bar(7, 5, 3, 1);
            window(0, 3, 7, 6);
        }
        _ => {
            for i in 0..8 {
                bar(i.min(7), i, 2, 1);
                bar(7 - i, i, 2, 1);
            }
        }
    }
}

/// Height of the title bar, for a box that works out its own size.
pub fn title_height(scale: f64) -> i32 {
    (HEIGHT * scale).round() as i32
}

/// Keeps a new window on its screen. With large text its usual size may not fit.
pub fn fit(h: HWND) {
    const NEAREST: u32 = 2;
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, rcMonitor: RECT::default(), rcWork: RECT::default(), dwFlags: 0 };
    let mut r = RECT::default();
    // SAFETY: live window; the struct and its size match.
    unsafe {
        if GetMonitorInfoW(MonitorFromWindow(h, NEAREST), &mut info) == 0 || GetWindowRect(h, &mut r) == 0 {
            return;
        }
        let s = info.rcWork;
        let (w, height) = ((r.right - r.left).min(s.right - s.left), (r.bottom - r.top).min(s.bottom - s.top));
        let (x, y) = (r.left.clamp(s.left, s.right - w), r.top.clamp(s.top, s.bottom - height));
        SetWindowPos(h, null_mut(), x, y, w, height, SWP_NOZORDER | SWP_NOACTIVATE);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_where() {
        let all = WS_OVERLAPPEDWINDOW;
        let list = buttons(all, 1000, 1.0);
        assert_eq!(list.iter().map(|b| b.0).collect::<Vec<_>>(), [HTCLOSE, HTMAXBUTTON, HTMINBUTTON]);
        assert!(list.windows(2).all(|w| w[1].1.right <= w[0].1.left), "they do not overlap");
        assert_eq!(buttons(WS_POPUP | WS_CAPTION | WS_SYSMENU, 400, 1.0).len(), 1, "a box only closes");
        for scale in [1.0, 1.5, 2.25] {
            let at = |x: i32, y: i32, edge| hit(x, y, 1000, all, scale, edge);
            let bar = (HEIGHT * scale) as i32;
            for (what, r) in buttons(all, 1000, scale) {
                assert!(r.top >= 2 && r.bottom <= bar - 2);
                assert_eq!(at((r.left + r.right) / 2, (r.top + r.bottom) / 2, 4), what);
            }
            assert_eq!(at(300, bar - 1, 4), HTCAPTION);
            assert_eq!(at(300, bar, 4), HTCLIENT);
            assert_eq!([at(0, 0, 4), at(300, 0, 4), at(999, 0, 4)], [HTTOPLEFT, HTTOP, HTTOPRIGHT]);
            assert_eq!(at(999, 0, 0), HTCLOSE, "the corner of a maximized window");
        }
    }
}
