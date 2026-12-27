//! Bookmarks, history and saved passwords as the user sees them: the windows that list them, the box
//! to add a bookmark, and what the rest of the browser asks for (recording a visit, suggestions,
//! the logins of a site).

use crate::ask::{self, Field, ask, notice};
use crate::bookmarks::{self, Bookmark, Bookmarks, folder_text, parse_folder};
use crate::browser::{self, main_hwnd};
use crate::csv;
use crate::filedialog::{self, ALL_FILES, Kind};
use crate::history::{self, History, Suggestion};
use crate::newtab;
use crate::passwords::{self, Passwords, Secret};
use crate::settings;
use crate::store;
use crate::suggest;
use crate::update::now_unix;
use crate::verify::{self, Answer};
use crate::win32::*;
use crate::{frame, theme};
use std::cell::RefCell;
use std::path::PathBuf;
use std::ptr::null_mut;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum View {
    Bookmarks,
    History,
    Passwords,
}

const ID_LIST: u16 = 320;
const ID_OPEN: u16 = IDOK as u16;
const ID_EDIT: u16 = 322;
const ID_DELETE: u16 = 323;
const ID_IMPORT: u16 = 324;
const ID_EXPORT: u16 = 325;
const ID_CLEAR: u16 = 326;
const ID_KEEP: u16 = 327;
const ID_SEARCH: u16 = 328;
const ID_LABEL: u16 = 329;
const ID_COUNT: u16 = 330;
const ID_ASK: u16 = 331;
const HTML: Kind = ("Bookmarks file", "*.html;*.htm");
const CSV: Kind = ("Passwords file", "*.csv");
/// Opening a long selection by accident should not open hundreds of tabs.
const MAX_OPEN: usize = 15;
/// Larger files are not somebody's bookmarks.
const MAX_IMPORT: u64 = 200_000_000;
const MAX_PASSWORDS_FILE: u64 = 20_000_000;
/// After Windows said who is there, further passwords are shown without asking for this long, while
/// the Passwords window stays open.
const STILL_THERE: Duration = Duration::from_secs(60);

struct Data {
    profile: PathBuf,
    bookmarks: Bookmarks,
    history: History,
    passwords: Passwords,
    keep: bool,
    show_without_asking: bool,
    /// When Windows last said that it is the user.
    verified: Option<Instant>,
    /// Hosts that were in history from an earlier day when they were visited in this run.
    familiar: std::collections::HashSet<String>,
}

#[derive(Clone, Default)]
struct Row {
    cells: [String; 3],
    url: String,
    /// The bookmark behind the row; None in the History window.
    bookmark: Option<Bookmark>,
    /// The site and user name behind a row of the Passwords window; no user name for a site that is
    /// on the list of those never to ask about.
    login: Option<(String, Option<String>)>,
}

/// Window handles and sizes, copied out before any message is sent: sending one can call back into
/// this module.
#[derive(Clone)]
struct Win {
    view: View,
    hwnd: HWND,
    label: HWND,
    search: HWND,
    count: HWND,
    list: HWND,
    keep: HWND,
    buttons: Vec<(u16, HWND, f64)>,
    font: HFONT,
    scale: f64,
}

thread_local! {
    static DATA: RefCell<Option<Data>> = const { RefCell::new(None) };
    static WINS: RefCell<Vec<Win>> = const { RefCell::new(Vec::new()) };
    /// Rows shown, for each view. The list asks for their text while it draws.
    static ROWS: RefCell<[Vec<Row>; 3]> = const { RefCell::new([Vec::new(), Vec::new(), Vec::new()]) };
}

fn with<R>(f: impl FnOnce(&mut Data) -> R) -> Option<R> {
    DATA.with(|d| d.borrow_mut().as_mut().map(f))
}

fn win(view: View) -> Option<Win> {
    WINS.with(|w| w.borrow().iter().find(|w| w.view == view).cloned())
}

fn win_of(h: HWND) -> Option<Win> {
    WINS.with(|w| w.borrow().iter().find(|w| w.hwnd == h).cloned())
}

// For the browser window.

/// Reads both files. The profile's private folder must exist.
pub fn start(profile: &std::path::Path) {
    let dir = store::dir(profile);
    let set = settings::load(profile);
    let mut data = Data {
        profile: profile.to_path_buf(),
        bookmarks: Bookmarks::new(&dir),
        history: History::new(&dir),
        passwords: Passwords::new(&dir),
        keep: !set.no_history,
        show_without_asking: set.show_without_asking,
        verified: None,
        familiar: Default::default(),
    };
    let _ = data.bookmarks.refresh();
    data.history.load(now_unix());
    DATA.with(|d| *d.borrow_mut() = Some(data));
}

/// A visit this long ago was on another day, not a moment before on the way to the same page.
const EARLIER: u64 = 12 * 3600;

/// Whether the user has dealt with this host before: a saved password, a bookmark, a visit on an earlier day, or
/// a click on "I know it".
pub fn knows(host: &str) -> bool {
    let of = |url: &str| crisp_block::host_of(url) == host;
    let now = now_unix();
    with(|d| {
        crate::sites::is_mine(&d.profile, host)
            || d.familiar.contains(host)
            || d.passwords.logins().iter().any(|l| of(&l.site))
            || d.bookmarks.list().iter().any(|b| of(&b.url))
            || d.history.pages().any(|p| p.last + EARLIER < now && of(&p.url))
    }) == Some(true)
}

pub fn now_known(host: &str) -> std::io::Result<()> {
    with(|d| crate::sites::add_mine(&d.profile, host)).unwrap_or(Ok(()))
}

/// The site a password typed on `host` is saved for, if that is another one. Short ones are left out: the first
/// letters of one password can be all of another.
pub fn used_elsewhere(host: &str, typed: &str) -> Option<String> {
    if typed.chars().count() < 6 {
        return None;
    }
    with(|d| {
        let mut others = d.passwords.logins().iter().filter(|l| crisp_block::host_of(&l.site) != host);
        others.find(|l| l.password().is_some_and(|p| p.text() == typed)).map(|l| l.site.clone())
    })
    .flatten()
}

/// A page was shown. Returns whether history has something to save.
pub fn visited(url: &str, title: &str, instead_of: Option<&str>) -> bool {
    let kept = with(|d| {
        if d.keep {
            let now = now_unix();
            if d.history.pages().any(|p| p.url == url && p.last + EARLIER < now) {
                d.familiar.insert(crisp_block::host_of(url));
            }
            d.history.visit(url, title, now, instead_of);
        }
        d.keep
    });
    if kept == Some(true) {
        refresh(View::History);
    }
    kept == Some(true)
}

/// A page shown before got its title.
pub fn titled(url: &str, title: &str) -> bool {
    with(|d| d.keep && { d.history.set_title(url, title); d.history.needs_saving() }) == Some(true)
}

/// Whether the user wants history to be kept. The open tabs are written down only then, too.
pub fn keeps() -> bool {
    with(|d| d.keep) == Some(true)
}

/// Deletes all of history.
pub fn clear_history() -> std::io::Result<()> {
    let done = with(|d| {
        d.familiar.clear();
        d.history.clear()
    });
    refresh(View::History);
    done.unwrap_or(Ok(()))
}

/// Writes history if it changed. A failure is not shown: it is tried again after the next page.
pub fn save() {
    with(|d| {
        let _ = d.history.save(now_unix());
    });
}

pub fn suggestions(typed: &str) -> Vec<Suggestion> {
    with(|d| {
        let _ = d.bookmarks.refresh();
        history::suggest(typed, d.history.pages(), d.bookmarks.list(), now_unix(), suggest::MAX)
    })
    .unwrap_or_default()
}

/// Takes over what other windows saved, and says what is wrong once.
pub fn read_passwords() -> Result<(), String> {
    let r = with(|d| d.passwords.refresh()).unwrap_or(Ok(()));
    refresh(View::Passwords);
    r
}

/// The user names saved for a site, the one used last first.
pub fn users(site: &str) -> Vec<String> {
    with(|d| d.passwords.for_site(site).into_iter().map(|l| l.user.clone()).collect()).unwrap_or_default()
}

pub fn password(site: &str, user: &str) -> Option<Secret> {
    with(|d| d.passwords.for_site(site).into_iter().find(|l| l.user == user)?.password()).flatten()
}

/// Whether there is something to save: the user name to show, and whether that login exists. None
/// when the password is saved already or the user does not want to be asked. `change`: the form asked
/// for a new password, so one without a user name belongs to the only login there is. Any other
/// field without a name may be for a PIN or a code, which must not replace a password.
pub fn worth_saving(site: &str, user: &str, new: &Secret, change: bool) -> Option<(String, bool)> {
    if !passwords::fits(user, new.text()) || with(|d| d.passwords.never().iter().any(|s| s == site)) != Some(false) {
        return None;
    }
    let users = users(site);
    let same = |u: &String| password(site, u).is_some_and(|p| p.text() == new.text());
    let user = match users.as_slice() {
        [only] if change && user.is_empty() => only,
        _ => user,
    };
    let known = users.iter().find(|u| *u == user);
    if known.is_some_and(same) || user.is_empty() && users.iter().any(same) {
        return None;
    }
    Some((user.to_string(), known.is_some()))
}

/// False when that login exists and `replace` is not set.
pub fn save_password(site: &str, user: &str, password: &Secret, replace: bool) -> Result<bool, String> {
    let r = with(|d| d.passwords.save(site, user, password, replace, now_unix())).unwrap_or(Ok(false));
    refresh(View::Passwords);
    r
}

pub fn never_ask(site: &str) -> Result<(), String> {
    let r = with(|d| d.passwords.never_ask(site)).unwrap_or(Ok(()));
    refresh(View::Passwords);
    r
}

/// What a new tab shows.
pub fn new_tab_page() -> String {
    with(|d| {
        let _ = d.bookmarks.refresh();
        newtab::page(
            d.bookmarks.list().iter().map(|b| (b.title.as_str(), b.url.as_str())),
            d.history.pages().filter(|_| d.keep).map(|p| (p.title.as_str(), p.url.as_str())),
            d.keep,
        )
    })
    .unwrap_or_default()
}

/// Ctrl+D: asks for a name and folder, or changes them when the page is bookmarked already.
pub fn bookmark_page(url: &str, title: &str) {
    if !bookmarks::can_keep(url) {
        notice(main_hwnd(), "There is no page here to bookmark.");
        return;
    }
    let found = with(|d| d.bookmarks.refresh().map(|_| d.bookmarks.list().iter().find(|b| b.url == url).cloned()));
    let old = match found {
        Some(Ok(b)) => b,
        Some(Err(e)) => return notice(main_hwnd(), &e),
        None => return,
    };
    let title = bookmarks::one_line(title);
    let new = Bookmark { title: if title.is_empty() { url.to_string() } else { title }, url: url.to_string(), folder: Vec::new(), added: now_unix() };
    edit(main_hwnd(), old.as_ref(), new);
}

/// Shows the box for `old`, or for `new` when there is no old one, and saves what comes back.
fn edit(owner: HWND, old: Option<&Bookmark>, new: Bookmark) {
    let start = old.unwrap_or(&new);
    let caption = if old.is_some() { "Change bookmark" } else { "Bookmark this page" };
    let folder = folder_text(&start.folder);
    let folders = with(|d| bookmarks::folders(d.bookmarks.list())).unwrap_or_default();
    let fields = [Field::text("&Name:", &start.title), Field { choices: Some(&folders), ..Field::text("&Folder:", &folder) }];
    let Some(answer) = ask(owner, caption, &start.url, &fields) else { return };
    let name = bookmarks::one_line(&answer[0]);
    // Left as it was, a folder name with a slash in it stays one name.
    let folder = if answer[1] == folder { start.folder.clone() } else { parse_folder(&answer[1]) };
    let changed = Bookmark { title: if name.is_empty() { start.url.clone() } else { name }, folder, ..start.clone() };
    let done = with(|d| {
        d.bookmarks.change(|list| match old.and_then(|o| list.iter().position(|b| b == o)) {
            Some(i) => list[i] = changed,
            None => list.push(changed),
        })
    });
    if let Some(Err(e)) = done {
        notice(owner, &e);
    }
    refresh(View::Bookmarks);
}

pub fn hwnds() -> [Option<HWND>; 3] {
    [View::Bookmarks, View::History, View::Passwords].map(|v| win(v).map(|w| w.hwnd))
}

pub fn close_all() {
    for h in hwnds().into_iter().flatten() {
        // SAFETY: live window; WM_DESTROY clears the state.
        unsafe { DestroyWindow(h) };
    }
}

// The windows.

/// Opens a window, or brings it to the front.
pub fn open(view: View, scale: f64) {
    if let Some(w) = win(view) {
        // SAFETY: live window.
        unsafe {
            ShowWindow(w.hwnd, SW_RESTORE);
            SetForegroundWindow(w.hwnd);
        }
        return;
    }
    let (class, title) = match view {
        View::Bookmarks => ("CrispBookmarks", "Bookmarks - Crisp"),
        View::History => ("CrispHistory", "History - Crisp"),
        View::Passwords => ("CrispPasswords", "Passwords - Crisp"),
    };
    // SAFETY: Win32 window creation with NUL-terminated strings; registering an existing class
    // again fails harmlessly.
    unsafe {
        let instance = GetModuleHandleW(std::ptr::null());
        let (class, title) = (wide(class), wide(title));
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
            lpszMenuName: std::ptr::null(),
            lpszClassName: class.as_ptr(),
            hIconSm: null_mut(),
        };
        RegisterClassExW(&wc);
        let px = |v: f64| (v * scale).round() as i32;
        let hwnd = CreateWindowExW(
            0,
            class.as_ptr(),
            title.as_ptr(),
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            px(780.0),
            px(460.0),
            null_mut(),
            null_mut(),
            instance,
            null_mut(),
        );
        if hwnd.is_null() {
            return;
        }
        let child = |class: &str, text: &str, style: u32, ex: u32, id: u16| -> HWND {
            let (cl, tx) = (wide(class), wide(text));
            CreateWindowExW(ex, cl.as_ptr(), tx.as_ptr(), WS_CHILD | WS_VISIBLE | style, 0, 0, 10, 10, hwnd, id as usize as HMENU, instance, null_mut())
        };
        let label = child("STATIC", "&Search:", SS_LEFT, 0, ID_LABEL);
        let search = child("EDIT", "", WS_TABSTOP | ES_AUTOHSCROLL, WS_EX_CLIENTEDGE, ID_SEARCH);
        let count = child("STATIC", "", SS_LEFT, 0, ID_COUNT);
        let list = child("SysListView32", "", WS_TABSTOP | LVS_REPORT | LVS_SHOWSELALWAYS | LVS_NOSORTHEADER | LVS_OWNERDATA, WS_EX_CLIENTEDGE, ID_LIST);
        let keep = match view {
            View::History => child("BUTTON", "&Keep history on this PC (90 days; never sent anywhere)", WS_TABSTOP | BS_AUTOCHECKBOX, 0, ID_KEEP),
            View::Passwords => child("BUTTON", "&Ask Windows who is there before showing a password", WS_TABSTOP | BS_AUTOCHECKBOX, 0, ID_ASK),
            View::Bookmarks => null_mut(),
        };
        let wanted: &[(u16, &str, f64)] = match view {
            View::Bookmarks => &[(ID_OPEN, "&Open", 72.0), (ID_EDIT, "&Change...", 80.0), (ID_DELETE, "&Delete", 72.0), (ID_IMPORT, "&Import...", 80.0), (ID_EXPORT, "&Export...", 80.0)],
            View::History => &[(ID_OPEN, "&Open", 72.0), (ID_DELETE, "&Delete", 72.0), (ID_CLEAR, "&Clear history...", 112.0)],
            View::Passwords => &[(ID_EDIT, "S&how or change...", 112.0), (ID_OPEN, "&Open site", 80.0), (ID_DELETE, "&Delete...", 72.0), (ID_IMPORT, "&Import...", 80.0), (ID_EXPORT, "&Export...", 80.0)],
        };
        let button = |&(id, text, width): &(u16, &str, f64)| (id, child("BUTTON", text, WS_TABSTOP | if id == ID_OPEN { BS_DEFPUSHBUTTON } else { BS_PUSHBUTTON }, 0, id), width);
        let buttons = wanted.iter().map(button).collect();
        let w = Win { view, hwnd, label, search, count, list, keep, buttons, font: ui_font(11.0 * scale, 400), scale };
        SendMessageW(list, LVM_SETEXTENDEDLISTVIEWSTYLE, 0, (LVS_EX_FULLROWSELECT | LVS_EX_LABELTIP) as isize);
        let columns = match view {
            View::Bookmarks => [("Name", 270.0), ("Address", 280.0), ("Folder", 175.0)],
            View::History => [("Title", 270.0), ("Address", 325.0), ("Last visit", 130.0)],
            View::Passwords => [("Site", 325.0), ("User name", 270.0), ("Saved", 130.0)],
        };
        for (i, (name, width)) in columns.into_iter().enumerate() {
            let text = wide(name);
            let col = LVCOLUMNW {
                mask: LVCF_FMT | LVCF_WIDTH | LVCF_TEXT | LVCF_SUBITEM,
                fmt: LVCFMT_LEFT,
                cx: px(width),
                pszText: text.as_ptr(),
                cchTextMax: 0,
                iSubItem: i as i32,
                iImage: 0,
                iOrder: 0,
                cxMin: 0,
                cxDefault: 0,
                cxIdeal: 0,
            };
            SendMessageW(list, LVM_INSERTCOLUMNW, i, &col as *const _ as isize);
        }
        if !keep.is_null() {
            let on = with(|d| if view == View::Passwords { !d.show_without_asking } else { d.keep }).unwrap_or(true);
            SendMessageW(keep, BM_SETCHECK, on as usize, 0);
        }
        set_fonts(&w);
        frame::install(hwnd);
        WINS.with(|s| s.borrow_mut().push(w));
        layout(view);
        refresh(view);
        ShowWindow(hwnd, SW_SHOW);
        SetFocus(search);
    }
    if view == View::Bookmarks
        && let Some(Err(e)) = with(|d| d.bookmarks.refresh())
    {
        notice(win(view).map_or(main_hwnd(), |w| w.hwnd), &e);
    }
    if view == View::Passwords
        && let Err(e) = read_passwords()
    {
        notice(win(view).map_or(main_hwnd(), |w| w.hwnd), &e);
    }
}

fn set_fonts(w: &Win) {
    for h in [w.label, w.search, w.count, w.list, w.keep].into_iter().chain(w.buttons.iter().map(|b| b.1)).filter(|h| !h.is_null()) {
        // SAFETY: live children; WM_SETFONT takes the font handle.
        unsafe { SendMessageW(h, WM_SETFONT, w.font as usize, 1) };
    }
}

fn layout(view: View) {
    let Some(w) = win(view) else { return };
    let px = |v: f64| (v * w.scale).round() as i32;
    let rc = frame::client(w.hwnd);
    // SAFETY: live window and children.
    unsafe {
        let (pad, gap, bh, row) = (px(8.0), px(6.0), px(24.0), px(22.0));
        let width = (rc.right - 2 * pad).max(0);
        let first = rc.top + pad;
        MoveWindow(w.label, pad, first + px(4.0), px(46.0), row - px(4.0), 1);
        MoveWindow(w.search, pad + px(50.0), first, px(260.0).min(width), row, 1);
        MoveWindow(w.count, pad + px(50.0) + px(260.0) + pad, first + px(4.0), px(200.0), row - px(4.0), 1);
        let by = rc.bottom - pad - bh;
        let mut bottom = by - pad;
        if !w.keep.is_null() {
            bottom -= px(18.0);
            MoveWindow(w.keep, pad, bottom, width, px(18.0), 1);
            bottom -= gap;
        }
        let top = first + row + gap;
        MoveWindow(w.list, pad, top, width, (bottom - top).max(0), 1);
        let mut x = pad;
        for (_, h, wide) in &w.buttons {
            MoveWindow(*h, x, by, px(*wide), bh, 1);
            x += px(*wide) + gap;
        }
    }
}

/// The rows that contain every word searched for.
fn rows(view: View, search: &str) -> Vec<Row> {
    let search = search.to_lowercase();
    let words: Vec<&str> = search.split_whitespace().collect();
    let fits = |texts: &[&str]| words.is_empty() || { let all = texts.join(" ").to_lowercase(); words.iter().all(|w| all.contains(w)) };
    with(|d| match view {
        View::Bookmarks => {
            let row = |b: &Bookmark| Row { cells: [b.title.clone(), b.url.clone(), folder_text(&b.folder)], url: b.url.clone(), bookmark: Some(b.clone()), login: None };
            d.bookmarks.list().iter().filter(|b| fits(&[&b.title, &b.url, &b.folder.join(" ")])).map(row).collect()
        }
        View::History => {
            let offset = local_offset();
            let row = |p: &history::Page| Row { cells: [p.title.clone(), p.url.clone(), date_text(p.last.saturating_add_signed(offset))], url: p.url.clone(), bookmark: None, login: None };
            d.history.pages().filter(|p| fits(&[&p.title, &p.url])).map(row).collect()
        }
        View::Passwords => {
            let offset = local_offset();
            let row = |site: &String, user: Option<&String>, saved| Row {
                cells: [passwords::shown(site).to_string(), user.cloned().unwrap_or_default(), saved],
                url: format!("{site}/"),
                bookmark: None,
                login: Some((site.clone(), user.cloned())),
            };
            let mut out: Vec<Row> = d.passwords.logins().iter().map(|l| row(&l.site, Some(&l.user), date_text(l.changed.saturating_add_signed(offset)))).collect();
            out.extend(d.passwords.never().iter().map(|s| row(s, None, "Never asks".to_string())));
            out.retain(|r| fits(&[&r.cells[0], &r.cells[1]]));
            out.sort_by(|a, b| a.cells.cmp(&b.cells));
            out
        }
    })
    .unwrap_or_default()
}

/// Shows what the window lists now, if it is open. What was selected stays selected.
fn refresh(view: View) {
    let Some(w) = win(view) else { return };
    if view == View::Bookmarks {
        let _ = with(|d| d.bookmarks.refresh());
    }
    let selected = selection(&w);
    let rows = rows(view, &window_text(w.search));
    let n = rows.len();
    let again: Vec<usize> = if selected.is_empty() { Vec::new() } else { (0..n).filter(|&i| selected.iter().any(|s| s.url == rows[i].url && s.bookmark == rows[i].bookmark && s.login == rows[i].login)).collect() };
    ROWS.with(|r| r.borrow_mut()[view as usize] = rows);
    select(w.list, usize::MAX, false);
    // SAFETY: live list; it asks for the texts as it draws them.
    unsafe {
        SendMessageW(w.list, LVM_SETITEMCOUNT, n, LVSICF_NOSCROLL);
        for i in again {
            select(w.list, i, true);
        }
        InvalidateRect(w.list, std::ptr::null(), 1);
    }
    theme::empty_text(w.list, empty_text(view, !window_text(w.search).trim().is_empty(), with(|d| d.keep).unwrap_or(true)));
    set_text(w.count, &match (n, view) {
        (1, View::Bookmarks) => "1 bookmark".to_string(),
        (n, View::Bookmarks) => format!("{n} bookmarks"),
        (1, View::History) => "1 page".to_string(),
        (n, View::History) => format!("{n} pages"),
        (1, View::Passwords) => "1 entry".to_string(),
        (n, View::Passwords) => format!("{n} entries"),
    });
    update_buttons(&w);
}

/// What the list says while it has no rows.
fn empty_text(view: View, searching: bool, keep: bool) -> &'static str {
    match view {
        _ if searching => "Nothing matches the search.",
        View::Bookmarks => "No bookmarks yet. Press Ctrl+D on a page to bookmark it, or use Import to bring them from another browser.",
        View::Passwords => "No passwords yet. Crisp offers to save one after you sign in to a site, or use Import to bring them from another browser.",
        View::History if keep => "No pages yet. Pages you visit appear here.",
        View::History => "History is off. Turn it on below to keep the pages you visit.",
    }
}

/// Selects or deselects a row; usize::MAX means all of them.
fn select(list: HWND, row: usize, on: bool) {
    let item = LVITEMW {
        mask: 0,
        iItem: 0,
        iSubItem: 0,
        state: if on { LVIS_SELECTED } else { 0 },
        stateMask: LVIS_SELECTED,
        pszText: std::ptr::null(),
        cchTextMax: 0,
        iImage: 0,
        lParam: 0,
        iIndent: 0,
        iGroupId: 0,
        cColumns: 0,
        puColumns: null_mut(),
        piColFmt: null_mut(),
        iGroup: 0,
    };
    // SAFETY: item outlives the synchronous message to a live list.
    unsafe { SendMessageW(list, LVM_SETITEMSTATE, row, &item as *const _ as isize) };
}

fn selection(w: &Win) -> Vec<Row> {
    let mut out = Vec::new();
    let mut at = usize::MAX;
    loop {
        // SAFETY: live list view. usize::MAX is -1: start before the first row.
        let next = unsafe { SendMessageW(w.list, LVM_GETNEXTITEM, at, LVNI_SELECTED) };
        let Ok(i) = usize::try_from(next) else { return out };
        out.extend(ROWS.with(|r| r.borrow()[w.view as usize].get(i).cloned()));
        at = i;
    }
}

fn update_buttons(w: &Win) {
    let picked = selection(w);
    let chosen = picked.len();
    let never = picked.iter().any(|r| matches!(r.login, Some((_, None))));
    let any = ROWS.with(|r| !r.borrow()[w.view as usize].is_empty());
    let export = with(|d| if w.view == View::Passwords { !d.passwords.logins().is_empty() } else { !d.bookmarks.list().is_empty() }) == Some(true);
    for &(id, h, _) in &w.buttons {
        let on = match id {
            ID_OPEN => any,
            ID_EDIT => chosen == 1 && !never,
            ID_DELETE => chosen > 0,
            ID_EXPORT => export,
            ID_CLEAR => with(|d| d.history.pages().next().is_some()) == Some(true),
            _ => true,
        };
        // SAFETY: live button.
        unsafe { EnableWindow(h, on as i32) };
    }
}

/// Opens the selected pages, or the first one when none is selected (Enter in the search box).
fn open_selected(w: &Win) {
    let mut chosen = selection(w);
    if chosen.is_empty() {
        chosen.extend(ROWS.with(|r| r.borrow()[w.view as usize].first().cloned()));
    }
    for r in chosen.iter().take(MAX_OPEN) {
        if bookmarks::can_keep(&r.url) {
            browser::open_page(&r.url);
        } else {
            notice(w.hwnd, &format!("Crisp cannot open this address:\n{}", r.url.chars().take(200).collect::<String>()));
        }
    }
}

fn delete_selected(w: &Win) {
    let chosen = selection(w);
    if chosen.is_empty() {
        return;
    }
    if w.view == View::History {
        let urls: Vec<String> = chosen.into_iter().map(|r| r.url).collect();
        with(|d| d.history.remove(&urls));
        save();
    } else if w.view == View::Passwords {
        let (logins, never): (Vec<_>, Vec<_>) = chosen.into_iter().filter_map(|r| r.login).partition(|l| l.1.is_some());
        let logins: Vec<(String, String)> = logins.into_iter().map(|(s, u)| (s, u.unwrap_or_default())).collect();
        let never: Vec<String> = never.into_iter().map(|(s, _)| s).collect();
        let what = match logins.as_slice() {
            // Only sites that are asked about again: nothing is lost.
            [] => String::new(),
            [(site, user)] if user.is_empty() => format!("Delete the password for {}?", passwords::shown(site)),
            [(site, user)] => format!("Delete the password of {user} for {}?", passwords::shown(site)),
            _ => format!("Delete {} passwords?", logins.len()),
        };
        if !what.is_empty() && !ask::confirm(w.hwnd, &format!("{what} This cannot be undone."), "Delete", "Cancel") {
            return;
        }
        if let Some(Err(e)) = with(|d| d.passwords.delete(&logins, &never)) {
            notice(w.hwnd, &e);
        }
    } else {
        let gone: Vec<Bookmark> = chosen.into_iter().filter_map(|r| r.bookmark).collect();
        let what = match gone.as_slice() {
            [b] => format!("Delete the bookmark \"{}\"?", b.title),
            _ => format!("Delete {} bookmarks?", gone.len()),
        };
        if !ask::confirm(w.hwnd, &format!("{what} This cannot be undone."), "Delete", "Cancel") {
            return;
        }
        if let Some(Err(e)) = with(|d| d.bookmarks.change(|list| list.retain(|b| !gone.contains(b)))) {
            notice(w.hwnd, &e);
        }
    }
    browser::new_tab_pages_changed();
    // Nothing that is gone can stay selected.
    select(w.list, usize::MAX, false);
    refresh(w.view);
}

/// Whether Windows says that it is the user, asking them now.
fn is_user(w: &Win, why: &str) -> bool {
    match verify::ask(w.hwnd, why) {
        Answer::Yes => return true,
        Answer::No => {}
        Answer::Failed(what) => notice(w.hwnd, &what),
    }
    false
}

fn still_there(verified: Option<Instant>, now: Instant) -> bool {
    verified.is_some_and(|t| now.duration_since(t) < STILL_THERE)
}

/// Whether a password may be shown now. Asks unless the user turned that off or was asked just before.
fn may_show(w: &Win) -> bool {
    if with(|d| d.show_without_asking || still_there(d.verified, Instant::now())) == Some(true) {
        return true;
    }
    let yes = is_user(w, "Crisp shows a saved password only to you. Please sign in as you do in Windows.");
    if yes && win(View::Passwords).is_some() {
        with(|d| d.verified = Some(Instant::now()));
    }
    yes
}

/// The tick box. Turning the question off asks one last time.
fn set_ask(w: &Win) {
    // SAFETY: live checkbox.
    let on = unsafe { SendMessageW(w.keep, BM_GETCHECK, 0, 0) } == 1;
    let saved = if on || is_user(w, "From now on Crisp would show saved passwords to anyone at this PC. Please sign in as you do in Windows to allow that.") {
        with(|d| {
            let mut s = settings::load(&d.profile);
            s.show_without_asking = !on;
            settings::save(&d.profile, &s)?;
            (d.show_without_asking, d.verified) = (!on, None);
            Ok(())
        })
        .unwrap_or(Ok(()))
    } else {
        Ok(())
    };
    if let Err(e) = saved {
        let e: std::io::Error = e;
        notice(w.hwnd, &format!("The choice could not be saved: {e}"));
    }
    if let Some(w) = win(View::Passwords) {
        // SAFETY: live checkbox; it shows what holds now.
        unsafe { SendMessageW(w.keep, BM_SETCHECK, with(|d| !d.show_without_asking).unwrap_or(true) as usize, 0) };
    }
}

/// Shows a saved login, and saves what is changed in the box.
fn edit_login(w: &Win, site: &str, user: &str) {
    if !may_show(w) {
        return;
    }
    let Some(old) = password(site, user) else {
        return notice(w.hwnd, "Windows cannot open this password at the moment. It was left as it is.");
    };
    let fields = [Field::text("&Name:", user), Field::text("&Password:", old.text())];
    let Some(answer) = ask(w.hwnd, "Saved password", &format!("{}\n\nAnyone who can see your screen can read this. OK saves what you change.", passwords::shown(site)), &fields) else { return };
    let mut answer = answer.into_iter();
    let (name, new) = (answer.next().unwrap_or_default().trim().to_string(), Secret::new(answer.next().unwrap_or_default()));
    if name == user && new.text() == old.text() {
        return;
    }
    // The new one is safe before the old one goes.
    let done = match save_password(site, &name, &new, name == user) {
        Ok(false) => Err(format!("There is a password for {name} already. Nothing was changed.")),
        Ok(true) if name != user => with(|d| d.passwords.delete(&[(site.to_string(), user.to_string())], &[])).unwrap_or(Ok(())),
        r => r.map(|_| ()),
    };
    if let Err(e) = done {
        notice(w.hwnd, &e);
    }
    refresh(View::Passwords);
}

fn import(w: &Win) {
    let Some(path) = filedialog::open(w.hwnd, "Import a bookmarks file from another browser", &[HTML, ALL_FILES], false).pop() else { return };
    let size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
    let data = if size > MAX_IMPORT { Err(std::io::Error::other("it is too large")) } else { std::fs::read(&path) };
    let found = match data {
        Ok(d) => bookmarks::parse(&String::from_utf8_lossy(&d)),
        Err(e) => return notice(w.hwnd, &format!("The file could not be read: {e}")),
    };
    if found.is_empty() {
        notice(w.hwnd, "There are no bookmarks in this file. Other browsers make the right kind with \"Export bookmarks\" in their bookmark manager.");
        return;
    }
    match with(|d| d.bookmarks.change(|list| bookmarks::import(list, found))) {
        Some(Ok(n)) => {
            refresh(w.view);
            notice(w.hwnd, &import_text(&n));
        }
        Some(Err(e)) => notice(w.hwnd, &e),
        None => {}
    }
}

fn import_text(n: &bookmarks::Imported) -> String {
    let mut text = match n.added {
        1 => "1 bookmark was added.".to_string(),
        a => format!("{a} bookmarks were added."),
    };
    if n.known > 0 {
        text.push_str(&format!(" {} already there.", if n.known == 1 { "1 was".to_string() } else { format!("{} were", n.known) }));
    }
    if n.skipped > 0 {
        text.push_str(&format!(" {} left out because Crisp cannot open {}.", if n.skipped == 1 { "1 was".to_string() } else { format!("{} were", n.skipped) }, if n.skipped == 1 { "it" } else { "them" }));
    }
    text
}

fn import_passwords(w: &Win) {
    let Some(path) = filedialog::open(w.hwnd, "Import a passwords file from another browser or password manager", &[CSV, ALL_FILES], false).pop() else { return };
    let stamp = || std::fs::metadata(&path).ok().and_then(|m| Some((m.len(), m.modified().ok()?)));
    let before = stamp();
    let mut data = match before {
        Some((size, _)) if size > MAX_PASSWORDS_FILE => Err(std::io::Error::other("it is too large")),
        _ => std::fs::read(&path),
    };
    let found = match &data {
        Ok(d) => csv::read(d),
        Err(e) => Err(format!("The file could not be read: {e}")),
    };
    if let Ok(d) = &mut data {
        store::wipe(d);
    }
    let found = match found {
        Ok(f) => f,
        Err(e) => return notice(w.hwnd, &e),
    };
    let left = left_out(&found);
    if found.entries.is_empty() {
        return notice(w.hwnd, format!("There is no password in this file that Crisp can use. {left}").trim_end());
    }
    if let Err(e) = read_passwords() {
        return notice(w.hwnd, &e);
    }
    let compared = with(|d| d.passwords.compare(&found.entries)).unwrap_or_default();
    let replace = compared.different > 0 && ask::confirm(w.hwnd, &different_text(compared.different), "Use the file's", "Keep mine");
    let done = with(|d| d.passwords.import(&found.entries, replace, now_unix())).unwrap_or_else(|| Ok(Default::default()));
    refresh(View::Passwords);
    // Whether the file has something that Crisp does not have now.
    let mut only_there = !left.is_empty();
    let text = match done {
        Ok(n) => {
            only_there |= n.different > 0 && !replace;
            format!("{} {left}", imported_text(n, replace))
        }
        Err(e) => return notice(w.hwnd, &e),
    };
    let question = format!(
        "{}\n\nEveryone who gets hold of the file can read the passwords in it. Delete it now? This cannot be undone.{}\n\n{}",
        text.trim_end(),
        if !only_there { "" } else { " Look first whether you still need what is only in the file." },
        path.display()
    );
    if !ask::confirm(w.hwnd, &question, "Delete the file", "Keep the file") {
        return;
    }
    if before.is_none() || stamp() != before {
        return notice(w.hwnd, "The file has changed since Crisp read it, so it was not deleted.");
    }
    if let Err(e) = std::fs::remove_file(&path) {
        notice(w.hwnd, &format!("The file could not be deleted: {e}"));
    }
}

/// "1 password was" or "3 passwords were".
fn were(n: usize, what: &str) -> String {
    format!("{n} {what}{}", if n == 1 { " was" } else { "s were" })
}

fn different_text(n: usize) -> String {
    let (what, those) = if n == 1 { ("1 login in the file is", "that one") } else { (&*format!("{n} logins in the file are"), "those") };
    format!("{what} in Crisp already, with another password. Which password should Crisp keep for {those}?")
}

fn imported_text(n: passwords::Compared, replaced: bool) -> String {
    let mut text = format!("{} added.", were(n.new, "password"));
    if n.same > 0 {
        text += &format!(" {} there already.", were(n.same, "password"));
    }
    if n.different > 0 {
        text += &if replaced { format!(" {} replaced.", were(n.different, "password")) } else { format!(" For {} Crisp kept the password it had.", if n.different == 1 { "1 login".to_string() } else { format!("{} logins", n.different) }) };
    }
    text
}

/// What of a passwords file is not in Crisp afterwards; empty when nothing is missing.
fn left_out(f: &csv::Found) -> String {
    let reasons = [(f.apps, "for apps"), (f.insecure, "for sites without encryption (http)"), (f.unusable, "without a site or a password that Crisp can use"), (f.twice, "for a site and name that the file has twice")];
    let list: Vec<String> = reasons.iter().filter(|r| r.0 > 0).map(|(n, why)| format!("{n} {why}")).collect();
    let mut text = if list.is_empty() { String::new() } else { format!("Left out: {}.", list.join(", ")) };
    if f.extras > 0 {
        text += &format!("{}Notes and one-time codes stay in the file: Crisp has no place for them ({} with one).", if text.is_empty() { "" } else { " " }, if f.extras == 1 { "1 line".to_string() } else { format!("{} lines", f.extras) });
    }
    text
}

fn export_passwords(w: &Win) {
    if !is_user(w, "Crisp is about to write all saved passwords into a file. Please sign in as you do in Windows.") {
        return;
    }
    let warning = "The file will hold all your passwords as plain text. Everyone who can open it can read them, and so can programs and cloud folders that see it. Delete it as soon as you no longer need it.";
    if !ask::confirm(w.hwnd, warning, "Choose a place", "Cancel") {
        return;
    }
    let Some(mut path) = filedialog::save(w.hwnd, "Export passwords", &[CSV, ALL_FILES], None, "passwords.csv") else { return };
    if path.extension().is_none() {
        path.set_extension("csv");
        if path.exists() {
            return notice(w.hwnd, &format!("{} exists already. Nothing was written.", path.display()));
        }
    }
    if let Err(e) = read_passwords() {
        return notice(w.hwnd, &e);
    }
    let Some(text) = with(|d| csv::render(d.passwords.logins())).flatten() else {
        return notice(w.hwnd, "Windows cannot open all of the saved passwords at the moment. Nothing was written.");
    };
    if let Err(e) = store::write_or_nothing(&path, text.text().as_bytes()) {
        notice(w.hwnd, &format!("The passwords could not be exported: {e}"));
    }
}

fn export(w: &Win) {
    let Some(mut path) = filedialog::save(w.hwnd, "Export bookmarks", &[HTML, ALL_FILES], None, "bookmarks.html") else { return };
    if path.extension().is_none() {
        // Windows asked about the name as typed, so a file under the longer one is not replaced.
        path.set_extension("html");
        if path.exists() {
            return notice(w.hwnd, &format!("{} exists already. Nothing was written.", path.display()));
        }
    }
    let text = with(|d| bookmarks::render(d.bookmarks.list())).unwrap_or_default();
    if let Err(e) = store::write(&path, text.as_bytes()) {
        notice(w.hwnd, &format!("The bookmarks could not be exported: {e}"));
    }
}

fn clear(w: &Win) {
    let text = "Delete the whole history? This cannot be undone. Crisp also forgets the tabs you closed.\n\nCookies and what sites keep on this PC are not touched, so you stay signed in. To delete those, choose Delete browsing data in the Menu.";
    if !ask::confirm(w.hwnd, text, "Delete history", "Cancel") {
        return;
    }
    if let Err(e) = clear_history().and(browser::forget_closed_tabs()) {
        notice(w.hwnd, &format!("The history file could not be deleted: {e}"));
    }
    browser::new_tab_pages_changed();
}

fn set_keep(w: &Win) {
    // SAFETY: live checkbox.
    let keep = unsafe { SendMessageW(w.keep, BM_GETCHECK, 0, 0) } == 1;
    let saved = with(|d| {
        d.keep = keep;
        let mut s = settings::load(&d.profile);
        s.no_history = !keep;
        settings::save(&d.profile, &s)
    });
    if let Some(Err(e)) = saved {
        notice(w.hwnd, &format!("The choice could not be saved: {e}"));
    }
    browser::save_tabs();
    browser::new_tab_pages_changed();
    refresh(w.view);
}

/// Copies a row's text into the list's buffer.
fn give_text(view: View, item: &mut LVITEMW) {
    if item.mask & LVIF_TEXT == 0 || item.pszText.is_null() || item.cchTextMax <= 0 {
        return;
    }
    let text = ROWS.with(|r| r.borrow()[view as usize].get(item.iItem as usize).and_then(|r| r.cells.get(item.iSubItem as usize)).map(wide)).unwrap_or_else(|| vec![0]);
    let n = (text.len() - 1).min(item.cchTextMax as usize - 1);
    // SAFETY: the list gives a writable buffer of cchTextMax characters; n and the NUL fit in it.
    unsafe {
        let to = item.pszText.cast_mut();
        std::ptr::copy_nonoverlapping(text.as_ptr(), to, n);
        *to.add(n) = 0;
    }
}

unsafe extern "system" fn wndproc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if let Some(r) = frame::handle(h, msg, wp, lp) {
        return r;
    }
    let Some(w) = win_of(h) else {
        // SAFETY: the window is being created or is gone.
        return unsafe { DefWindowProcW(h, msg, wp, lp) };
    };
    match msg {
        WM_SIZE => layout(w.view),
        WM_COMMAND if wp as u16 == ID_SEARCH && (wp >> 16) as u16 == EN_CHANGE => refresh(w.view),
        WM_COMMAND if (wp >> 16) as u16 == BN_CLICKED => match wp as u16 {
            ID_OPEN => open_selected(&w),
            ID_EDIT => {
                match selection(&w).as_slice() {
                    [Row { bookmark: Some(b), .. }] => edit(h, Some(b), b.clone()),
                    [Row { login: Some((site, Some(user))), .. }] => edit_login(&w, site, user),
                    _ => {}
                }
            }
            ID_DELETE => delete_selected(&w),
            ID_IMPORT if w.view == View::Passwords => import_passwords(&w),
            ID_EXPORT if w.view == View::Passwords => export_passwords(&w),
            ID_IMPORT => import(&w),
            ID_EXPORT => export(&w),
            ID_ASK => set_ask(&w),
            ID_CLEAR => clear(&w),
            ID_KEEP => set_keep(&w),
            id if id as i32 == IDCANCEL => {
                // SAFETY: live window; WM_DESTROY clears the state.
                unsafe { DestroyWindow(h) };
            }
            _ => {}
        },
        WM_NOTIFY => {
            // SAFETY: WM_NOTIFY's lParam points at an NMHDR, which starts the larger struct that
            // the code in it stands for.
            unsafe {
                let hdr = &*(lp as *const NMHDR);
                if hdr.idFrom == ID_LIST as usize {
                    match hdr.code {
                        LVN_GETDISPINFOW => give_text(w.view, &mut (*(lp as *mut NMLVDISPINFOW)).item),
                        LVN_ITEMCHANGED | LVN_ODSTATECHANGED => update_buttons(&w),
                        NM_DBLCLK if !selection(&w).is_empty() => open_selected(&w),
                        LVN_KEYDOWN if (*(lp as *const NMLVKEYDOWN)).wVKey == VK_DELETE => delete_selected(&w),
                        _ => {}
                    }
                }
            }
        }
        WM_DPICHANGED => {
            let scale = theme::scale(wp as u32 & 0xFFFF);
            let new = WINS.with(|s| {
                let mut s = s.borrow_mut();
                let w = s.iter_mut().find(|w| w.hwnd == h)?;
                w.scale = scale;
                w.font = ui_font(11.0 * scale, 400);
                Some(w.clone())
            });
            if let Some(new) = new {
                set_fonts(&new);
            }
            // SAFETY: lParam points at the suggested rectangle; the old font is out of use.
            unsafe {
                let r = *(lp as *const RECT);
                SetWindowPos(h, null_mut(), r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
                DeleteObject(w.font);
            }
            layout(w.view);
        }
        WM_DESTROY => {
            WINS.with(|s| s.borrow_mut().retain(|w| w.hwnd != h));
            if w.view == View::Passwords {
                with(|d| d.verified = None);
            }
            ROWS.with(|r| r.borrow_mut()[w.view as usize] = Vec::new());
            // SAFETY: the window that used the font is going.
            unsafe { DeleteObject(w.font) };
        }
        // SAFETY: default handling for everything else, WM_CLOSE included.
        _ => return unsafe { DefWindowProcW(h, msg, wp, lp) },
    }
    0
}

/// "2026-12-20 14:05" for seconds since 1970, already moved to local time.
fn date_text(unix: u64) -> String {
    let (days, secs) = ((unix / 86_400) as i64, unix % 86_400);
    // Howard Hinnant's days-to-date, for years counted from March.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (d, m) = (doy - (153 * mp + 2) / 5 + 1, if mp < 10 { mp + 3 } else { mp - 9 });
    let y = yoe + era * 400 + (m <= 2) as i64;
    format!("{y:04}-{m:02}-{d:02} {:02}:{:02}", secs / 3_600, secs % 3_600 / 60)
}

/// Seconds that local time is ahead of UTC today.
fn local_offset() -> i64 {
    let (mut utc, mut local) = (0u64, 0u64);
    // SAFETY: plain queries into two FILETIMEs (two 32-bit halves, low first, like a u64).
    unsafe {
        GetSystemTimeAsFileTime(&mut utc);
        FileTimeToLocalFileTime(&utc, &mut local);
    }
    (local as i64 - utc as i64) / 10_000_000
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates() {
        assert_eq!(date_text(0), "1970-01-01 00:00");
        assert_eq!(date_text(951_782_400), "2000-02-29 00:00");
        assert_eq!(date_text(1_766_239_559), "2025-12-20 14:05");
        assert_eq!(date_text(1_735_689_599), "2024-12-31 23:59");
        assert!(local_offset().abs() <= 14 * 3_600 && local_offset() % 900 == 0);
    }

    #[test]
    fn hosts_the_user_dealt_with_before() {
        let profile = std::env::temp_dir().join(format!("crisp-knows-{}", std::process::id()));
        std::fs::create_dir_all(store::dir(&profile)).unwrap();
        start(&profile);
        let now = now_unix();
        with(|d| {
            d.history.visit("https://club.test/news", "", now - 2 * 86_400, None);
            d.history.visit("https://daily.test/", "", now - 86_400, None);
            d.history.visit("https://today.test/", "", now - 60, None);
            d.bookmarks.change(|l| l.push(Bookmark { url: "https://marked.test/a".into(), ..Default::default() })).unwrap();
            d.passwords.save("https://bank.test", "ann", &Secret::new("bankpass1".into()), false, now).unwrap();
        });
        // Coming back to the same page makes its last visit a new one.
        visited("https://daily.test/", "", None);
        now_known("told.test").unwrap();
        for known in ["club.test", "daily.test", "marked.test", "bank.test", "told.test"] {
            assert!(knows(known), "{known}");
        }
        for not in ["today.test", "login.club.test", "test", ""] {
            assert!(!knows(not), "{not}");
        }
        assert_eq!(used_elsewhere("evil.test", "bankpass1").as_deref(), Some("https://bank.test"));
        assert_eq!(used_elsewhere("bank.test", "bankpass1"), None, "the site it belongs to");
        assert_eq!(used_elsewhere("evil.test", "bankpass"), None);
        std::fs::remove_dir_all(&profile).unwrap();
    }

    #[test]
    fn asks_again_after_a_minute() {
        let t = Instant::now();
        assert!(!still_there(None, t));
        assert!(still_there(Some(t), t) && still_there(Some(t), t + Duration::from_millis(59_999)));
        assert!(!still_there(Some(t), t + Duration::from_secs(60)));
    }

    #[test]
    fn what_a_passwords_import_says() {
        let n = |new, same, different| passwords::Compared { new, same, different };
        assert_eq!(imported_text(n(1, 0, 0), false), "1 password was added.");
        assert_eq!(imported_text(n(12, 1, 2), true), "12 passwords were added. 1 password was there already. 2 passwords were replaced.");
        assert_eq!(imported_text(n(0, 3, 1), false), "0 passwords were added. 3 passwords were there already. For 1 login Crisp kept the password it had.");
        assert_eq!(left_out(&csv::Found::default()), "");
        assert_eq!(left_out(&csv::Found { apps: 2, unusable: 1, extras: 1, ..Default::default() }), "Left out: 2 for apps, 1 without a site or a password that Crisp can use. Notes and one-time codes stay in the file: Crisp has no place for them (1 line with one).");
        assert!(different_text(1).starts_with("1 login in the file is in Crisp") && different_text(2).starts_with("2 logins in the file are in"));
    }

    #[test]
    fn what_an_import_says() {
        let t = |added, known, skipped| import_text(&bookmarks::Imported { added, known, skipped });
        assert_eq!(t(1, 0, 0), "1 bookmark was added.");
        assert_eq!(t(12, 1, 2), "12 bookmarks were added. 1 was already there. 2 were left out because Crisp cannot open them.");
    }
}
