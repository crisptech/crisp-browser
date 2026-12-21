//! Colours of Crisp's own windows: light (Windows' own colours), dark, or whichever of the two
//! Windows uses for apps. Also the size of their text, which follows "Make text bigger" in Windows.
//!
//! In light, Windows' classic controls draw themselves. They have no dark colours, so in dark
//! Crisp draws them here, with the same bevels. Push buttons are always drawn here.

use crate::win32::*;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ffi::c_void;
use std::ptr::{null, null_mut};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Choice {
    /// Whatever Windows uses for apps.
    #[default]
    System,
    Light,
    Dark,
}

impl Choice {
    pub fn key(self) -> &'static str {
        match self {
            Choice::System => "windows",
            Choice::Light => "light",
            Choice::Dark => "dark",
        }
    }

    pub fn parse(s: &str) -> Choice {
        [Choice::Light, Choice::Dark].into_iter().find(|c| c.key() == s).unwrap_or_default()
    }
}

const fn rgb(r: u8, g: u8, b: u8) -> u32 {
    r as u32 | (g as u32) << 8 | (b as u32) << 16
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    pub dark: bool,
    pub face: u32,
    pub text: u32,
    pub gray: u32,
    /// Bevels, from the brightest edge to the darkest.
    pub hilight: u32,
    pub light: u32,
    pub shadow: u32,
    pub edge: u32,
    /// Lists and text boxes.
    pub field: u32,
    pub field_text: u32,
    pub select: u32,
    pub select_text: u32,
    /// Around the button that Enter presses.
    pub default_frame: u32,
    /// Title bar, left and right end.
    pub caption: [u32; 2],
    pub caption_text: u32,
    pub caption_off: [u32; 2],
    pub caption_off_text: u32,
    /// Gaps in the privacy dashboard.
    pub red: u32,
}

const DARK: Palette = Palette {
    dark: true,
    face: rgb(43, 43, 43),
    text: rgb(230, 230, 230),
    gray: rgb(140, 140, 140),
    hilight: rgb(96, 96, 96),
    light: rgb(62, 62, 62),
    shadow: rgb(26, 26, 26),
    edge: rgb(8, 8, 8),
    field: rgb(28, 28, 28),
    field_text: rgb(230, 230, 230),
    select: rgb(38, 79, 120),
    select_text: rgb(255, 255, 255),
    default_frame: rgb(170, 170, 170),
    caption: [rgb(18, 32, 66), rgb(38, 76, 130)],
    caption_text: rgb(240, 240, 240),
    caption_off: [rgb(52, 52, 52), rgb(66, 66, 66)],
    caption_off_text: rgb(176, 176, 176),
    red: rgb(255, 120, 120),
};

/// Windows' own colours. With High Contrast on, those are the user's and the title bar uses them
/// too; otherwise it has the classic blue.
fn light(high_contrast: bool) -> Palette {
    // SAFETY: plain queries.
    let c = |i: i32| unsafe { GetSysColor(i) };
    Palette {
        dark: false,
        face: c(15),
        text: c(18),
        gray: c(17),
        hilight: c(20),
        light: c(22),
        shadow: c(16),
        edge: c(21),
        field: c(5),
        field_text: c(8),
        select: c(13),
        select_text: c(14),
        default_frame: c(6),
        caption: if high_contrast { [c(2); 2] } else { [rgb(0, 0, 128), rgb(16, 104, 184)] },
        caption_text: if high_contrast { c(9) } else { rgb(255, 255, 255) },
        caption_off: if high_contrast { [c(3); 2] } else { [rgb(106, 106, 106), rgb(98, 98, 98)] },
        caption_off_text: if high_contrast { c(19) } else { rgb(240, 240, 240) },
        red: if high_contrast { c(8) } else { rgb(176, 0, 0) },
    }
}

struct Brushes {
    face: HBRUSH,
    field: HBRUSH,
}

thread_local! {
    static CHOICE: Cell<Choice> = const { Cell::new(Choice::System) };
    static NOW: Cell<Option<Palette>> = const { Cell::new(None) };
    static TEXT: Cell<f64> = const { Cell::new(0.0) };
    static BRUSHES: RefCell<Option<Brushes>> = const { RefCell::new(None) };
    /// Told after the colours changed, for what is not one of Crisp's controls (the pages).
    static CHANGED: Cell<Option<fn()>> = const { Cell::new(None) };
    /// Controls drawn here: what Windows would do, and what they are.
    static DRAWN: RefCell<HashMap<usize, (WNDPROC, Kind)>> = RefCell::new(HashMap::new());
    static EMPTY: RefCell<HashMap<usize, String>> = RefCell::new(HashMap::new());
}

pub fn palette() -> Palette {
    NOW.get().unwrap_or_else(|| {
        let p = work_out();
        NOW.set(Some(p));
        p
    })
}

fn work_out() -> Palette {
    if high_contrast() {
        return light(true);
    }
    let dark = match CHOICE.get() {
        Choice::Dark => true,
        Choice::Light => false,
        Choice::System => user_number(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize", "AppsUseLightTheme") == Some(0),
    };
    if dark { DARK } else { light(false) }
}

fn high_contrast() -> bool {
    const SPI_GETHIGHCONTRAST: u32 = 0x42;
    let mut h = HIGHCONTRASTW { cbSize: size_of::<HIGHCONTRASTW>() as u32, dwFlags: 0, lpszDefaultScheme: null_mut() };
    // SAFETY: the struct and its size match.
    unsafe { SystemParametersInfoW(SPI_GETHIGHCONTRAST, h.cbSize, &mut h as *mut _ as *mut c_void, 0) != 0 && h.dwFlags & 1 != 0 }
}

/// Reads a number from the user's part of the registry.
fn user_number(key: &str, name: &str) -> Option<u32> {
    const HKEY_CURRENT_USER: isize = 0x8000_0001_u32 as i32 as isize;
    const RRF_RT_REG_DWORD: u32 = 0x10;
    type Get = unsafe extern "system" fn(isize, *const u16, *const u16, u32, *mut u32, *mut c_void, *mut u32) -> i32;
    let get = system_function("advapi32.dll", "RegGetValueW\0")?;
    let (k, n, mut v, mut size) = (wide(key), wide(name), 0u32, 4u32);
    // SAFETY: documented signature, NUL-terminated names, a buffer of the size given.
    let r = unsafe { std::mem::transmute::<*const c_void, Get>(get)(HKEY_CURRENT_USER, k.as_ptr(), n.as_ptr(), RRF_RT_REG_DWORD, null_mut(), &mut v as *mut u32 as *mut c_void, &mut size) };
    (r == 0).then_some(v)
}

/// "Make text bigger" in Windows' settings, as a factor. The test scripts set their own.
fn read_text_scale() -> f64 {
    let test = std::env::var("CRISP_TEST_TEXT_SCALE").ok().and_then(|v| v.parse().ok());
    let percent = test.or_else(|| user_number(r"Software\Microsoft\Accessibility", "TextScaleFactor")).unwrap_or(100);
    percent.clamp(100, 225) as f64 / 100.0
}

/// How large to draw Crisp's own controls and text on a screen with this DPI.
pub fn scale(dpi: u32) -> f64 {
    if TEXT.get() == 0.0 {
        TEXT.set(read_text_scale());
    }
    dpi.max(96) as f64 / 96.0 * TEXT.get()
}

pub fn choice() -> Choice {
    CHOICE.get()
}

/// Sets the colours before the first window opens. `changed` is called whenever they change later.
pub fn start(choice: Choice, changed: fn()) {
    CHOICE.set(choice);
    CHANGED.set(Some(changed));
    NOW.set(Some(work_out()));
    menus();
}

pub fn choose(choice: Choice) {
    CHOICE.set(choice);
    reread();
}

/// Windows' settings may have changed: takes over new colours and a new text size.
pub fn reread() {
    TEXT.set(read_text_scale());
    let new = work_out();
    if NOW.replace(Some(new)) == Some(new) {
        return;
    }
    if let Some(b) = BRUSHES.take() {
        // SAFETY: nothing keeps these between two paints.
        unsafe {
            DeleteObject(b.face);
            DeleteObject(b.field);
        }
    }
    menus();
    unsafe extern "system" fn each(h: HWND, _: LPARAM) -> i32 {
        if class_name(h).starts_with("Crisp") {
            window(h);
            // SAFETY: live window; the callback only looks at each child.
            unsafe {
                EnumChildWindows(h, each_child, 0);
                RedrawWindow(h, null(), null_mut(), RDW_INVALIDATE | RDW_ERASE | RDW_FRAME | RDW_ALLCHILDREN);
            }
        }
        1
    }
    unsafe extern "system" fn each_child(h: HWND, _: LPARAM) -> i32 {
        colour(h);
        1
    }
    // SAFETY: the windows of this thread, which are Crisp's.
    unsafe { EnumThreadWindows(GetCurrentThreadId(), each, 0) };
    if let Some(f) = CHANGED.get() {
        f();
    }
}

/// Windows draws dark menus for programs that ask for them, with two functions it exports only by
/// number (File Explorer uses them). Without them menus stay light.
fn menus() {
    const FORCE_DARK: i32 = 2;
    const FORCE_LIGHT: i32 = 3;
    if let (Some(mode), Some(flush)) = (system_ordinal("uxtheme.dll", 135), system_ordinal("uxtheme.dll", 136)) {
        // SAFETY: the signatures these have had since Windows 10 version 1903.
        unsafe {
            let mode: unsafe extern "system" fn(i32) -> i32 = std::mem::transmute(mode);
            let flush: unsafe extern "system" fn() = std::mem::transmute(flush);
            mode(if palette().dark { FORCE_DARK } else { FORCE_LIGHT });
            flush();
        }
    }
}

/// The thin border that Windows draws around a window, and square corners.
pub fn window(h: HWND) {
    const IMMERSIVE_DARK_MODE: u32 = 20;
    const CORNER_PREFERENCE: u32 = 33;
    const BORDER_COLOR: u32 = 34;
    const DO_NOT_ROUND: u32 = 1;
    const DEFAULT_COLOR: u32 = 0xFFFF_FFFF;
    let Some(set) = system_function("dwmapi.dll", "DwmSetWindowAttribute\0") else { return };
    let dark = palette().dark;
    for (what, value) in [(IMMERSIVE_DARK_MODE, dark as u32), (CORNER_PREFERENCE, DO_NOT_ROUND), (BORDER_COLOR, if dark { rgb(80, 80, 80) } else { DEFAULT_COLOR })] {
        // SAFETY: documented signature; each value is 4 bytes. An older Windows refuses the ones
        // it does not know.
        unsafe {
            let set: unsafe extern "system" fn(HWND, u32, *const c_void, u32) -> i32 = std::mem::transmute(set);
            set(h, what, &value as *const u32 as *const c_void, 4);
        }
    }
}

// The controls.

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Edit,
    List,
    Header,
    Check,
    Tabs,
    Arrows,
    Status,
    Combo,
}

/// Takes over the drawing of a window's controls. Called once, after they were made.
pub fn controls(h: HWND) {
    unsafe extern "system" fn each(h: HWND, _: LPARAM) -> i32 {
        // SAFETY: live control.
        let (style, parent) = unsafe { (GetWindowLongPtrW(h, GWL_STYLE) as u32, class_name(GetParent(h))) };
        let kind = match class_name(h).as_str() {
            "Button" => match style & BS_TYPEMASK {
                BS_PUSHBUTTON | BS_DEFPUSHBUTTON => {
                    // SAFETY: as above.
                    unsafe { SendMessageW(h, BM_SETSTYLE, BS_OWNERDRAW as usize, 1) };
                    None
                }
                BS_AUTOCHECKBOX => Some(Kind::Check),
                _ => None,
            },
            // A combo box draws the edge around its own text box.
            "Edit" if parent != "ComboBox" => Some(Kind::Edit),
            "ComboBox" => Some(Kind::Combo),
            "SysListView32" => Some(Kind::List),
            "SysHeader32" => Some(Kind::Header),
            "SysTabControl32" => Some(Kind::Tabs),
            "msctls_statusbar32" => Some(Kind::Status),
            _ => None,
        };
        if let Some(k) = kind {
            take_over(h, k);
        }
        colour(h);
        1
    }
    // SAFETY: live window; the callback only touches its children.
    unsafe { EnumChildWindows(h, each, 0) };
}

fn take_over(h: HWND, kind: Kind) {
    if DRAWN.with(|d| d.borrow().contains_key(&(h as usize))) {
        return;
    }
    // SAFETY: live control of this thread; its own procedure is kept and called for the rest.
    unsafe {
        let old = SetWindowLongPtrW(h, GWLP_WNDPROC, drawn as *const () as isize);
        if old != 0 {
            DRAWN.with(|d| d.borrow_mut().insert(h as usize, (std::mem::transmute::<isize, WNDPROC>(old), kind)));
        }
    }
}

/// Colours a control keeps itself, and its scroll bars.
fn colour(h: HWND) {
    let p = palette();
    let class = class_name(h);
    if class == "SysListView32" {
        // SAFETY: live list view.
        unsafe {
            SendMessageW(h, LVM_SETBKCOLOR, 0, p.field as isize);
            SendMessageW(h, LVM_SETTEXTBKCOLOR, 0, p.field as isize);
            SendMessageW(h, LVM_SETTEXTCOLOR, 0, p.field_text as isize);
        }
        scroll_bars(h);
    } else if class == "ComboBox" {
        let mut info = COMBOBOXINFO { cbSize: size_of::<COMBOBOXINFO>() as u32, rcItem: RECT::default(), rcButton: RECT::default(), stateButton: 0, hwndCombo: null_mut(), hwndItem: null_mut(), hwndList: null_mut() };
        // SAFETY: the struct outlives the synchronous message.
        if unsafe { SendMessageW(h, CB_GETCOMBOBOXINFO, 0, &mut info as *mut _ as isize) } != 0 {
            scroll_bars(info.hwndList);
        }
    }
}

fn scroll_bars(h: HWND) {
    let Some(set) = system_function("uxtheme.dll", "SetWindowTheme\0") else { return };
    let name = wide("DarkMode_Explorer");
    // SAFETY: documented signature; a null name goes back to the normal look.
    unsafe {
        let set: unsafe extern "system" fn(HWND, *const u16, *const u16) -> i32 = std::mem::transmute(set);
        set(h, if palette().dark { name.as_ptr() } else { null() }, null());
    }
}

/// Text shown in a list while it has no rows.
pub fn empty_text(list: HWND, text: &str) {
    let old = EMPTY.with(|e| e.borrow_mut().insert(list as usize, text.to_string()));
    if old.as_deref() != Some(text) {
        // SAFETY: live list.
        unsafe { InvalidateRect(list, null(), 1) };
    }
}

unsafe extern "system" fn drawn(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let Some((old, kind)) = DRAWN.with(|d| d.borrow().get(&(h as usize)).copied()) else {
        // SAFETY: the control is going away.
        return unsafe { DefWindowProcW(h, msg, wp, lp) };
    };
    // SAFETY: the control's own procedure, for the control it came from.
    let windows = || unsafe { CallWindowProcW(old, h, msg, wp, lp) };
    if msg == WM_NCDESTROY {
        DRAWN.with(|d| d.borrow_mut().remove(&(h as usize)));
        EMPTY.with(|e| e.borrow_mut().remove(&(h as usize)));
        // SAFETY: puts back what was there.
        unsafe { SetWindowLongPtrW(h, GWLP_WNDPROC, old as *const () as isize) };
        return windows();
    }
    let dark = palette().dark;
    if kind == Kind::List && msg == WM_PAINT {
        let r = windows();
        paint_empty(h);
        return r;
    }
    if kind == Kind::Edit && matches!(msg, WM_NCCALCSIZE | WM_NCPAINT | WM_NCHITTEST) {
        return edit_frame(h, msg, lp, windows());
    }
    if !dark {
        return windows();
    }
    match (kind, msg) {
        (Kind::List, WM_NCPAINT) => {
            let r = windows();
            paint_edge(h);
            r
        }
        (Kind::Header | Kind::Check | Kind::Tabs | Kind::Status | Kind::Arrows, WM_ERASEBKGND) => 1,
        (Kind::Header, WM_PAINT) => buffered(h, paint_header),
        (Kind::Check, WM_PAINT) => buffered(h, paint_check),
        (Kind::Tabs, WM_PAINT) => buffered(h, paint_tabs),
        (Kind::Arrows, WM_PAINT) => buffered(h, paint_arrows),
        (Kind::Status, WM_PAINT) => buffered(h, paint_status),
        (Kind::Combo, WM_PAINT) => {
            let r = windows();
            paint_combo(h);
            r
        }
        // Windows draws these at once, not in WM_PAINT.
        (Kind::Check | Kind::Combo, BM_SETCHECK | BM_SETSTATE | WM_SETFOCUS | WM_KILLFOCUS | WM_ENABLE | WM_SETTEXT | WM_UPDATEUISTATE | WM_LBUTTONDOWN | WM_LBUTTONUP | WM_CAPTURECHANGED) => {
            let r = windows();
            // SAFETY: live control.
            unsafe { InvalidateRect(h, null(), 0) };
            r
        }
        _ => windows(),
    }
}

/// Windows puts the text of a text box at its top. The space left over is shared between top and
/// bottom by making it part of the edge. `r` is what Windows answered.
fn edit_frame(h: HWND, msg: u32, lp: LPARAM, r: LRESULT) -> LRESULT {
    // SAFETY: live text box; lParam of WM_NCCALCSIZE starts with the rectangle to change.
    unsafe {
        match msg {
            WM_NCCALCSIZE => {
                let inner = &mut *(lp as *mut RECT);
                let mut line = RECT::default();
                let dc = GetDC(h);
                let sample = wide("Ag");
                with_font(h, dc, || {
                    DrawTextW(dc, sample.as_ptr(), -1, &mut line, DT_SINGLELINE | DT_CALCRECT);
                });
                ReleaseDC(h, dc);
                let spare = (inner.bottom - inner.top - line.bottom).max(0);
                inner.top += spare / 2;
                inner.bottom -= spare - spare / 2;
            }
            WM_NCHITTEST if r != HTCLIENT => return HTCLIENT,
            WM_NCPAINT => {
                let (mut outer, mut inner, mut at) = (RECT::default(), RECT::default(), POINT { x: 0, y: 0 });
                GetWindowRect(h, &mut outer);
                GetClientRect(h, &mut inner);
                ClientToScreen(h, &mut at);
                let (w, height, top) = (outer.right - outer.left, outer.bottom - outer.top, at.y - outer.top);
                let dc = GetWindowDC(h);
                let p = palette();
                fill(dc, 2, 2, w - 2, top, p.field);
                fill(dc, 2, top + inner.bottom, w - 2, height - 2, p.field);
                ReleaseDC(h, dc);
                if p.dark {
                    paint_edge(h);
                }
            }
            _ => {}
        }
    }
    r
}

/// Draws a control off the screen first, so it does not flicker.
fn buffered(h: HWND, draw: fn(HWND, HDC, RECT)) -> LRESULT {
    // SAFETY: a zeroed PAINTSTRUCT is what BeginPaint takes.
    unsafe {
        let mut ps: PAINTSTRUCT = std::mem::zeroed();
        let dc = BeginPaint(h, &mut ps);
        let mut rc = RECT::default();
        GetClientRect(h, &mut rc);
        off_screen(dc, rc, |dc| draw(h, dc, rc));
        EndPaint(h, &ps);
    }
    0
}

/// Runs `draw` on a bitmap and copies the result to `rc` of `dc`, whose top left is 0, 0.
pub fn off_screen(dc: HDC, rc: RECT, draw: impl FnOnce(HDC)) {
    const SRCCOPY: u32 = 0x00CC_0020;
    // SAFETY: everything made here is put back and deleted here.
    unsafe {
        let mem = CreateCompatibleDC(dc);
        let bitmap = CreateCompatibleBitmap(dc, rc.right.max(1), rc.bottom.max(1));
        let before = SelectObject(mem, bitmap);
        SetBkMode(mem, TRANSPARENT);
        draw(mem);
        BitBlt(dc, 0, 0, rc.right, rc.bottom, mem, 0, 0, SRCCOPY);
        SelectObject(mem, before);
        DeleteObject(bitmap);
        DeleteDC(mem);
    }
}

pub fn fill(dc: HDC, left: i32, top: i32, right: i32, bottom: i32, color: u32) {
    let r = RECT { left, top, right, bottom };
    // SAFETY: a live device context; the stock brush takes the colour set in it.
    unsafe {
        SetDCBrushColor(dc, color);
        FillRect(dc, &r, GetStockObject(DC_BRUSH));
    }
}

fn frame(dc: HDC, r: RECT, top_left: u32, bottom_right: u32) {
    fill(dc, r.left, r.top, r.right - 1, r.top + 1, top_left);
    fill(dc, r.left, r.top, r.left + 1, r.bottom - 1, top_left);
    fill(dc, r.left, r.bottom - 1, r.right, r.bottom, bottom_right);
    fill(dc, r.right - 1, r.top, r.right, r.bottom, bottom_right);
}

fn inset(r: RECT, by: i32) -> RECT {
    RECT { left: r.left + by, top: r.top + by, right: r.right - by, bottom: r.bottom - by }
}

/// The classic button edge, two pixels wide, standing out or pressed in.
pub fn bevel(dc: HDC, r: RECT, pressed: bool) {
    let p = palette();
    if pressed {
        frame(dc, r, p.edge, p.hilight);
        frame(dc, inset(r, 1), p.shadow, p.light);
    } else {
        frame(dc, r, p.hilight, p.edge);
        frame(dc, inset(r, 1), p.light, p.shadow);
    }
}

fn sunken(dc: HDC, r: RECT) {
    let p = palette();
    frame(dc, r, p.shadow, p.hilight);
    frame(dc, inset(r, 1), p.edge, p.light);
}

pub fn text(dc: HDC, s: &str, mut r: RECT, color: u32, format: u32) {
    let w = wide(s);
    // SAFETY: live device context, NUL-terminated text.
    unsafe {
        SetTextColor(dc, color);
        DrawTextW(dc, w.as_ptr(), -1, &mut r, format);
    }
}

/// Runs `f` with the control's own font.
fn with_font(h: HWND, dc: HDC, f: impl FnOnce()) {
    // SAFETY: the font belongs to the control and stays alive; the old one is put back.
    unsafe {
        let font = SendMessageW(h, WM_GETFONT, 0, 0) as HFONT;
        let old = if font.is_null() { null_mut() } else { SelectObject(dc, font) };
        f();
        if !old.is_null() {
            SelectObject(dc, old);
        }
    }
}

fn dpi_px(h: HWND, v: f64) -> i32 {
    // SAFETY: plain query.
    (v * scale(unsafe { GetDpiForWindow(h) })).round() as i32
}

/// Draws a push button (WM_DRAWITEM). False when it is something else.
pub fn draw_button(lp: LPARAM) -> bool {
    // SAFETY: WM_DRAWITEM's lParam points at a DRAWITEMSTRUCT.
    let d = unsafe { &*(lp as *const DRAWITEMSTRUCT) };
    if d.CtlType != ODT_BUTTON {
        return false;
    }
    let p = palette();
    let (dc, mut r) = (d.hDC, d.rcItem);
    let on = |state: u32| d.itemState & state != 0;
    fill(dc, r.left, r.top, r.right, r.bottom, p.face);
    // Around the button that Enter would press.
    // SAFETY: plain query.
    if on(ODS_FOCUS) || d.CtlID == IDOK as u32 && !is_push_button(unsafe { GetFocus() }) {
        frame(dc, r, p.default_frame, p.default_frame);
        r = inset(r, 1);
    }
    bevel(dc, r, on(ODS_SELECTED));
    // SAFETY: live device context.
    unsafe { SetBkMode(dc, TRANSPARENT) };
    let label = window_text(d.hwndItem);
    let format = DT_CENTER | DT_VCENTER | DT_SINGLELINE;
    let moved = |by: i32| RECT { left: r.left + by, top: r.top + by, right: r.right + by, bottom: r.bottom + by };
    with_font(d.hwndItem, dc, || {
        if on(ODS_DISABLED) {
            if !p.dark {
                text(dc, &label, moved(1), p.hilight, format);
            }
            text(dc, &label, r, if p.dark { p.gray } else { p.shadow }, format);
        } else {
            text(dc, &label, moved(on(ODS_SELECTED) as i32), p.text, format);
        }
    });
    if on(ODS_FOCUS) {
        focus_mark(dc, inset(r, 3));
    }
    true
}

fn focus_mark(dc: HDC, r: RECT) {
    // SAFETY: live device context. The dots are drawn in its text and background colours.
    unsafe {
        SetTextColor(dc, 0);
        SetBkColor(dc, 0x00FF_FFFF);
        DrawFocusRect(dc, &r);
    }
}

/// Colours for text boxes and labels (WM_CTLCOLOR...). None leaves them to Windows.
pub fn control_colors(msg: u32, dc: HDC) -> Option<LRESULT> {
    let p = palette();
    if !p.dark {
        return None;
    }
    let field = match msg {
        WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX => true,
        WM_CTLCOLORSTATIC | WM_CTLCOLORBTN => false,
        _ => return None,
    };
    // SAFETY: the device context comes with the message; the brushes live until the colours change.
    unsafe {
        SetTextColor(dc, if field { p.field_text } else { p.text });
        SetBkColor(dc, if field { p.field } else { p.face });
    }
    BRUSHES.with(|b| {
        let mut b = b.borrow_mut();
        // SAFETY: plain GDI objects, deleted in reread.
        let b = b.get_or_insert_with(|| unsafe { Brushes { face: CreateSolidBrush(p.face), field: CreateSolidBrush(p.field) } });
        Some(if field { b.field } else { b.face } as LRESULT)
    })
}

/// Colours for the rows of a list view (NM_CUSTOMDRAW). `red` says which rows are drawn in red.
pub fn draw_rows(lp: LPARAM, red: impl FnOnce(usize) -> bool) -> LRESULT {
    // SAFETY: NM_CUSTOMDRAW from a list view points at an NMLVCUSTOMDRAW.
    let cd = unsafe { &mut *(lp as *mut NMLVCUSTOMDRAW) };
    match cd.nmcd.dwDrawStage {
        CDDS_PREPAINT => CDRF_NOTIFYITEMDRAW,
        CDDS_ITEMPREPAINT => {
            let p = palette();
            // SAFETY: live list view.
            let selected = unsafe { SendMessageW(cd.nmcd.hdr.hwndFrom, LVM_GETITEMSTATE, cd.nmcd.dwItemSpec, LVIS_SELECTED as isize) } != 0;
            if p.dark && selected {
                // Windows would use its own light gray in a window that is not the active one.
                cd.nmcd.uItemState &= !CDIS_SELECTED;
                (cd.clrText, cd.clrTextBk) = (p.select_text, p.select);
            } else if red(cd.nmcd.dwItemSpec) {
                cd.clrText = p.red;
            }
            CDRF_NEWFONT
        }
        _ => CDRF_DODEFAULT,
    }
}

/// The two pixels around a text box or list, which Windows draws light.
fn paint_edge(h: HWND) {
    // SAFETY: the device context of the whole window, released here.
    unsafe {
        let mut r = RECT::default();
        GetWindowRect(h, &mut r);
        let dc = GetWindowDC(h);
        sunken(dc, RECT { left: 0, top: 0, right: r.right - r.left, bottom: r.bottom - r.top });
        ReleaseDC(h, dc);
    }
}

fn paint_empty(h: HWND) {
    // SAFETY: live list; the device context is released here.
    unsafe {
        if SendMessageW(h, LVM_GETITEMCOUNT, 0, 0) != 0 {
            return;
        }
        let Some(s) = EMPTY.with(|e| e.borrow().get(&(h as usize)).cloned()) else { return };
        let (mut r, mut head) = (RECT::default(), RECT::default());
        GetClientRect(h, &mut r);
        GetClientRect(SendMessageW(h, LVM_GETHEADER, 0, 0) as HWND, &mut head);
        r = RECT { left: r.left + dpi_px(h, 12.0), top: head.bottom + dpi_px(h, 12.0), right: r.right - dpi_px(h, 12.0), bottom: r.bottom };
        let dc = GetDC(h);
        SetBkMode(dc, TRANSPARENT);
        with_font(h, dc, || text(dc, &s, r, palette().field_text, DT_WORDBREAK | DT_NOPREFIX));
        ReleaseDC(h, dc);
    }
}

fn paint_header(h: HWND, dc: HDC, rc: RECT) {
    let p = palette();
    fill(dc, 0, 0, rc.right, rc.bottom, p.face);
    // SAFETY: live header; each struct and buffer outlives its synchronous message.
    unsafe {
        let n = SendMessageW(h, HDM_GETITEMCOUNT, 0, 0).max(0) as usize;
        let mut end = 0;
        for i in 0..n {
            let mut r = RECT::default();
            SendMessageW(h, HDM_GETITEMRECT, i, &mut r as *mut _ as isize);
            let mut buf = [0u16; 128];
            let mut item: HDITEMW = std::mem::zeroed();
            (item.mask, item.pszText, item.cchTextMax) = (HDI_TEXT | HDI_FORMAT, buf.as_mut_ptr(), buf.len() as i32);
            SendMessageW(h, HDM_GETITEMW, i, &mut item as *mut _ as isize);
            bevel(dc, r, false);
            let label = from_buffer(&buf);
            let inside = RECT { left: r.left + dpi_px(h, 6.0), right: r.right - dpi_px(h, 6.0), ..r };
            let side = if item.fmt & 3 == LVCFMT_RIGHT { DT_RIGHT } else { 0 };
            with_font(h, dc, || text(dc, &label, inside, p.text, side | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS));
            end = end.max(r.right);
        }
        bevel(dc, RECT { left: end, right: rc.right + 2, ..rc }, false);
    }
}

fn from_buffer(buf: &[u16]) -> String {
    String::from_utf16_lossy(&buf[..buf.iter().position(|&c| c == 0).unwrap_or(buf.len())])
}

fn paint_check(h: HWND, dc: HDC, rc: RECT) {
    let p = palette();
    fill(dc, 0, 0, rc.right, rc.bottom, p.face);
    let side = dpi_px(h, 13.0);
    let y = (rc.bottom - side) / 2;
    let square = RECT { left: 0, top: y, right: side, bottom: y + side };
    // SAFETY: live checkbox.
    let (checked, pressed, focus, enabled) = unsafe { (SendMessageW(h, BM_GETCHECK, 0, 0) == 1, SendMessageW(h, BM_GETSTATE, 0, 0) & BST_PUSHED != 0, GetFocus() == h, IsWindowEnabled(h) != 0) };
    fill(dc, 0, y, side, y + side, if pressed { p.face } else { p.field });
    sunken(dc, square);
    let ink = if enabled { p.text } else { p.gray };
    if checked {
        // The classic mark: seven columns, each three tall, down two and up five.
        let u = (side / 13).max(1);
        for (i, down) in [2, 3, 4, 3, 2, 1, 0].into_iter().enumerate() {
            let (x, t) = ((3 + i as i32) * u, y + (3 + down) * u);
            fill(dc, x, t, x + u, t + 3 * u, ink);
        }
    }
    let label = window_text(h);
    let mut r = RECT { left: side + dpi_px(h, 5.0), ..rc };
    with_font(h, dc, || {
        text(dc, &label, r, ink, DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
        if focus {
            let (w, full) = (wide(&label), r.right);
            // SAFETY: only measures.
            unsafe { DrawTextW(dc, w.as_ptr(), -1, &mut r, DT_SINGLELINE | DT_CALCRECT) };
            focus_mark(dc, RECT { left: r.left - 2, top: 0, right: (r.right + 2).min(full), bottom: rc.bottom });
        }
    });
}

fn paint_tabs(h: HWND, dc: HDC, rc: RECT) {
    let p = palette();
    fill(dc, 0, 0, rc.right, rc.bottom, p.face);
    // SAFETY: live tab control; each struct and buffer outlives its synchronous message.
    let (n, chosen) = unsafe { (SendMessageW(h, TCM_GETITEMCOUNT, 0, 0).max(0), SendMessageW(h, TCM_GETCURSEL, 0, 0)) };
    let tab = |i: isize| unsafe {
        let mut r = RECT::default();
        SendMessageW(h, TCM_GETITEMRECT, i as usize, &mut r as *mut _ as isize);
        let mut buf = [0u16; 128];
        let mut item: TCITEMW = std::mem::zeroed();
        (item.mask, item.pszText, item.cchTextMax) = (TCIF_TEXT, buf.as_mut_ptr(), buf.len() as i32);
        SendMessageW(h, TCM_GETITEMW, i as usize, &mut item as *mut _ as isize);
        (r, from_buffer(&buf))
    };
    let draw = |r: RECT, label: &str, ink: u32| {
        fill(dc, r.left, r.top, r.right, r.bottom, p.face);
        fill(dc, r.left + 2, r.top, r.right - 2, r.top + 1, p.hilight);
        fill(dc, r.left + 1, r.top + 1, r.left + 2, r.top + 2, p.hilight);
        fill(dc, r.left, r.top + 2, r.left + 1, r.bottom, p.hilight);
        fill(dc, r.right - 2, r.top + 1, r.right - 1, r.bottom, p.shadow);
        fill(dc, r.right - 1, r.top + 2, r.right, r.bottom, p.edge);
        with_font(h, dc, || text(dc, label, r, ink, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX));
    };
    let mut line = rc.bottom - 1;
    for i in (0..n).filter(|&i| i != chosen) {
        let (r, label) = tab(i);
        line = r.bottom;
        draw(r, &label, p.gray_on_face());
    }
    let front = (0..n).contains(&chosen).then(|| tab(chosen));
    if let Some((r, _)) = &front {
        line = r.bottom;
    }
    fill(dc, 0, line, rc.right, line + 1, p.hilight);
    if let Some((r, label)) = front {
        draw(RECT { left: r.left - 2, top: r.top - 2, right: r.right + 2, bottom: r.bottom + 1 }, &label, p.text);
    }
    // Arrows that Windows adds when the tabs do not fit.
    let class = wide("msctls_updown32");
    // SAFETY: plain query for a child of a live control.
    let arrows = unsafe { FindWindowExW(h, null_mut(), class.as_ptr(), null()) };
    if !arrows.is_null() {
        take_over(arrows, Kind::Arrows);
    }
}

impl Palette {
    /// Text of the tabs behind, quieter than the one in front but still easy to read.
    fn gray_on_face(&self) -> u32 {
        if self.dark { rgb(176, 176, 176) } else { self.text }
    }
}

fn paint_arrows(h: HWND, dc: HDC, rc: RECT) {
    let p = palette();
    let middle = rc.right / 2;
    let u = dpi_px(h, 1.0).max(1);
    for (left, right, to_left) in [(0, middle, true), (middle, rc.right, false)] {
        let r = RECT { left, top: 0, right, bottom: rc.bottom };
        fill(dc, left, 0, right, rc.bottom, p.face);
        bevel(dc, r, false);
        let (cx, cy) = ((left + right) / 2, rc.bottom / 2);
        for i in 0..4 {
            let x = if to_left { cx - 2 * u + i * u } else { cx + u - i * u };
            fill(dc, x, cy - i * u, x + u, cy + (i + 1) * u, p.text);
        }
    }
}

fn paint_status(h: HWND, dc: HDC, rc: RECT) {
    let p = palette();
    fill(dc, 0, 0, rc.right, rc.bottom, p.face);
    // SAFETY: live status bar; buffers outlive the synchronous messages and are sized from it.
    unsafe {
        let n = SendMessageW(h, SB_GETPARTS, 0, 0).max(0) as usize;
        for i in 0..n {
            let mut r = RECT::default();
            SendMessageW(h, SB_GETRECT, i, &mut r as *mut _ as isize);
            frame(dc, r, p.shadow, p.hilight);
            let len = SendMessageW(h, SB_GETTEXTLENGTHW, i, 0) as usize & 0xFFFF;
            let mut buf = vec![0u16; len + 1];
            SendMessageW(h, SB_GETTEXTW, i, buf.as_mut_ptr() as isize);
            let inside = RECT { left: r.left + dpi_px(h, 4.0), right: r.right - dpi_px(h, 4.0), ..r };
            with_font(h, dc, || text(dc, &from_buffer(&buf), inside, p.text, DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS));
        }
    }
    let u = dpi_px(h, 1.0).max(1);
    for ring in 1..4 {
        for dot in 0..ring {
            let (x, y) = (rc.right - (3 + 4 * dot) * u, rc.bottom - (3 + 4 * (ring - 1 - dot)) * u);
            fill(dc, x, y, x + 2 * u, y + 2 * u, p.hilight);
        }
    }
}

/// The edge and the arrow of a combo box. Its text box and list get their colours by message.
fn paint_combo(h: HWND) {
    let p = palette();
    // SAFETY: live combo box; the struct outlives the message and the device context is released.
    unsafe {
        let mut info: COMBOBOXINFO = std::mem::zeroed();
        info.cbSize = size_of::<COMBOBOXINFO>() as u32;
        SendMessageW(h, CB_GETCOMBOBOXINFO, 0, &mut info as *mut _ as isize);
        let mut rc = RECT::default();
        GetClientRect(h, &mut rc);
        let dc = GetDC(h);
        let b = info.rcButton;
        // Between the edge and the text box Windows leaves a light gap.
        fill(dc, 2, 2, rc.right - 2, info.rcItem.top, p.field);
        fill(dc, 2, info.rcItem.bottom, rc.right - 2, rc.bottom - 2, p.field);
        fill(dc, 2, 2, info.rcItem.left, rc.bottom - 2, p.field);
        fill(dc, info.rcItem.right, 2, b.left, rc.bottom - 2, p.field);
        fill(dc, b.left, b.top, b.right, b.bottom, p.face);
        bevel(dc, b, info.stateButton & 8 != 0);
        let u = dpi_px(h, 1.0).max(1);
        let (cx, cy) = ((b.left + b.right) / 2, (b.top + b.bottom) / 2);
        for i in 0..4 {
            fill(dc, cx - (3 - i) * u, cy + (i - 1) * u, cx + (4 - i) * u, cy + i * u, p.text);
        }
        sunken(dc, rc);
        ReleaseDC(h, dc);
    }
}

/// Keys for a window with buttons and fields. Enter on a button presses that button: Windows does
/// this only for buttons it draws itself, and would take OK instead.
pub fn dialog_message(h: HWND, msg: &MSG) -> bool {
    // SAFETY: plain queries and a message to a live control of `h`.
    unsafe {
        if msg.message == WM_KEYDOWN && msg.wParam as u16 == VK_RETURN && GetParent(msg.hwnd) == h && is_push_button(msg.hwnd) {
            SendMessageW(msg.hwnd, BM_CLICK, 0, 0);
            return true;
        }
        let before = GetFocus();
        let used = IsDialogMessageW(h, msg) != 0;
        if used && msg.message == WM_KEYDOWN && GetFocus() != before {
            // OK may have gained or lost the mark of the button that Enter presses.
            InvalidateRect(GetDlgItem(h, IDOK), null(), 0);
        }
        used
    }
}

pub fn is_push_button(h: HWND) -> bool {
    // SAFETY: plain query.
    class_name(h) == "Button" && unsafe { GetWindowLongPtrW(h, GWL_STYLE) } as u32 & BS_TYPEMASK == BS_OWNERDRAW
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Contrast as WCAG 2 defines it, from 1 to 21.
    fn contrast(a: u32, b: u32) -> f64 {
        let light = |c: u32| {
            let part = |shift: u32| {
                let v = (c >> shift & 0xFF) as f64 / 255.0;
                if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
            };
            0.2126 * part(0) + 0.7152 * part(8) + 0.0722 * part(16)
        };
        let (a, b) = (light(a), light(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    #[test]
    fn text_can_be_read() {
        assert!((contrast(rgb(0, 0, 0), rgb(255, 255, 255)) - 21.0).abs() < 0.01);
        for p in [DARK, light(false)] {
            let pairs = [
                (p.text, p.face),
                (p.field_text, p.field),
                (p.select_text, p.select),
                (p.caption_text, p.caption[0]),
                (p.caption_text, p.caption[1]),
                (p.caption_off_text, p.caption_off[0]),
                (p.caption_off_text, p.caption_off[1]),
                (p.gray_on_face(), p.face),
                (p.red, p.field),
            ];
            for (i, (ink, paper)) in pairs.into_iter().enumerate() {
                let c = contrast(ink, paper);
                assert!(c >= 4.0 && (!p.dark || c >= 4.5), "pair {i} of the {} colours: {c:.2}", if p.dark { "dark" } else { "light" });
            }
        }
        assert!(contrast(DARK.gray, DARK.face) >= 3.0);
        assert!(contrast(DARK.face, rgb(0, 0, 0)) < 2.0, "dark enough for a dark room");
    }

    #[test]
    fn choices_round_trip() {
        for c in [Choice::System, Choice::Light, Choice::Dark] {
            assert_eq!(Choice::parse(c.key()), c);
        }
        assert_eq!(Choice::parse("purple"), Choice::System);
    }

    #[test]
    fn colours_are_in_windows_order() {
        assert_eq!(rgb(0x11, 0x22, 0x33), 0x0033_2211);
    }

    #[test]
    fn sizes_match_windows() {
        // x64 sizes from the Windows SDK.
        assert_eq!(size_of::<PAINTSTRUCT>(), 72);
        assert_eq!(size_of::<DRAWITEMSTRUCT>(), 64);
        assert_eq!(size_of::<HDITEMW>(), 72);
        assert_eq!(size_of::<COMBOBOXINFO>(), 64);
        assert_eq!(size_of::<HIGHCONTRASTW>(), 16);
        assert_eq!(size_of::<MONITORINFO>(), 40);
        assert_eq!(size_of::<NCCALCSIZE_PARAMS>(), 56);
    }
}
