//! The few Win32 declarations the shell needs, written by hand (no windows-sys).

#![allow(non_snake_case, clippy::upper_case_acronyms)]

use std::ffi::{OsStr, c_void};
use std::os::windows::ffi::OsStrExt;

pub type HWND = *mut c_void;
pub type HMODULE = *mut c_void;
pub type HINSTANCE = *mut c_void;
pub type HMENU = *mut c_void;
pub type HFONT = *mut c_void;
pub type HBRUSH = *mut c_void;
pub type HCURSOR = *mut c_void;
pub type WPARAM = usize;
pub type LPARAM = isize;
pub type LRESULT = isize;
pub type WNDPROC = unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT;

#[repr(C)]
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct RECT {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

#[repr(C)]
pub struct POINT {
    pub x: i32,
    pub y: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GUID(pub u32, pub u16, pub u16, pub [u8; 8]);

/// For GetSaveFileNameW (Windows 2000 and later layout).
#[repr(C)]
pub struct OPENFILENAMEW {
    pub lStructSize: u32,
    pub hwndOwner: HWND,
    pub hInstance: HINSTANCE,
    pub lpstrFilter: *const u16,
    pub lpstrCustomFilter: *mut u16,
    pub nMaxCustFilter: u32,
    pub nFilterIndex: u32,
    pub lpstrFile: *mut u16,
    pub nMaxFile: u32,
    pub lpstrFileTitle: *mut u16,
    pub nMaxFileTitle: u32,
    pub lpstrInitialDir: *const u16,
    pub lpstrTitle: *const u16,
    pub Flags: u32,
    pub nFileOffset: u16,
    pub nFileExtension: u16,
    pub lpstrDefExt: *const u16,
    pub lCustData: isize,
    pub lpfnHook: *const c_void,
    pub lpTemplateName: *const u16,
    pub pvReserved: *mut c_void,
    pub dwReserved: u32,
    pub FlagsEx: u32,
}

#[repr(C)]
pub struct MSG {
    pub hwnd: HWND,
    pub message: u32,
    pub wParam: WPARAM,
    pub lParam: LPARAM,
    pub time: u32,
    pub pt: POINT,
    pub lPrivate: u32,
}

#[repr(C)]
pub struct WNDCLASSEXW {
    pub cbSize: u32,
    pub style: u32,
    pub lpfnWndProc: WNDPROC,
    pub cbClsExtra: i32,
    pub cbWndExtra: i32,
    pub hInstance: HINSTANCE,
    pub hIcon: *mut c_void,
    pub hCursor: HCURSOR,
    pub hbrBackground: HBRUSH,
    pub lpszMenuName: *const u16,
    pub lpszClassName: *const u16,
    pub hIconSm: *mut c_void,
}

#[repr(C)]
pub struct INITCOMMONCONTROLSEX {
    pub dwSize: u32,
    pub dwICC: u32,
}

#[repr(C)]
pub struct NMHDR {
    pub hwndFrom: HWND,
    pub idFrom: usize,
    pub code: i32,
}

#[repr(C)]
pub struct TCITEMW {
    pub mask: u32,
    pub dwState: u32,
    pub dwStateMask: u32,
    pub pszText: *const u16,
    pub cchTextMax: i32,
    pub iImage: i32,
    pub lParam: LPARAM,
}

#[repr(C)]
pub struct LVCOLUMNW {
    pub mask: u32,
    pub fmt: i32,
    pub cx: i32,
    pub pszText: *const u16,
    pub cchTextMax: i32,
    pub iSubItem: i32,
    pub iImage: i32,
    pub iOrder: i32,
    pub cxMin: i32,
    pub cxDefault: i32,
    pub cxIdeal: i32,
}

#[repr(C)]
pub struct LVITEMW {
    pub mask: u32,
    pub iItem: i32,
    pub iSubItem: i32,
    pub state: u32,
    pub stateMask: u32,
    pub pszText: *const u16,
    pub cchTextMax: i32,
    pub iImage: i32,
    pub lParam: LPARAM,
    pub iIndent: i32,
    pub iGroupId: i32,
    pub cColumns: u32,
    pub puColumns: *mut u32,
    pub piColFmt: *mut i32,
    pub iGroup: i32,
}

#[repr(C)]
pub struct NMLVDISPINFOW {
    pub hdr: NMHDR,
    pub item: LVITEMW,
}

/// The start of NMLVKEYDOWN.
#[repr(C)]
pub struct NMLVKEYDOWN {
    pub hdr: NMHDR,
    pub wVKey: u16,
}

#[repr(C)]
pub struct NMCUSTOMDRAW {
    pub hdr: NMHDR,
    pub dwDrawStage: u32,
    pub hdc: *mut c_void,
    pub rc: RECT,
    pub dwItemSpec: usize,
    pub uItemState: u32,
    pub lItemlParam: LPARAM,
}

/// The start of NMLVCUSTOMDRAW (the fields after the colours are not used).
#[repr(C)]
pub struct NMLVCUSTOMDRAW {
    pub nmcd: NMCUSTOMDRAW,
    pub clrText: u32,
    pub clrTextBk: u32,
}

// Window styles and messages.
pub const WS_OVERLAPPEDWINDOW: u32 = 0x00CF_0000;
pub const WS_POPUP: u32 = 0x8000_0000;
pub const WS_CAPTION: u32 = 0x00C0_0000;
pub const WS_SYSMENU: u32 = 0x0008_0000;
pub const WS_BORDER: u32 = 0x0080_0000;
pub const WS_CHILD: u32 = 0x4000_0000;
pub const WS_VISIBLE: u32 = 0x1000_0000;
pub const WS_CLIPCHILDREN: u32 = 0x0200_0000;
pub const WS_CLIPSIBLINGS: u32 = 0x0400_0000;
pub const WS_TABSTOP: u32 = 0x0001_0000;
pub const WS_EX_CLIENTEDGE: u32 = 0x0000_0200;
pub const WS_EX_DLGMODALFRAME: u32 = 0x0000_0001;
pub const WS_EX_TOPMOST: u32 = 0x0000_0008;
pub const WS_EX_TOOLWINDOW: u32 = 0x0000_0080;
pub const WS_EX_NOACTIVATE: u32 = 0x0800_0000;
pub const ES_AUTOHSCROLL: u32 = 0x0080;
pub const ES_NUMBER: u32 = 0x2000;
pub const SS_LEFT: u32 = 0;
pub const SS_NOPREFIX: u32 = 0x80;
pub const SS_ENDELLIPSIS: u32 = 0x4000;
pub const SS_EDITCONTROL: u32 = 0x2000;
pub const BS_PUSHBUTTON: u32 = 0;
pub const BS_DEFPUSHBUTTON: u32 = 1;
pub const BS_AUTOCHECKBOX: u32 = 3;
pub const SBARS_SIZEGRIP: u32 = 0x0100;
pub const TCS_FOCUSNEVER: u32 = 0x8000;
pub const CW_USEDEFAULT: i32 = i32::MIN;
pub const SW_SHOW: i32 = 5;
pub const SW_HIDE: i32 = 0;
pub const SW_RESTORE: i32 = 9;
pub const IDC_ARROW: usize = 32512;

pub const WM_DESTROY: u32 = 0x0002;
pub const WM_MOVE: u32 = 0x0003;
pub const WM_SIZE: u32 = 0x0005;
pub const WM_SETFOCUS: u32 = 0x0007;
pub const WM_CLOSE: u32 = 0x0010;
pub const WM_ENDSESSION: u32 = 0x0016;
pub const WM_SETFONT: u32 = 0x0030;
pub const WM_NOTIFY: u32 = 0x004E;
pub const WM_KEYDOWN: u32 = 0x0100;
pub const WM_SYSKEYDOWN: u32 = 0x0104;
pub const WM_COMMAND: u32 = 0x0111;
pub const WM_TIMER: u32 = 0x0113;
pub const WM_MOUSEMOVE: u32 = 0x0200;
pub const WM_LBUTTONUP: u32 = 0x0202;
pub const WM_MOUSEWHEEL: u32 = 0x020A;
pub const WM_XBUTTONDBLCLK: u32 = 0x020D;
pub const EN_KILLFOCUS: u16 = 0x0200;
pub const EN_CHANGE: u16 = 0x0300;
pub const BM_GETCHECK: u32 = 0x00F0;
pub const BM_SETCHECK: u32 = 0x00F1;
pub const WM_MBUTTONUP: u32 = 0x0208;
pub const WM_DPICHANGED: u32 = 0x02E0;
pub const WM_APP: u32 = 0x8000;
pub const EM_SETSEL: u32 = 0x00B1;
pub const EM_SETLIMITTEXT: u32 = 0x00C5;
pub const BN_CLICKED: u16 = 0;
pub const IDCANCEL: i32 = 2;

pub const LBS_NOINTEGRALHEIGHT: u32 = 0x0100;
pub const LB_ADDSTRING: u32 = 0x0180;
pub const LB_RESETCONTENT: u32 = 0x0184;
pub const LB_SETCURSEL: u32 = 0x0186;
pub const LB_GETCURSEL: u32 = 0x0188;
pub const LB_GETITEMHEIGHT: u32 = 0x01A1;
pub const LB_ITEMFROMPOINT: u32 = 0x01A9;

pub const LVM_FIRST: u32 = 0x1000;
pub const LVM_SETITEMSTATE: u32 = LVM_FIRST + 43;
pub const LVM_SETITEMCOUNT: u32 = LVM_FIRST + 47;
pub const LVSICF_NOSCROLL: isize = 2;
pub const LVIS_SELECTED: u32 = 2;
pub const LVN_ODSTATECHANGED: i32 = -115;
pub const LVN_KEYDOWN: i32 = -155;
pub const LVN_GETDISPINFOW: i32 = -177;
pub const NM_DBLCLK: i32 = -3;
pub const LVS_OWNERDATA: u32 = 0x1000;
pub const LVM_DELETEITEM: u32 = LVM_FIRST + 8;
pub const LVM_GETNEXTITEM: u32 = LVM_FIRST + 12;
pub const LVNI_SELECTED: isize = 0x2;
pub const LVN_ITEMCHANGED: i32 = -101;
pub const LVM_SETEXTENDEDLISTVIEWSTYLE: u32 = LVM_FIRST + 54;
pub const LVM_INSERTITEMW: u32 = LVM_FIRST + 77;
pub const LVM_INSERTCOLUMNW: u32 = LVM_FIRST + 97;
pub const LVM_SETITEMTEXTW: u32 = LVM_FIRST + 116;
pub const LVS_REPORT: u32 = 0x0001;
pub const LVS_SINGLESEL: u32 = 0x0004;
pub const LVS_SHOWSELALWAYS: u32 = 0x0008;
pub const LVS_NOSORTHEADER: u32 = 0x8000;
pub const LVS_EX_FULLROWSELECT: u32 = 0x0020;
pub const LVS_EX_LABELTIP: u32 = 0x4000;
pub const LVCF_FMT: u32 = 0x1;
pub const LVCF_WIDTH: u32 = 0x2;
pub const LVCF_TEXT: u32 = 0x4;
pub const LVCF_SUBITEM: u32 = 0x8;
pub const LVCFMT_LEFT: i32 = 0;
pub const LVCFMT_RIGHT: i32 = 1;
pub const LVIF_TEXT: u32 = 0x1;
pub const NM_CUSTOMDRAW: i32 = -12;
pub const CDDS_PREPAINT: u32 = 0x1;
pub const CDDS_ITEMPREPAINT: u32 = 0x1_0001;
pub const CDRF_DODEFAULT: LRESULT = 0;
pub const CDRF_NEWFONT: LRESULT = 0x2;
pub const CDRF_NOTIFYITEMDRAW: LRESULT = 0x20;

pub const TCM_FIRST: u32 = 0x1300;
pub const TCM_DELETEITEM: u32 = TCM_FIRST + 8;
pub const TCM_GETCURSEL: u32 = TCM_FIRST + 11;
pub const TCM_SETCURSEL: u32 = TCM_FIRST + 12;
pub const TCM_HITTEST: u32 = TCM_FIRST + 13;
pub const TCM_SETITEMW: u32 = TCM_FIRST + 61;
pub const TCM_INSERTITEMW: u32 = TCM_FIRST + 62;
pub const TCIF_TEXT: u32 = 0x0001;
pub const TCN_SELCHANGE: i32 = -551;
pub const SB_SETTEXTW: u32 = 0x0400 + 11;
pub const SB_SETPARTS: u32 = 0x0400 + 4;
pub const ICC_LISTVIEW_CLASSES: u32 = 0x0001;
pub const ICC_BAR_CLASSES: u32 = 0x0004;
pub const ICC_TAB_CLASSES: u32 = 0x0008;

pub const VK_TAB: u16 = 0x09;
pub const VK_RETURN: u16 = 0x0D;
pub const VK_ESCAPE: u16 = 0x1B;
pub const VK_LEFT: u16 = 0x25;
pub const VK_UP: u16 = 0x26;
pub const VK_RIGHT: u16 = 0x27;
pub const VK_DOWN: u16 = 0x28;
pub const VK_DELETE: u16 = 0x2E;
pub const VK_F3: u16 = 0x72;
pub const VK_F4: u16 = 0x73;
pub const VK_F5: u16 = 0x74;
pub const VK_F6: u16 = 0x75;
pub const VK_F11: u16 = 0x7A;
pub const VK_CONTROL: i32 = 0x11;
pub const VK_SHIFT: i32 = 0x10;
pub const VK_MENU: i32 = 0x12;

pub const MB_OK: u32 = 0;
pub const MB_ICONERROR: u32 = 0x10;
pub const IDOK: i32 = 1;

pub const MF_STRING: u32 = 0;
pub const MF_SEPARATOR: u32 = 0x800;
pub const MF_GRAYED: u32 = 0x1;
pub const MF_CHECKED: u32 = 0x8;

/// Per-monitor DPI awareness v2.
pub const DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2: isize = -4;

#[link(name = "user32")]
unsafe extern "system" {
    pub fn RegisterClassExW(wc: *const WNDCLASSEXW) -> u16;
    pub fn CreateWindowExW(
        ex_style: u32,
        class: *const u16,
        name: *const u16,
        style: u32,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        parent: HWND,
        menu: HMENU,
        instance: HINSTANCE,
        param: *mut c_void,
    ) -> HWND;
    pub fn DefWindowProcW(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT;
    pub fn GetMessageW(msg: *mut MSG, h: HWND, min: u32, max: u32) -> i32;
    pub fn TranslateMessage(msg: *const MSG) -> i32;
    pub fn DispatchMessageW(msg: *const MSG) -> LRESULT;
    pub fn PostQuitMessage(code: i32);
    pub fn PostMessageW(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> i32;
    pub fn SendMessageW(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT;
    pub fn ShowWindow(h: HWND, cmd: i32) -> i32;
    pub fn UpdateWindow(h: HWND) -> i32;
    pub fn MoveWindow(h: HWND, x: i32, y: i32, w: i32, h2: i32, repaint: i32) -> i32;
    pub fn SetWindowPos(h: HWND, after: HWND, x: i32, y: i32, cx: i32, cy: i32, flags: u32) -> i32;
    pub fn GetClientRect(h: HWND, r: *mut RECT) -> i32;
    pub fn GetWindowRect(h: HWND, r: *mut RECT) -> i32;
    pub fn SetWindowTextW(h: HWND, text: *const u16) -> i32;
    pub fn GetWindowTextW(h: HWND, buf: *mut u16, max: i32) -> i32;
    pub fn GetWindowTextLengthW(h: HWND) -> i32;
    pub fn EnableWindow(h: HWND, enable: i32) -> i32;
    pub fn SetFocus(h: HWND) -> HWND;
    pub fn GetFocus() -> HWND;
    pub fn MessageBoxW(h: HWND, text: *const u16, caption: *const u16, kind: u32) -> i32;
    pub fn LoadCursorW(instance: HINSTANCE, name: *const u16) -> HCURSOR;
    pub fn GetDpiForWindow(h: HWND) -> u32;
    pub fn SetProcessDpiAwarenessContext(ctx: isize) -> i32;
    pub fn GetKeyState(key: i32) -> i16;
    pub fn DestroyWindow(h: HWND) -> i32;
    pub fn SetTimer(h: HWND, id: usize, ms: u32, f: *const c_void) -> usize;
    pub fn KillTimer(h: HWND, id: usize) -> i32;
    pub fn IsDialogMessageW(h: HWND, msg: *const MSG) -> i32;
    pub fn SetForegroundWindow(h: HWND) -> i32;
    pub fn InvalidateRect(h: HWND, r: *const RECT, erase: i32) -> i32;
    pub fn CreatePopupMenu() -> HMENU;
    pub fn AppendMenuW(m: HMENU, flags: u32, id: usize, text: *const u16) -> i32;
    pub fn TrackPopupMenu(m: HMENU, flags: u32, x: i32, y: i32, reserved: i32, h: HWND, r: *const RECT) -> i32;
    pub fn DestroyMenu(m: HMENU) -> i32;
    pub fn GetDC(h: HWND) -> *mut c_void;
    pub fn ReleaseDC(h: HWND, dc: *mut c_void) -> i32;
    pub fn DrawTextW(dc: *mut c_void, text: *const u16, len: i32, r: *mut RECT, format: u32) -> i32;
}

pub const SWP_NOZORDER: u32 = 0x0004;
pub const SWP_NOACTIVATE: u32 = 0x0010;
pub const SWP_SHOWWINDOW: u32 = 0x0040;
pub const SWP_NOSIZE: u32 = 0x0001;
pub const SWP_NOMOVE: u32 = 0x0002;
pub const SWP_FRAMECHANGED: u32 = 0x0020;

// Painting, the title bar and the theme.
pub type HDC = *mut c_void;

#[repr(C)]
pub struct PAINTSTRUCT {
    pub hdc: HDC,
    pub fErase: i32,
    pub rcPaint: RECT,
    pub fRestore: i32,
    pub fIncUpdate: i32,
    pub rgbReserved: [u8; 32],
}

#[repr(C)]
#[allow(non_camel_case_types)]
pub struct NCCALCSIZE_PARAMS {
    pub rgrc: [RECT; 3],
    pub lppos: *mut c_void,
}

#[repr(C)]
pub struct MONITORINFO {
    pub cbSize: u32,
    pub rcMonitor: RECT,
    pub rcWork: RECT,
    pub dwFlags: u32,
}

#[repr(C)]
pub struct DRAWITEMSTRUCT {
    pub CtlType: u32,
    pub CtlID: u32,
    pub itemID: u32,
    pub itemAction: u32,
    pub itemState: u32,
    pub hwndItem: HWND,
    pub hDC: HDC,
    pub rcItem: RECT,
    pub itemData: usize,
}

#[repr(C)]
pub struct HDITEMW {
    pub mask: u32,
    pub cxy: i32,
    pub pszText: *mut u16,
    pub hbm: *mut c_void,
    pub cchTextMax: i32,
    pub fmt: i32,
    pub lParam: LPARAM,
    pub iImage: i32,
    pub iOrder: i32,
    pub type_: u32,
    pub pvFilter: *mut c_void,
    pub state: u32,
}

#[repr(C)]
pub struct COMBOBOXINFO {
    pub cbSize: u32,
    pub rcItem: RECT,
    pub rcButton: RECT,
    pub stateButton: u32,
    pub hwndCombo: HWND,
    pub hwndItem: HWND,
    pub hwndList: HWND,
}

#[repr(C)]
pub struct HIGHCONTRASTW {
    pub cbSize: u32,
    pub dwFlags: u32,
    pub lpszDefaultScheme: *mut u16,
}

pub const GWLP_WNDPROC: i32 = -4;
pub const GWL_STYLE: i32 = -16;
pub const WM_PAINT: u32 = 0x000F;
pub const WM_ERASEBKGND: u32 = 0x0014;
pub const WM_SETTEXT: u32 = 0x000C;
pub const WM_GETFONT: u32 = 0x0031;
pub const WM_SETTINGCHANGE: u32 = 0x001A;
pub const WM_ENABLE: u32 = 0x000A;
pub const WM_KILLFOCUS: u32 = 0x0008;
pub const WM_DRAWITEM: u32 = 0x002B;
pub const WM_NCDESTROY: u32 = 0x0082;
pub const WM_NCCALCSIZE: u32 = 0x0083;
pub const WM_NCHITTEST: u32 = 0x0084;
pub const WM_NCPAINT: u32 = 0x0085;
pub const WM_NCACTIVATE: u32 = 0x0086;
pub const WM_NCLBUTTONDOWN: u32 = 0x00A1;
pub const WM_NCLBUTTONUP: u32 = 0x00A2;
pub const WM_NCLBUTTONDBLCLK: u32 = 0x00A3;
pub const WM_SYSCOMMAND: u32 = 0x0112;
pub const WM_LBUTTONDOWN: u32 = 0x0201;
pub const WM_CAPTURECHANGED: u32 = 0x0215;
pub const WM_THEMECHANGED: u32 = 0x031A;
pub const WM_SYSCOLORCHANGE: u32 = 0x0015;
pub const WM_DISPLAYCHANGE: u32 = 0x007E;
pub const WM_CTLCOLOREDIT: u32 = 0x0133;
pub const WM_CTLCOLORLISTBOX: u32 = 0x0134;
pub const WM_CTLCOLORBTN: u32 = 0x0135;
pub const WM_CTLCOLORSTATIC: u32 = 0x0138;
pub const WM_UPDATEUISTATE: u32 = 0x0128;
pub const BM_GETSTATE: u32 = 0x00F2;
pub const BM_SETSTATE: u32 = 0x00F3;
pub const BM_SETSTYLE: u32 = 0x00F4;
pub const BM_CLICK: u32 = 0x00F5;
pub const BS_OWNERDRAW: u32 = 0x000B;
pub const BS_TYPEMASK: u32 = 0x000F;
pub const BST_PUSHED: isize = 0x0004;
pub const ODT_BUTTON: u32 = 4;
pub const ODS_SELECTED: u32 = 0x0001;
pub const ODS_DISABLED: u32 = 0x0004;
pub const ODS_FOCUS: u32 = 0x0010;
pub const HTCLIENT: isize = 1;
pub const HTCAPTION: isize = 2;
pub const HTMINBUTTON: isize = 8;
pub const HTMAXBUTTON: isize = 9;
pub const HTTOP: isize = 12;
pub const HTTOPLEFT: isize = 13;
pub const HTTOPRIGHT: isize = 14;
pub const HTCLOSE: isize = 20;
pub const SC_MINIMIZE: usize = 0xF020;
pub const SC_MAXIMIZE: usize = 0xF030;
pub const SC_CLOSE: usize = 0xF060;
pub const SC_RESTORE: usize = 0xF120;
pub const WS_THICKFRAME: u32 = 0x0004_0000;
pub const WS_MAXIMIZEBOX: u32 = 0x0001_0000;
pub const WS_MINIMIZEBOX: u32 = 0x0002_0000;
pub const WS_VSCROLL: u32 = 0x0020_0000;
pub const SM_CYSIZEFRAME: i32 = 33;
pub const SM_CXPADDEDBORDER: i32 = 92;
pub const DT_CENTER: u32 = 0x1;
pub const DT_RIGHT: u32 = 0x2;
pub const DT_VCENTER: u32 = 0x4;
pub const DT_WORDBREAK: u32 = 0x10;
pub const DT_SINGLELINE: u32 = 0x20;
pub const DT_CALCRECT: u32 = 0x400;
pub const DT_NOPREFIX: u32 = 0x800;
pub const DT_END_ELLIPSIS: u32 = 0x8000;
pub const RDW_INVALIDATE: u32 = 0x1;
pub const RDW_ERASE: u32 = 0x4;
pub const RDW_ALLCHILDREN: u32 = 0x80;
pub const RDW_FRAME: u32 = 0x400;
pub const DC_BRUSH: i32 = 18;
pub const TRANSPARENT: i32 = 1;
pub const LVM_SETBKCOLOR: u32 = LVM_FIRST + 1;
pub const LVM_GETITEMCOUNT: u32 = LVM_FIRST + 4;
pub const LVM_GETHEADER: u32 = LVM_FIRST + 31;
pub const LVM_GETITEMSTATE: u32 = LVM_FIRST + 44;
pub const LVM_SETTEXTCOLOR: u32 = LVM_FIRST + 36;
pub const LVM_SETTEXTBKCOLOR: u32 = LVM_FIRST + 38;
pub const HDM_GETITEMCOUNT: u32 = 0x1200;
pub const HDM_GETITEMRECT: u32 = 0x1207;
pub const HDM_GETITEMW: u32 = 0x120B;
pub const HDI_TEXT: u32 = 0x2;
pub const HDI_FORMAT: u32 = 0x4;
pub const TCM_GETITEMCOUNT: u32 = TCM_FIRST + 4;
pub const TCM_GETITEMRECT: u32 = TCM_FIRST + 10;
pub const TCM_GETITEMW: u32 = TCM_FIRST + 60;
pub const SB_GETPARTS: u32 = 0x0400 + 6;
pub const SB_GETRECT: u32 = 0x0400 + 10;
pub const SB_GETTEXTLENGTHW: u32 = 0x0400 + 12;
pub const SB_GETTEXTW: u32 = 0x0400 + 13;
pub const CB_ADDSTRING: u32 = 0x0143;
pub const CB_GETCOMBOBOXINFO: u32 = 0x0164;
pub const CB_LIMITTEXT: u32 = 0x0141;
pub const CBS_DROPDOWN: u32 = 0x0002;
pub const CBS_AUTOHSCROLL: u32 = 0x0040;
pub const CDIS_SELECTED: u32 = 0x0001;
pub const MF_POPUP: u32 = 0x10;
pub const VK_SPACE: u16 = 0x20;
pub const VK_F10: u16 = 0x79;

#[link(name = "user32")]
unsafe extern "system" {
    pub fn SetWindowLongPtrW(h: HWND, index: i32, value: isize) -> isize;
    pub fn GetWindowLongPtrW(h: HWND, index: i32) -> isize;
    pub fn CallWindowProcW(prev: WNDPROC, h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT;
    pub fn BeginPaint(h: HWND, ps: *mut PAINTSTRUCT) -> HDC;
    pub fn EndPaint(h: HWND, ps: *const PAINTSTRUCT) -> i32;
    pub fn FillRect(dc: HDC, r: *const RECT, brush: HBRUSH) -> i32;
    pub fn GetWindowDC(h: HWND) -> HDC;
    pub fn ScreenToClient(h: HWND, p: *mut POINT) -> i32;
    pub fn ClientToScreen(h: HWND, p: *mut POINT) -> i32;
    pub fn SetCapture(h: HWND) -> HWND;
    pub fn ReleaseCapture() -> i32;
    pub fn IsZoomed(h: HWND) -> i32;
    pub fn GetWindowPlacement(h: HWND, p: *mut WINDOWPLACEMENT) -> i32;
    pub fn SetWindowPlacement(h: HWND, p: *const WINDOWPLACEMENT) -> i32;
    pub fn IsWindowEnabled(h: HWND) -> i32;
    pub fn IsWindowVisible(h: HWND) -> i32;
    pub fn GetSystemMetricsForDpi(index: i32, dpi: u32) -> i32;
    pub fn GetClassNameW(h: HWND, buf: *mut u16, max: i32) -> i32;
    pub fn EnumThreadWindows(thread: u32, f: unsafe extern "system" fn(HWND, LPARAM) -> i32, l: LPARAM) -> i32;
    pub fn EnumChildWindows(h: HWND, f: unsafe extern "system" fn(HWND, LPARAM) -> i32, l: LPARAM) -> i32;
    pub fn RedrawWindow(h: HWND, r: *const RECT, region: *mut c_void, flags: u32) -> i32;
    pub fn GetSysColor(index: i32) -> u32;
    pub fn SystemParametersInfoW(action: u32, param: u32, value: *mut c_void, ini: u32) -> i32;
    pub fn DrawFocusRect(dc: HDC, r: *const RECT) -> i32;
    pub fn CheckMenuRadioItem(m: HMENU, first: u32, last: u32, check: u32, flags: u32) -> i32;
    pub fn GetParent(h: HWND) -> HWND;
    pub fn GetDlgItem(h: HWND, id: i32) -> HWND;
    pub fn FindWindowExW(parent: HWND, after: HWND, class: *const u16, name: *const u16) -> HWND;
    pub fn MonitorFromWindow(h: HWND, flags: u32) -> *mut c_void;
    pub fn GetMonitorInfoW(monitor: *mut c_void, info: *mut MONITORINFO) -> i32;
}

#[link(name = "gdi32")]
unsafe extern "system" {
    pub fn SetTextColor(dc: HDC, color: u32) -> u32;
    pub fn SetBkColor(dc: HDC, color: u32) -> u32;
    pub fn SetBkMode(dc: HDC, mode: i32) -> i32;
    pub fn GetStockObject(kind: i32) -> *mut c_void;
    pub fn SetDCBrushColor(dc: HDC, color: u32) -> u32;
    pub fn CreateSolidBrush(color: u32) -> HBRUSH;
    pub fn CreateCompatibleDC(dc: HDC) -> HDC;
    pub fn CreateCompatibleBitmap(dc: HDC, w: i32, h: i32) -> *mut c_void;
    #[allow(clippy::too_many_arguments)]
    pub fn BitBlt(to: HDC, x: i32, y: i32, w: i32, h: i32, from: HDC, fx: i32, fy: i32, how: u32) -> i32;
    pub fn DeleteDC(dc: HDC) -> i32;
    pub fn GetDeviceCaps(dc: HDC, what: i32) -> i32;
    pub fn StartDocW(dc: HDC, d: *const DOCINFOW) -> i32;
    pub fn StartPage(dc: HDC) -> i32;
    pub fn EndPage(dc: HDC) -> i32;
    pub fn EndDoc(dc: HDC) -> i32;
    pub fn AbortDoc(dc: HDC) -> i32;
    pub fn SetStretchBltMode(dc: HDC, mode: i32) -> i32;
    #[allow(clippy::too_many_arguments)]
    pub fn StretchDIBits(dc: HDC, x: i32, y: i32, w: i32, h: i32, fx: i32, fy: i32, fw: i32, fh: i32, bits: *const c_void, info: *const BITMAPINFO, usage: u32, how: u32) -> i32;
    #[cfg(feature = "automation")]
    pub fn CreateDCW(driver: *const u16, device: *const u16, port: *const u16, mode: *const c_void) -> HDC;
}

pub const HORZRES: i32 = 8;
pub const VERTRES: i32 = 10;
pub const LOGPIXELSX: i32 = 88;
pub const LOGPIXELSY: i32 = 90;
pub const PHYSICALWIDTH: i32 = 110;
pub const PHYSICALHEIGHT: i32 = 111;
pub const PHYSICALOFFSETX: i32 = 112;
pub const PHYSICALOFFSETY: i32 = 113;

/// Where a window is, and where it goes back to when it is not maximized any more.
#[repr(C)]
#[derive(Default)]
pub struct WINDOWPLACEMENT {
    pub length: u32,
    pub flags: u32,
    pub showCmd: u32,
    pub ptMinPosition: [i32; 2],
    pub ptMaxPosition: [i32; 2],
    pub rcNormalPosition: RECT,
}

const _: () = assert!(size_of::<WINDOWPLACEMENT>() == 44);

#[repr(C)]
pub struct DOCINFOW {
    pub cbSize: i32,
    pub lpszDocName: *const u16,
    pub lpszOutput: *const u16,
    pub lpszDatatype: *const u16,
    pub fwType: u32,
}

/// BITMAPINFOHEADER and room for the colours of an 8-bit picture.
#[repr(C)]
pub struct BITMAPINFO {
    biSize: u32,
    biWidth: i32,
    biHeight: i32,
    biPlanes: u16,
    biBitCount: u16,
    biCompression: u32,
    biSizeImage: u32,
    biXPelsPerMeter: i32,
    biYPelsPerMeter: i32,
    biClrUsed: u32,
    biClrImportant: u32,
    pub colors: [u32; 256],
}

impl BITMAPINFO {
    pub fn top_down(width: i32, height: i32, bits: u16) -> BITMAPINFO {
        BITMAPINFO { biSize: 40, biWidth: width, biHeight: -height, biPlanes: 1, biBitCount: bits, biCompression: 0, biSizeImage: 0, biXPelsPerMeter: 0, biYPelsPerMeter: 0, biClrUsed: 0, biClrImportant: 0, colors: [0; 256] }
    }
}

#[repr(C)]
pub struct PRINTDLGW {
    pub lStructSize: u32,
    pub hwndOwner: HWND,
    pub hDevMode: *mut c_void,
    pub hDevNames: *mut c_void,
    pub hDC: HDC,
    pub Flags: u32,
    pub nFromPage: u16,
    pub nToPage: u16,
    pub nMinPage: u16,
    pub nMaxPage: u16,
    pub nCopies: u16,
    pub hInstance: HINSTANCE,
    pub lCustData: isize,
    pub lpfnPrintHook: *const c_void,
    pub lpfnSetupHook: *const c_void,
    pub lpPrintTemplateName: *const u16,
    pub lpSetupTemplateName: *const u16,
    pub hPrintTemplate: *mut c_void,
    pub hSetupTemplate: *mut c_void,
}

const _: () = assert!(size_of::<PRINTDLGW>() == 120 && size_of::<BITMAPINFO>() == 40 + 1024);

#[link(name = "kernel32")]
unsafe extern "system" {
    pub fn GetLocaleInfoEx(name: *const u16, what: u32, to: *mut u16, room: i32) -> i32;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    pub fn GetCurrentThreadId() -> u32;
}

/// A function exported only by number from one of Windows' own DLLs (System32 only).
pub fn system_ordinal(dll: &str, ordinal: u16) -> Option<*const c_void> {
    const LOAD_LIBRARY_SEARCH_SYSTEM32: u32 = 0x800;
    let name = wide(dll);
    // SAFETY: a NUL-terminated name; an ordinal passed as the name pointer is what GetProcAddress
    // documents for MAKEINTRESOURCE.
    unsafe {
        let module = LoadLibraryExW(name.as_ptr(), std::ptr::null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
        let p = if module.is_null() { std::ptr::null() } else { GetProcAddress(module, ordinal as usize as *const u8) };
        (!p.is_null()).then_some(p)
    }
}

pub fn class_name(h: HWND) -> String {
    let mut buf = [0u16; 64];
    // SAFETY: the buffer's length is passed.
    let n = unsafe { GetClassNameW(h, buf.as_mut_ptr(), buf.len() as i32) }.max(0) as usize;
    String::from_utf16_lossy(&buf[..n])
}

#[link(name = "gdi32")]
unsafe extern "system" {
    #[allow(clippy::too_many_arguments)]
    pub fn CreateFontW(
        height: i32,
        width: i32,
        escapement: i32,
        orientation: i32,
        weight: i32,
        italic: u32,
        underline: u32,
        strike: u32,
        charset: u32,
        out_precision: u32,
        clip_precision: u32,
        quality: u32,
        pitch: u32,
        face: *const u16,
    ) -> HFONT;
    pub fn DeleteObject(obj: *mut c_void) -> i32;
    pub fn SelectObject(dc: *mut c_void, obj: *mut c_void) -> *mut c_void;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    pub fn GetModuleHandleW(name: *const u16) -> HMODULE;
    pub fn GetSystemTimeAsFileTime(t: *mut u64);
    pub fn FileTimeToLocalFileTime(utc: *const u64, local: *mut u64) -> i32;
    pub fn LoadLibraryW(name: *const u16) -> HMODULE;
    pub fn GetProcAddress(module: HMODULE, name: *const u8) -> *const c_void;
    pub fn SetDllDirectoryW(dir: *const u16) -> i32;
    pub fn LoadLibraryExW(name: *const u16, file: *mut c_void, flags: u32) -> HMODULE;
}

#[link(name = "comctl32")]
unsafe extern "system" {
    pub fn InitCommonControlsEx(icc: *const INITCOMMONCONTROLSEX) -> i32;
}

/// A function from one of Windows' own DLLs, loaded on first use (so it costs nothing at
/// startup) and only from System32. `symbol` ends with a NUL.
pub fn system_function(dll: &str, symbol: &'static str) -> Option<*const c_void> {
    const LOAD_LIBRARY_SEARCH_SYSTEM32: u32 = 0x800;
    assert!(symbol.ends_with('\0'));
    let name = wide(dll);
    // SAFETY: both names are NUL-terminated; the DLL stays loaded.
    unsafe {
        let module = LoadLibraryExW(name.as_ptr(), std::ptr::null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
        let p = if module.is_null() { std::ptr::null() } else { GetProcAddress(module, symbol.as_ptr()) };
        (!p.is_null()).then_some(p)
    }
}

/// NUL-terminated UTF-16 for Win32 calls.
pub fn wide(s: impl AsRef<OsStr>) -> Vec<u16> {
    s.as_ref().encode_wide().chain(std::iter::once(0)).collect()
}

pub fn key_down(vk: i32) -> bool {
    // SAFETY: plain query of the calling thread's keyboard state.
    unsafe { GetKeyState(vk) < 0 }
}

/// Reads a window's text.
pub fn window_text(h: HWND) -> String {
    // SAFETY: the buffer is sized from GetWindowTextLengthW plus the NUL.
    unsafe {
        let n = GetWindowTextLengthW(h).max(0) as usize;
        let mut buf = vec![0u16; n + 1];
        let got = GetWindowTextW(h, buf.as_mut_ptr(), buf.len() as i32).max(0) as usize;
        String::from_utf16_lossy(&buf[..got.min(n)])
    }
}

pub fn set_text(h: HWND, s: &str) {
    let w = wide(s);
    // SAFETY: w is NUL-terminated UTF-16 that outlives the call.
    unsafe { SetWindowTextW(h, w.as_ptr()) };
}

/// Windows' own message box, for the time before there is a Crisp window. Later: ask.rs.
pub fn message_box(owner: HWND, text: &str, caption: &str, kind: u32) -> i32 {
    let (t, c) = (wide(text), wide(caption));
    // SAFETY: both strings are NUL-terminated UTF-16.
    unsafe { MessageBoxW(owner, t.as_ptr(), c.as_ptr(), kind) }
}

/// The classic UI font (Microsoft Sans Serif) at a pixel height, already scaled (theme::scale).
pub fn ui_font(px: f64, weight: i32) -> HFONT {
    let face = wide("Microsoft Sans Serif");
    // SAFETY: plain GDI font creation with a NUL-terminated face name.
    unsafe { CreateFontW(-(px.round() as i32), 0, 0, 0, weight, 0, 0, 0, 1, 0, 0, 5, 0, face.as_ptr()) }
}
