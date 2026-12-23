//! Downloads: where a file goes, writing it safely, and the Downloads window.
//!
//! The site decides the bytes and suggests the name; everything else is decided here. Crisp asks
//! where to save (or uses the folder set in the Downloads window), creates `<name>.crisp-part`
//! there, marks it as coming from the internet before any data arrives, and gives it its real
//! name once it is complete. WebKit's sandboxed network process only gets a handle that can write
//! to that one file (patch 0028). Nothing is ever opened by itself, and the list is not kept.

use crate::ask::{confirm, notice};
use crate::browser::{self, main_hwnd, wk};
use crate::dashboard::update_list;
use crate::filedialog::{self, ALL_FILES, com_ready};
use crate::filename;
use crate::security;
use crate::settings;
use crate::webkit::{DownloadClientV0, Ref, download};
use crate::win32::*;
use crate::{frame, theme};
use std::cell::RefCell;
use std::ffi::c_void;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::ptr::null_mut;
use std::time::{Duration, Instant};

/// Posted to the main window when a download starts or ends.
pub const WM_DOWNLOADS: u32 = WM_APP + 10;
/// How long the status bar keeps saying how the last download ended.
const NOTE_SECONDS: u64 = 10;
/// Without asking, a page gets one file per click: a second one this soon after is asked about.
const SILENT_GAP: Duration = Duration::from_secs(2);
/// ZoneId 3 is "Internet": Windows then warns before running the file. The address is left out.
const MARK: &str = "[ZoneTransfer]\r\nZoneId=3\r\nHostUrl=about:internet\r\n";

const ID_LIST: u16 = 310;
const ID_STOP: u16 = 311;
const ID_SHOW: u16 = 312;
const ID_CLEAR: u16 = 313;
const ID_SILENT: u16 = 314;

#[derive(Clone, Debug, PartialEq)]
enum State {
    /// Not saved anywhere yet; not shown in the list.
    Asking,
    Running,
    Saved,
    Stopped,
    Failed(String),
}

struct Item {
    id: usize,
    /// WebKit's download (+1), null once it is over.
    download: Ref,
    tab: usize,
    /// The user clicked for it, as opposed to the page starting it.
    clicked: bool,
    part: PathBuf,
    target: PathBuf,
    /// The user agreed in the save dialog to replace the file at `target`.
    replace: bool,
    bytes: u64,
    expected: u64,
    state: State,
}

#[derive(Default)]
struct Downloads {
    items: Vec<Item>,
    next_id: usize,
    asking: bool,
    last_silent: Option<Instant>,
    /// When the last one ended and what to say about it.
    note: Option<(Instant, String)>,
}

thread_local! {
    static DL: RefCell<Downloads> = RefCell::new(Downloads::default());
    static WIN: RefCell<Option<Win>> = const { RefCell::new(None) };
}

fn with<R>(f: impl FnOnce(&mut Downloads) -> R) -> R {
    DL.with(|d| f(&mut d.borrow_mut()))
}

fn with_item<R>(id: usize, f: impl FnOnce(&mut Item) -> R) -> Option<R> {
    with(|d| d.items.iter_mut().find(|i| i.id == id).map(f))
}

fn notify() {
    // SAFETY: posting to our own window.
    unsafe { PostMessageW(main_hwnd(), WM_DOWNLOADS, 0, 0) };
}

// WebKit's side.

/// Takes over a download WebKit started for `tab`.
pub fn adopt(dl: Ref, tab: usize, clicked: bool) {
    let wk = wk();
    let id = with(|d| {
        d.next_id += 1;
        d.items.push(Item {
            id: d.next_id,
            download: dl,
            tab,
            clicked,
            part: PathBuf::new(),
            target: PathBuf::new(),
            replace: false,
            bytes: 0,
            expected: 0,
            state: State::Asking,
        });
        d.next_id
    });
    let mut client = DownloadClientV0 { version: 0, client_info: id as *const c_void, slots: [std::ptr::null(); 6] };
    #[cfg(feature = "automation")]
    {
        client.slots[download::AUTHENTICATION_CHALLENGE] = crate::automation::challenge_callback();
    }
    client.slots[download::DECIDE_DESTINATION] = on_decide as *const c_void;
    client.slots[download::DID_WRITE_DATA] = on_data as *const c_void;
    client.slots[download::DID_FINISH] = on_finish as *const c_void;
    client.slots[download::DID_FAIL] = on_fail as *const c_void;
    // SAFETY: dl is live and kept (+1) until it is over; the client struct matches WebKit's
    // layout (tested in webkit.rs) and is copied.
    unsafe {
        (wk.WKRetain)(dl);
        (wk.WKDownloadSetClient)(dl, &client as *const _ as *const c_void);
    }
}

/// The addresses a download came through, redirects included.
fn chain(dl: Ref) -> Vec<String> {
    let wk = wk();
    // SAFETY: dl is live; the array is ours (+1) and released, its items belong to it.
    unsafe {
        let chain = (wk.WKDownloadCopyRedirectChain)(dl);
        let urls = (0..(wk.WKArrayGetSize)(chain)).map(|i| {
            let url = (wk.WKArrayGetItemAtIndex)(chain, i);
            (wk.WKRetain)(url);
            wk.take_url(url)
        });
        let urls = urls.collect();
        wk.release(chain);
        urls
    }
}

/// What to ask before a file is saved, if anything: it comes from a dangerous site, or came through one without
/// encryption, where a file is as open to changes on its way as one that comes from there.
fn doubt(name: &str, from: &str, chain: &[String]) -> Option<String> {
    let all = || std::iter::once(from).chain(chain.iter().rev().map(String::as_str));
    if let Some(site) = all().find_map(browser::dangerous) {
        return Some(format!("{name} comes from {site}, which is on a list of sites known for phishing, malware or scams. It could harm this PC."));
    }
    let host = all().find_map(security::plain_host)?;
    Some(format!("{name} comes from {host} without encryption. Someone on the network could have changed it or put another file in its place."))
}

/// Returns the file to write to (+1), or null to refuse the download.
unsafe extern "C" fn on_decide(dl: Ref, response: Ref, suggested: Ref, info: *const c_void) -> Ref {
    let wk = wk();
    let id = info as usize;
    let name = filename::safe(&wk.read_string(suggested));
    // SAFETY: response is live for this callback; the copied URL is released.
    let from = unsafe { wk.take_url((wk.WKURLResponseCopyURL)(response)) };
    match choose(id, &name, doubt(&name, &from, &chain(dl))) {
        Some(part) => {
            notify();
            wk.string(&part)
        }
        None => {
            // One that failed meanwhile stays in the list and says so.
            if with_item(id, |i| i.state == State::Asking) == Some(true) {
                forget(id);
            }
            std::ptr::null()
        }
    }
}

unsafe extern "C" fn on_data(_dl: Ref, bytes: i64, _total: i64, expected: i64, info: *const c_void) {
    with_item(info as usize, |i| {
        i.bytes += bytes.max(0) as u64;
        i.expected = expected.max(0) as u64;
    });
}

unsafe extern "C" fn on_finish(_dl: Ref, info: *const c_void) {
    let id = info as usize;
    let Some((part, target, replace)) = with_item(id, |i| (i.part.clone(), i.target.clone(), i.replace)) else { return };
    let state = match complete(&part, &target, replace) {
        Ok(to) => {
            with_item(id, |i| i.target = to);
            State::Saved
        }
        Err(e) => State::Failed(format!("it could not be given its name: {e}")),
    };
    end(id, state);
}

unsafe extern "C" fn on_fail(_dl: Ref, error: Ref, _resume: Ref, info: *const c_void) {
    let wk = wk();
    // SAFETY: error is live for this callback; take_* release what they copy.
    let (domain, code, url, detail) = unsafe {
        (
            wk.take_string((wk.WKErrorCopyDomain)(error)),
            (wk.WKErrorGetErrorCode)(error),
            wk.take_url((wk.WKErrorCopyFailingURL)(error)),
            wk.take_string((wk.WKErrorCopyLocalizedDescription)(error)),
        )
    };
    let reason = match security::classify(&domain, code) {
        Some(security::Failure::Other) | None if !detail.is_empty() => detail,
        Some(f) if f != security::Failure::Other => security::error_page(f, &url, &domain, code).0.replace("Not loaded: ", ""),
        _ => "the download was interrupted".to_string(),
    };
    // It failed before a name was chosen: take the one in the address.
    let path = url.split(['?', '#']).next().unwrap_or("");
    let name = filename::safe(path.rsplit('/').next().unwrap_or(""));
    with_item(info as usize, |i| {
        if i.target.as_os_str().is_empty() {
            i.target = PathBuf::from(name);
        }
    });
    end(info as usize, State::Failed(reason));
}

unsafe extern "C" fn on_cancelled(_resume: Ref, _context: *const c_void) {}

/// Records how a download ended, drops WebKit's object and deletes an incomplete file.
fn end(id: usize, state: State) {
    let Some((dl, part)) = with(|d| {
        let i = d.items.iter_mut().find(|i| i.id == id)?;
        if !matches!(i.state, State::Asking | State::Running) {
            return None;
        }
        if i.target.as_os_str().is_empty() {
            i.target = PathBuf::from("download");
        }
        let name = i.name();
        let out = (std::mem::replace(&mut i.download, std::ptr::null()), std::mem::take(&mut i.part));
        let note = match &state {
            State::Saved => format!("Saved {name}"),
            State::Stopped => format!("Stopped {name}"),
            _ => format!("Could not save {name}"),
        };
        i.state = state;
        d.note = Some((Instant::now(), note));
        Some(out)
    }) else {
        return;
    };
    // Only ever the .crisp-part file this module created; after a finished download it is gone.
    if !part.as_os_str().is_empty() {
        let _ = std::fs::remove_file(&part);
    }
    wk().release(dl);
    notify();
}

fn forget(id: usize) {
    let dl = with(|d| d.items.iter().position(|i| i.id == id).map(|at| d.items.remove(at).download));
    if let Some(dl) = dl {
        wk().release(dl);
    }
}

fn stop(id: usize) {
    if let Some(dl) = with_item(id, |i| i.download).filter(|d| !d.is_null()) {
        // SAFETY: dl is kept alive by our reference until end() below.
        unsafe { (wk().WKDownloadCancel)(dl, std::ptr::null(), on_cancelled) };
        end(id, State::Stopped);
    }
}

// Where the file goes.

/// Decides where download `id` is saved and creates the file. None refuses it. `plain` is the site without
/// encryption that it came through, if there was one.
fn choose(id: usize, name: &str, doubt: Option<String>) -> Option<String> {
    let (tab, clicked) = with_item(id, |i| (i.tab, i.clicked))?;
    // A page cannot put a second question over the first, nor keep asking after a Cancel.
    if with(|d| d.asking) || (!clicked && browser::downloads_declined(tab)) {
        return None;
    }
    if let Some(text) = doubt {
        with(|d| d.asking = true);
        let save = confirm(main_hwnd(), &text, "Save anyway", "Do not save");
        with(|d| d.asking = false);
        if !save && !clicked {
            browser::decline_downloads(tab);
        }
        // The question can stay open for long; the download may be over by now.
        if !save || with_item(id, |i| i.state != State::Asking) != Some(false) {
            return None;
        }
    }
    let profile = browser::profile();
    let saved = settings::load(&profile);
    let folder = saved.download_folder.clone().filter(|f| f.is_dir()).or_else(downloads_folder);
    let silent = saved.download_without_asking && clicked && with(|d| d.last_silent.is_none_or(|t| t.elapsed() > SILENT_GAP));
    let (target, replace) = match folder.as_ref().filter(|_| silent) {
        Some(dir) => {
            with(|d| d.last_silent = Some(Instant::now()));
            (dir.join(free_name(dir, name)), false)
        }
        None => {
            with(|d| d.asking = true);
            let chosen = filedialog::save(main_hwnd(), "Save as", &[ALL_FILES], folder.as_deref(), name);
            with(|d| d.asking = false);
            let Some(path) = chosen else {
                if !clicked {
                    browser::decline_downloads(tab);
                }
                return None;
            };
            // The dialog can stay open for long; the download may be over by now.
            if with_item(id, |i| i.state != State::Asking) != Some(false) {
                return None;
            }
            if path.parent() != saved.download_folder.as_deref() {
                let mut s = settings::load(&profile);
                s.download_folder = path.parent().map(Path::to_path_buf);
                let _ = settings::save(&profile, &s);
            }
            let there = path.exists();
            (path, there)
        }
    };
    let made = create_part(&target).and_then(|p| match p.to_str() {
        Some(s) => Ok((s.to_string(), p)),
        None => {
            let _ = std::fs::remove_file(&p);
            Err(io::Error::other("the folder's name has characters Crisp cannot use"))
        }
    });
    match made {
        Ok((text, part)) => {
            with_item(id, |i| {
                i.part = part;
                i.target = target;
                i.replace = replace;
                i.state = State::Running;
            })?;
            Some(text)
        }
        Err(e) => {
            notice(main_hwnd(), &format!("{} cannot be saved there: {e}", target.display()));
            None
        }
    }
}

fn free_name(dir: &Path, name: &str) -> String {
    filename::unique(name, |n| dir.join(n).exists() || dir.join(format!("{n}{}", filename::PART)).exists())
}

/// Creates an empty `<name>.crisp-part` next to `target`, marked as coming from the internet.
/// Never touches a file that is already there.
fn create_part(target: &Path) -> io::Result<PathBuf> {
    let name = target.file_name().and_then(|n| n.to_str()).ok_or_else(|| io::Error::other("the name cannot be used"))?;
    for n in 0..1000 {
        let part = target.with_file_name(if n == 0 { format!("{name}{}", filename::PART) } else { format!("{name} ({n}){}", filename::PART) });
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&part) {
            Ok(_) => {
                // A disk format without streams (FAT, exFAT) cannot carry the mark.
                let mut stream = part.clone().into_os_string();
                stream.push(":Zone.Identifier");
                let _ = std::fs::File::create(stream).and_then(|mut f| f.write_all(MARK.as_bytes()));
                return Ok(part);
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
    }
    Err(io::ErrorKind::AlreadyExists.into())
}

/// Saves something of the web that is already here, with the same mark as a download.
pub fn save_marked(target: &Path, data: &[u8], replace: bool) -> io::Result<PathBuf> {
    let part = create_part(target)?;
    // Not File::create, which would drop the mark.
    let written = std::fs::OpenOptions::new().write(true).open(&part).and_then(|mut f| f.write_all(data).and_then(|()| f.sync_all()));
    written.and_then(|()| complete(&part, target, replace)).inspect_err(|_| {
        let _ = std::fs::remove_file(&part);
    })
}

/// The folder downloads go to.
pub fn folder() -> Option<PathBuf> {
    let saved = settings::load(&browser::profile());
    saved.download_folder.filter(|f| f.is_dir()).or_else(downloads_folder)
}

/// Gives a complete download its real name. A file that appeared there meanwhile is kept, unless
/// the user agreed to replace it.
fn complete(part: &Path, target: &Path, replace: bool) -> io::Result<PathBuf> {
    let to = match (target.parent(), target.file_name().and_then(|n| n.to_str())) {
        (Some(dir), Some(name)) if !replace && target.exists() => dir.join(filename::unique(name, |n| dir.join(n).exists())),
        _ => target.to_path_buf(),
    };
    std::fs::rename(part, &to)?;
    Ok(to)
}

/// Windows' own Downloads folder.
fn downloads_folder() -> Option<PathBuf> {
    const DOWNLOADS: GUID = GUID(0x374D_E290, 0x123F, 0x4565, [0x91, 0x64, 0x39, 0xC4, 0x92, 0x5E, 0x46, 0x7B]);
    let get = system_function("shell32.dll", "SHGetKnownFolderPath\0")?;
    let free = system_function("ole32.dll", "CoTaskMemFree\0")?;
    // SAFETY: documented signatures; the returned string is NUL-terminated and freed once.
    unsafe {
        let get: unsafe extern "system" fn(*const GUID, u32, *mut c_void, *mut *mut u16) -> i32 = std::mem::transmute(get);
        let free: unsafe extern "system" fn(*mut c_void) = std::mem::transmute(free);
        let mut p: *mut u16 = null_mut();
        let ok = get(&DOWNLOADS, 0, null_mut(), &mut p) >= 0 && !p.is_null();
        let path = ok.then(|| {
            let n = (0..).take_while(|&i| *p.add(i) != 0).count();
            PathBuf::from(String::from_utf16_lossy(std::slice::from_raw_parts(p, n)))
        });
        free(p.cast());
        path.filter(|f| f.is_dir())
    }
}

/// Opens the folder in Explorer with the file selected. The file itself is not opened.
fn show_in_folder(path: &Path) {
    com_ready();
    let text = wide(path);
    let (Some(parse), Some(open), Some(free)) = (
        system_function("shell32.dll", "ILCreateFromPathW\0"),
        system_function("shell32.dll", "SHOpenFolderAndSelectItems\0"),
        system_function("shell32.dll", "ILFree\0"),
    ) else {
        return;
    };
    // SAFETY: documented signatures; the item list is freed once.
    let opened = unsafe {
        let parse: unsafe extern "system" fn(*const u16) -> *mut c_void = std::mem::transmute(parse);
        let open: unsafe extern "system" fn(*const c_void, u32, *const c_void, u32) -> i32 = std::mem::transmute(open);
        let free: unsafe extern "system" fn(*mut c_void) = std::mem::transmute(free);
        let item = parse(text.as_ptr());
        let ok = !item.is_null() && open(item, 0, std::ptr::null(), 0) >= 0;
        if !item.is_null() {
            free(item);
        }
        ok
    };
    if !opened {
        notice(hwnd().unwrap_or(main_hwnd()), "The file is no longer there.");
    }
}

// What the user sees.

/// Sizes in decimal units, as download pages give them.
pub fn megabytes(bytes: u64) -> String {
    match bytes {
        1 => "1 byte".into(),
        0..1_000 => format!("{bytes} bytes"),
        1_000..100_000 => format!("{:.1} KB", bytes as f64 / 1e3),
        _ => format!("{:.1} MB", bytes as f64 / 1e6),
    }
}

fn percent(bytes: u64, expected: u64) -> Option<u64> {
    (expected > 0).then(|| (bytes.saturating_mul(100) / expected).min(100))
}

impl Item {
    fn name(&self) -> String {
        self.target.file_name().unwrap_or_default().to_string_lossy().into_owned()
    }

    fn status(&self) -> String {
        match &self.state {
            State::Asking => String::new(),
            State::Running => match percent(self.bytes, self.expected) {
                Some(p) => format!("{} of {} ({p}%)", megabytes(self.bytes), megabytes(self.expected)),
                None => format!("{} so far", megabytes(self.bytes)),
            },
            State::Saved => format!("Saved, {}", megabytes(self.bytes)),
            State::Stopped => "Stopped".into(),
            State::Failed(why) => format!("Failed: {why}"),
        }
    }
}

pub fn running() -> usize {
    with(|d| d.items.iter().filter(|i| i.state == State::Running).count())
}

/// For the status bar: the running download, or how the last one ended for a few seconds.
pub fn status_note() -> Option<String> {
    with(|d| {
        let mut run = d.items.iter().filter(|i| i.state == State::Running);
        match (run.next(), run.count()) {
            (Some(i), 0) => Some(match percent(i.bytes, i.expected) {
                Some(p) => format!("Downloading {} {p}%", i.name()),
                None => format!("Downloading {} {}", i.name(), megabytes(i.bytes)),
            }),
            (Some(_), more) => Some(format!("Downloading {} files", more + 1)),
            (None, _) => d.note.as_ref().filter(|n| n.0.elapsed().as_secs() < NOTE_SECONDS).map(|n| n.1.clone()),
        }
    })
}

/// Asks before the browser closes while files are still coming in. True means go ahead.
pub fn may_close() -> bool {
    let n = running();
    let what = if n == 1 { "A download is still running.".to_string() } else { format!("{n} downloads are still running.") };
    let then = if n == 1 { "Closing Crisp stops it and deletes the unfinished file." } else { "Closing Crisp stops them and deletes the unfinished files." };
    n == 0 || confirm(main_hwnd(), &format!("{what} {then}"), "Close and stop", "Keep downloading")
}

/// Stops everything and deletes the incomplete files, for when the browser closes.
pub fn stop_all() {
    for id in with(|d| d.items.iter().filter(|i| i.state == State::Running).map(|i| i.id).collect::<Vec<_>>()) {
        stop(id);
    }
}

struct Win {
    hwnd: HWND,
    list: HWND,
    stop: HWND,
    show: HWND,
    clear: HWND,
    silent: HWND,
    font: HFONT,
    scale: f64,
    shown: Vec<Vec<String>>,
}

fn with_win<R>(f: impl FnOnce(&mut Win) -> R) -> Option<R> {
    WIN.with(|w| w.try_borrow_mut().ok().and_then(|mut w| w.as_mut().map(f)))
}

/// The Downloads window, if open.
pub fn hwnd() -> Option<HWND> {
    with_win(|w| w.hwnd)
}

pub fn close() {
    if let Some(h) = hwnd() {
        // SAFETY: live window; WM_DESTROY clears the state.
        unsafe { DestroyWindow(h) };
    }
}

/// Opens the Downloads window, or brings it to the front.
pub fn open(scale: f64) {
    if let Some(h) = hwnd() {
        // SAFETY: live window.
        unsafe {
            ShowWindow(h, SW_RESTORE);
            SetForegroundWindow(h);
        }
        return;
    }
    // SAFETY: Win32 window creation with NUL-terminated strings; registering an existing class
    // again fails harmlessly.
    unsafe {
        let instance = GetModuleHandleW(std::ptr::null());
        let class = wide("CrispDownloads");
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
        let title = wide("Downloads - Crisp");
        let hwnd = CreateWindowExW(
            0,
            class.as_ptr(),
            title.as_ptr(),
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            px(720.0),
            px(340.0),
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
        let button = WS_TABSTOP | BS_PUSHBUTTON;
        let w = Win {
            hwnd,
            list: child("SysListView32", "", WS_TABSTOP | LVS_REPORT | LVS_SINGLESEL | LVS_SHOWSELALWAYS | LVS_NOSORTHEADER, WS_EX_CLIENTEDGE, ID_LIST),
            silent: child("BUTTON", "", WS_TABSTOP | BS_AUTOCHECKBOX, 0, ID_SILENT),
            stop: child("BUTTON", "&Stop", button, 0, ID_STOP),
            show: child("BUTTON", "Show in &folder", button, 0, ID_SHOW),
            clear: child("BUTTON", "&Clear list", button, 0, ID_CLEAR),
            font: ui_font(11.0 * scale, 400),
            scale,
            shown: Vec::new(),
        };
        SendMessageW(w.list, LVM_SETEXTENDEDLISTVIEWSTYLE, 0, (LVS_EX_FULLROWSELECT | LVS_EX_LABELTIP) as isize);
        for (i, (name, width)) in [("File", 230.0), ("Status", 230.0), ("Folder", 205.0)].into_iter().enumerate() {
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
            SendMessageW(w.list, LVM_INSERTCOLUMNW, i, &col as *const _ as isize);
        }
        set_fonts(&w);
        theme::empty_text(w.list, "No downloads yet. Files you save appear here until Crisp closes.");
        let list = w.list;
        frame::install(hwnd);
        WIN.with(|s| *s.borrow_mut() = Some(w));
        layout();
        refresh();
        show_choice();
        ShowWindow(hwnd, SW_SHOW);
        SetFocus(list);
    }
}

fn set_fonts(w: &Win) {
    for h in [w.list, w.stop, w.show, w.clear, w.silent] {
        // SAFETY: live children; WM_SETFONT takes the font handle.
        unsafe { SendMessageW(h, WM_SETFONT, w.font as usize, 1) };
    }
}

fn layout() {
    with_win(|w| {
        let px = |v: f64| (v * w.scale).round() as i32;
        let rc = frame::client(w.hwnd);
        // SAFETY: live window and children.
        unsafe {
            let (pad, bh) = (px(8.0), px(24.0));
            let by = rc.bottom - pad - bh;
            let cy = by - px(6.0) - px(18.0);
            MoveWindow(w.list, pad, rc.top + pad, (rc.right - 2 * pad).max(0), (cy - px(6.0) - rc.top - pad).max(0), 1);
            MoveWindow(w.silent, pad, cy, (rc.right - 2 * pad).max(0), px(18.0), 1);
            let mut x = pad;
            for (h, width) in [(w.stop, 72.0), (w.show, 104.0), (w.clear, 80.0)] {
                MoveWindow(h, x, by, px(width), bh, 1);
                x += px(width) + px(6.0);
            }
        }
    });
}

/// The checkbox says which folder it means: the one used last.
fn show_choice() {
    let s = settings::load(&browser::profile());
    let folder = s.download_folder.filter(|f| f.is_dir()).or_else(downloads_folder);
    with_win(|w| {
        // "&" would underline the next letter.
        let name = folder.map_or("the last folder used".into(), |f| f.display().to_string().replace('&', "&&"));
        set_text(w.silent, &format!("Save &without asking in {name}"));
        // SAFETY: live checkbox.
        unsafe { SendMessageW(w.silent, BM_SETCHECK, s.download_without_asking as usize, 0) };
    });
}

/// Updates the list and the buttons.
pub fn refresh() {
    let rows = with(|d| {
        let shown = d.items.iter().filter(|i| i.state != State::Asking);
        shown.map(|i| vec![i.name(), i.status(), i.target.parent().unwrap_or(Path::new("")).display().to_string()]).collect::<Vec<_>>()
    });
    with_win(|w| update_list(w.list, &mut w.shown, rows));
    update_buttons();
}

/// The selected download: its id, state and file.
fn selected() -> Option<(usize, State, PathBuf)> {
    let list = with_win(|w| w.list)?;
    // SAFETY: live list view.
    let row = unsafe { SendMessageW(list, LVM_GETNEXTITEM, usize::MAX, LVNI_SELECTED) };
    let row = usize::try_from(row).ok()?;
    with(|d| d.items.iter().filter(|i| i.state != State::Asking).nth(row).map(|i| (i.id, i.state.clone(), i.target.clone())))
}

fn update_buttons() {
    let state = selected().map(|s| s.1);
    let over = with(|d| d.items.iter().any(|i| i.download.is_null()));
    with_win(|w| {
        for (h, on) in [(w.stop, state == Some(State::Running)), (w.show, state == Some(State::Saved)), (w.clear, over)] {
            // SAFETY: live buttons.
            unsafe { EnableWindow(h, on as i32) };
        }
    });
}

unsafe extern "system" fn wndproc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if let Some(r) = frame::handle(h, msg, wp, lp) {
        return r;
    }
    match msg {
        WM_SIZE => layout(),
        WM_COMMAND => match wp as u16 {
            ID_STOP => {
                if let Some((id, State::Running, _)) = selected() {
                    stop(id);
                }
            }
            ID_SHOW => {
                if let Some((_, State::Saved, path)) = selected() {
                    show_in_folder(&path);
                }
            }
            ID_CLEAR => {
                with(|d| d.items.retain(|i| !i.download.is_null()));
                refresh();
            }
            ID_SILENT => {
                let profile = browser::profile();
                let mut s = settings::load(&profile);
                // SAFETY: lParam is the live checkbox.
                s.download_without_asking = unsafe { SendMessageW(lp as HWND, BM_GETCHECK, 0, 0) } == 1;
                if let Err(e) = settings::save(&profile, &s) {
                    notice(h, &format!("The choice could not be saved: {e}"));
                }
                show_choice();
            }
            id if id as i32 == IDCANCEL => close(),
            _ => {}
        },
        WM_NOTIFY => {
            // SAFETY: WM_NOTIFY's lParam points at an NMHDR.
            let hdr = unsafe { &*(lp as *const NMHDR) };
            if hdr.idFrom == ID_LIST as usize && hdr.code == LVN_ITEMCHANGED {
                update_buttons();
            }
        }
        WM_DPICHANGED => {
            let scale = theme::scale(wp as u32 & 0xFFFF);
            let old = with_win(|w| {
                w.scale = scale;
                let old = std::mem::replace(&mut w.font, ui_font(11.0 * scale, 400));
                set_fonts(w);
                old
            });
            // SAFETY: lParam points at the suggested rectangle; the old font is out of use.
            unsafe {
                let r = *(lp as *const RECT);
                SetWindowPos(h, null_mut(), r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
                if let Some(f) = old {
                    DeleteObject(f);
                }
            }
            layout();
        }
        WM_CLOSE => close(),
        WM_DESTROY => {
            if let Some(w) = WIN.with(|s| s.borrow_mut().take()) {
                // SAFETY: the window that used the font is gone.
                unsafe { DeleteObject(w.font) };
            }
        }
        // SAFETY: default handling for everything else.
        _ => return unsafe { DefWindowProcW(h, msg, wp, lp) },
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("crisp-dl-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn a_download_is_marked_and_renamed() {
        let d = folder("mark");
        let target = d.join("a.zip");
        let part = create_part(&target).unwrap();
        assert_eq!(part, d.join("a.zip.crisp-part"));
        assert!(!target.exists(), "nothing under the real name until it is complete");
        std::fs::OpenOptions::new().write(true).open(&part).unwrap().write_all(b"data").unwrap();
        assert_eq!(complete(&part, &target, false).unwrap(), target);
        assert_eq!(std::fs::read(&target).unwrap(), b"data");
        assert!(!part.exists());
        let mark = std::fs::read_to_string(format!("{}:Zone.Identifier", target.display())).unwrap();
        assert_eq!(mark, MARK);
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn saved_pages_are_whole_and_marked() {
        let d = folder("saved");
        let to = d.join("page.mhtml");
        assert_eq!(save_marked(&to, b"new", false).unwrap(), to);
        assert_eq!(std::fs::read_to_string(format!("{}:Zone.Identifier", to.display())).unwrap(), MARK);
        assert_eq!(save_marked(&to, b"other", false).unwrap(), d.join("page (1).mhtml"));
        assert_eq!(std::fs::read(&to).unwrap(), b"new");
        assert_eq!(save_marked(&to, b"x", true).unwrap(), to);
        assert_eq!(std::fs::read(&to).unwrap(), b"x");
        // Something in the way: nothing is left behind.
        std::fs::create_dir(d.join("dir.pdf")).unwrap();
        assert!(save_marked(&d.join("dir.pdf"), b"x", true).is_err());
        assert!(!d.join("dir.pdf.crisp-part").exists());
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn existing_files_are_kept() {
        let d = folder("keep");
        std::fs::write(d.join("a.txt"), "mine").unwrap();
        std::fs::write(d.join("a.txt.crisp-part"), "also mine").unwrap();
        assert_eq!(free_name(&d, "a.txt"), "a (1).txt");
        let part = create_part(&d.join("a.txt")).unwrap();
        assert_eq!(part, d.join("a.txt (1).crisp-part"));
        // Appeared while downloading: a new name is used.
        assert_eq!(complete(&part, &d.join("a.txt"), false).unwrap(), d.join("a (1).txt"));
        assert_eq!(std::fs::read_to_string(d.join("a.txt")).unwrap(), "mine");
        assert_eq!(std::fs::read_to_string(d.join("a.txt.crisp-part")).unwrap(), "also mine");
        // The user said yes to replacing it.
        let part = create_part(&d.join("a.txt")).unwrap();
        assert_eq!(complete(&part, &d.join("a.txt"), true).unwrap(), d.join("a.txt"));
        assert_eq!(std::fs::read_to_string(d.join("a.txt")).unwrap(), "");
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn progress_in_words() {
        let mut i = Item {
            id: 1,
            download: std::ptr::null(),
            tab: 1,
            clicked: true,
            part: PathBuf::new(),
            target: PathBuf::from(r"C:\x\a.zip"),
            replace: false,
            bytes: 12_300_000,
            expected: 50_000_000,
            state: State::Running,
        };
        assert_eq!((i.name().as_str(), i.status().as_str()), ("a.zip", "12.3 MB of 50.0 MB (24%)"));
        i.expected = 0;
        assert_eq!(i.status(), "12.3 MB so far");
        i.state = State::Saved;
        assert_eq!(i.status(), "Saved, 12.3 MB");
        assert_eq!([megabytes(0), megabytes(11), megabytes(2_500)], ["0 bytes", "11 bytes", "2.5 KB"]);
        assert_eq!(percent(120, 100), Some(100), "a server that sends more than it said");
    }
}
