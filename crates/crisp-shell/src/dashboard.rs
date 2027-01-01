//! The privacy dashboard: a classic window showing what crisp-guard measures about this
//! browser right now. The safety score and how each part was measured, every browser process
//! with its memory, sandbox and exploit protections, the connections open at this moment
//! (Google-owned servers flagged), and the RAM cap setting.
//!
//! crisp-guard reads Windows' own records (process tokens, memory counters, the TCP table, the
//! DNS cache). Nothing is sent anywhere. A reading takes about 10 to 20 ms, so it runs on a
//! worker thread every two seconds while the window is open, and not at all while it is closed.

use crate::ask::notice;
use crate::win32::*;
use crate::{frame, theme};
use crisp_guard::Report;
use crisp_guard::process::{Mitigations, TokenFacts};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::ptr::null_mut;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};

/// Posted to the main window by the worker. lParam: Box<Report>.
pub const WM_DASH_REPORT: u32 = WM_APP + 5;
/// Posted to the main window when the user applies a new RAM cap. wParam: MB.
pub const WM_SET_RAM_CAP: u32 = WM_APP + 6;
pub const REFRESH_MS: u32 = 2000;
const TIMER_REFRESH: usize = 1;

const ID_SCORE: u16 = 210;
const ID_CATEGORIES: u16 = 211;
const ID_PROCESSES: u16 = 212;
const ID_CONNECTIONS: u16 = 213;
const ID_SUMMARY: u16 = 214;
const ID_MEMORY: u16 = 215;
const ID_CAP: u16 = 216;
const ID_APPLY: u16 = 217;
const ID_UPDATE: u16 = 218;
const ID_UPDATE_TEXT: u16 = 219;

/// Facts the browser adds to crisp-guard's reading.
pub struct Extra {
    pub tabs: usize,
    pub asleep: usize,
    pub cap_mb: u64,
    /// The blocking note from the status bar ("Blocking 51,234 rules"), empty when off.
    pub blocking: String,
}

/// Everything the window shows, worked out from one reading.
#[derive(Debug, PartialEq)]
pub struct View {
    pub score: String,
    pub summary: String,
    pub categories: Vec<Vec<String>>,
    pub processes: Vec<Vec<String>>,
    pub connections: Vec<Vec<String>>,
    /// The heading over the connections, which says when no names could be read.
    pub connections_label: String,
    pub memory: String,
    /// Rows drawn in red, per list: score parts below full points, child processes that are
    /// not sandboxed, connections to Google-owned servers.
    pub gaps: [Vec<bool>; 3],
}

/// What each of WebKit's processes does, in words.
pub fn role(exe: &str) -> &str {
    match exe.to_ascii_lowercase().as_str() {
        "crisp.exe" => "Browser window",
        "webkitwebprocess.exe" => "Pages",
        "webkitnetworkprocess.exe" => "Network",
        "webkitgpuprocess.exe" => "Graphics",
        _ => exe,
    }
}

pub fn sandbox_label(t: Option<TokenFacts>) -> String {
    match t {
        None => "Could not read".into(),
        Some(t) if t.app_container => format!("Yes: AppContainer, {} integrity", t.integrity.as_str()),
        Some(t) if t.sandboxed() => format!("Yes: {} integrity", t.integrity.as_str()),
        Some(t) => format!("No: {} integrity (your rights)", t.integrity.as_str()),
    }
}

/// What the status bar says when Windows refused a page or drawing process its AppContainer, so that it runs with less
/// protection than Crisp gives it normally. A process that could not be read (it may just have ended) says nothing.
pub fn weak_note<'a>(processes: impl Iterator<Item = (&'a str, Option<TokenFacts>)>) -> Option<String> {
    let (mut pages, mut drawing) = (false, false);
    for (name, token) in processes {
        let weak = token.is_some_and(|t| !t.app_container);
        pages |= weak && name.eq_ignore_ascii_case("WebKitWebProcess.exe");
        drawing |= weak && name.eq_ignore_ascii_case("WebKitGPUProcess.exe");
    }
    let what = match (pages, drawing) {
        (false, false) => return None,
        (true, false) => "Pages run",
        (false, true) => "The drawing process runs",
        (true, true) => "Pages and the drawing process run",
    };
    Some(format!("{what} with less protection than usual: see the Privacy window"))
}

/// Looks at the browser's processes on a worker thread and posts `message` to the main window if what `weak` says has changed
/// (a few milliseconds, once per page).
pub fn look_for_weak(notify: usize, message: u32) {
    static LOOKING: AtomicBool = AtomicBool::new(false);
    if LOOKING.swap(true, Ordering::AcqRel) {
        return;
    }
    let started = std::thread::Builder::new().name("crisp-sandbox".into()).spawn(move || {
        let note = weak_now();
        if let Ok(mut n) = WEAK.lock()
            && *n != note
        {
            *n = note;
            // SAFETY: posting to the main window, which lives until the process ends.
            unsafe { PostMessageW(notify as HWND, message, 0, 0) };
        }
        LOOKING.store(false, Ordering::Release);
    });
    if started.is_err() {
        LOOKING.store(false, Ordering::Release);
    }
}

static WEAK: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

fn weak_now() -> Option<String> {
    let all = crisp_guard::process::tree(&crisp_guard::process::snapshot(), std::process::id());
    weak_note(all.iter().map(|e| (e.name.as_str(), crisp_guard::ffi::open_process(e.pid).as_ref().and_then(crisp_guard::process::token))))
}

pub fn weak() -> Option<String> {
    WEAK.lock().ok().and_then(|n| n.clone())
}

pub fn protections_label(m: Option<Mitigations>) -> String {
    let Some(m) = m else { return "Could not read".into() };
    let all = [("DEP", m.dep), ("ASLR", m.aslr), ("CFG", m.cfg), ("ACG", m.no_dynamic_code)];
    let on: Vec<&str> = all.iter().filter(|x| x.1).map(|x| x.0).collect();
    let off: Vec<&str> = all.iter().filter(|x| !x.1).map(|x| x.0).collect();
    match (on.is_empty(), off.is_empty()) {
        (_, true) => on.join(", "),
        (true, false) => "None".into(),
        (false, false) => format!("{}; no {}", on.join(", "), off.join(", no ")),
    }
}

fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

pub fn view(r: &Report, x: &Extra) -> View {
    let measured = r.score.categories.iter().filter(|c| c.measured).count();
    let blocking = if x.blocking.is_empty() { "Ad blocking off.".to_string() } else { format!("{}.", x.blocking) };
    let summary = format!(
        "Safety score over the {measured} of {} parts measured here (a part that was not measured is left out). \
         Read every 2 s from Windows' own records; the last reading took {} ms. Nothing here leaves this computer. Gaps are shown in red.\r\n{blocking}",
        r.score.categories.len(),
        r.took_ms
    );
    let category_gaps = r.score.categories.iter().map(|c| c.measured && c.points + 1e-9 < c.max).collect();
    let categories = r
        .score
        .categories
        .iter()
        .map(|c| {
            let points = if c.measured { format!("{:.0} / {:.0}", c.points, c.max) } else { "Not measured".into() };
            let detail = match c.key {
                "idle" if !c.measured => "Not measured while browsing: it needs 5 minutes with no page open (crisp-guard idle).".to_string(),
                _ => c.detail.clone(),
            };
            vec![c.name.to_string(), points, detail]
        })
        .collect();
    let shown: Vec<_> = r.processes.iter().filter(|p| !p.ignored).collect();
    let process_gaps = shown.iter().map(|p| p.entry.pid != r.root_pid && !p.token.is_some_and(|t| t.sandboxed())).collect();
    let processes = shown
        .iter()
        .map(|p| {
            vec![
                format!("{} ({})", role(&p.entry.name), p.entry.name),
                p.entry.pid.to_string(),
                p.memory.map_or("?".into(), |m| format!("{:.1} MB", m.private_working_set as f64 / 1_048_576.0)),
                sandbox_label(p.token),
                protections_label(p.mitigations),
            ]
        })
        .collect();
    // One row per process, server and port, with the number of connections open to it.
    let mut grouped: BTreeMap<(String, String, u16), (usize, String, bool)> = BTreeMap::new();
    for e in &r.endpoints {
        let server = match e.names.first() {
            Some(n) => format!("{n} ({})", e.remote),
            None => e.remote.to_string(),
        };
        let note = if e.google {
            "Google-owned"
        } else if e.local_network {
            "Local network"
        } else {
            ""
        };
        let g = grouped.entry((role(&e.process).to_string(), server, e.port)).or_insert((0, String::new(), false));
        g.0 += 1;
        g.2 |= e.google;
        if g.1.is_empty() {
            g.1 = note.to_string();
        }
    }
    let mut connection_gaps: Vec<bool> = grouped.values().map(|g| g.2).collect();
    let mut connections: Vec<Vec<String>> = grouped.into_iter().map(|((p, s, port), (n, note, _))| vec![p, s, port.to_string(), n.to_string(), note]).collect();
    let connections_label = if !r.endpoints.is_empty() && r.endpoints.iter().all(|e| e.names.is_empty()) {
        format!("{} (no names: this computer's DNS cache has none for these addresses)", LABELS[2])
    } else {
        format!("{} (names from this computer's DNS cache)", LABELS[2])
    };
    if connections.is_empty() {
        connections.push(vec!["None open right now".into(), String::new(), String::new(), String::new(), String::new()]);
        connection_gaps.push(false);
    }
    let total = r.processes.iter().filter(|p| !p.ignored).filter_map(|p| p.memory).map(|m| m.private_working_set).sum::<u64>() as f64 / 1_048_576.0;
    let cap = if x.cap_mb == 0 {
        "No cap: every tab stays awake.".to_string()
    } else {
        format!("Cap {} MB: above it, tabs unused for a while sleep and reload when shown.", x.cap_mb)
    };
    let memory = format!("Using {total:.0} MB for {} ({} asleep). {cap}", plural(x.tabs, "tab", "tabs"), x.asleep);
    View {
        score: format!("{} / 100", r.score.total),
        summary,
        categories,
        processes,
        connections,
        connections_label,
        memory,
        gaps: [category_gaps, process_gaps, connection_gaps],
    }
}

// The window.

struct Dash {
    hwnd: HWND,
    score: HWND,
    summary: HWND,
    labels: [HWND; 3],
    lists: [HWND; 3],
    cap_label: HWND,
    cap: HWND,
    mb: HWND,
    apply: HWND,
    memory: HWND,
    update: HWND,
    update_btn: HWND,
    font: HFONT,
    big: HFONT,
    scale: f64,
    /// The rows each list shows, to change only the cells that differ (no flicker, scroll and
    /// selection kept).
    shown: [Vec<Vec<String>>; 3],
    gaps: [Vec<bool>; 3],
}

thread_local! {
    static DASH: RefCell<Option<Dash>> = const { RefCell::new(None) };
}
/// A reading is on its way; the timer does not start another.
static BUSY: AtomicBool = AtomicBool::new(false);
static CAP_MB: AtomicU64 = AtomicU64::new(0);
/// The main window, which receives the worker's reading (it outlives the dashboard).
static NOTIFY: AtomicUsize = AtomicUsize::new(0);

fn with_dash<R>(f: impl FnOnce(&mut Dash) -> R) -> Option<R> {
    DASH.with(|d| d.try_borrow_mut().ok().and_then(|mut d| d.as_mut().map(f)))
}

/// The dashboard window, if open.
pub fn hwnd() -> Option<HWND> {
    with_dash(|d| d.hwnd)
}

pub fn set_cap(mb: u64) {
    CAP_MB.store(mb, Ordering::Relaxed);
    with_dash(|d| set_text(d.cap, &mb.to_string()));
}

const COLUMNS: [&[(&str, f64, bool)]; 3] = [
    &[("Part", 150.0, false), ("Points", 84.0, true), ("What was measured", 520.0, false)],
    &[("Process", 230.0, false), ("PID", 60.0, true), ("Memory", 80.0, true), ("Sandboxed", 210.0, false), ("Exploit protections", 174.0, false)],
    &[("Process", 120.0, false), ("Server", 330.0, false), ("Port", 54.0, true), ("Open", 50.0, true), ("Note", 200.0, false)],
];
const LABELS: [&str; 3] = ["How the score is made", "Browser processes", "Connections open right now"];

/// Opens the dashboard, or brings it to the front if it is open.
pub fn open(notify: HWND, scale: f64, cap_mb: u64) {
    NOTIFY.store(notify as usize, Ordering::Relaxed);
    CAP_MB.store(cap_mb, Ordering::Relaxed);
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
        let class = wide("CrispDashboard");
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
        let title = wide("Privacy dashboard - Crisp");
        let hwnd = CreateWindowExW(
            0,
            class.as_ptr(),
            title.as_ptr(),
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            px(820.0),
            px(700.0),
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
        let list = |id: u16| child("SysListView32", "", WS_TABSTOP | LVS_REPORT | LVS_SINGLESEL | LVS_SHOWSELALWAYS | LVS_NOSORTHEADER, WS_EX_CLIENTEDGE, id);
        let d = Dash {
            hwnd,
            score: child("STATIC", "...", SS_LEFT, 0, ID_SCORE),
            summary: child("STATIC", "Reading...", SS_LEFT, 0, ID_SUMMARY),
            labels: LABELS.map(|l| child("STATIC", l, SS_LEFT, 0, 0)),
            lists: [list(ID_CATEGORIES), list(ID_PROCESSES), list(ID_CONNECTIONS)],
            cap_label: child("STATIC", "RAM &cap:", SS_LEFT, 0, 0),
            cap: child("EDIT", &cap_mb.to_string(), WS_TABSTOP | ES_NUMBER | ES_AUTOHSCROLL, WS_EX_CLIENTEDGE, ID_CAP),
            mb: child("STATIC", "MB", SS_LEFT, 0, 0),
            apply: child("BUTTON", "&Apply", WS_TABSTOP | BS_PUSHBUTTON, 0, ID_APPLY),
            memory: child("STATIC", "", SS_LEFT, 0, ID_MEMORY),
            update: child("STATIC", "", SS_LEFT, 0, ID_UPDATE_TEXT),
            update_btn: child("BUTTON", "Check for updates", WS_TABSTOP | BS_PUSHBUTTON, 0, ID_UPDATE),
            font: ui_font(11.0 * scale, 400),
            big: ui_font(28.0 * scale, 700),
            scale,
            shown: Default::default(),
            gaps: Default::default(),
        };
        for (lv, cols) in d.lists.iter().zip(COLUMNS) {
            SendMessageW(*lv, LVM_SETEXTENDEDLISTVIEWSTYLE, 0, (LVS_EX_FULLROWSELECT | LVS_EX_LABELTIP) as isize);
            for (i, (name, width, right)) in cols.iter().enumerate() {
                let text = wide(name);
                let col = LVCOLUMNW {
                    mask: LVCF_FMT | LVCF_WIDTH | LVCF_TEXT | LVCF_SUBITEM,
                    fmt: if *right { LVCFMT_RIGHT } else { LVCFMT_LEFT },
                    cx: px(*width),
                    pszText: text.as_ptr(),
                    cchTextMax: 0,
                    iSubItem: i as i32,
                    iImage: 0,
                    iOrder: 0,
                    cxMin: 0,
                    cxDefault: 0,
                    cxIdeal: 0,
                };
                SendMessageW(*lv, LVM_INSERTCOLUMNW, i, &col as *const _ as isize);
            }
        }
        set_fonts(&d);
        let first = d.lists[0];
        frame::install(hwnd);
        DASH.with(|s| *s.borrow_mut() = Some(d));
        show_update();
        layout();
        ShowWindow(hwnd, SW_SHOW);
        SetFocus(first);
        SetTimer(hwnd, TIMER_REFRESH, REFRESH_MS, std::ptr::null());
    }
    request();
}

pub fn close() {
    if let Some(h) = hwnd() {
        // SAFETY: live window; WM_DESTROY clears the state.
        unsafe { DestroyWindow(h) };
    }
}

fn set_fonts(d: &Dash) {
    let mut all = vec![d.summary, d.cap_label, d.cap, d.mb, d.apply, d.memory, d.update, d.update_btn];
    all.extend(d.labels);
    all.extend(d.lists);
    // SAFETY: live children; WM_SETFONT takes the font handle.
    unsafe {
        for h in all {
            SendMessageW(h, WM_SETFONT, d.font as usize, 1);
        }
        SendMessageW(d.score, WM_SETFONT, d.big as usize, 1);
    }
}

/// Starts a reading on a worker thread unless one is already on its way.
fn request() {
    if hwnd().is_none() || BUSY.swap(true, Ordering::AcqRel) {
        return;
    }
    let notify = NOTIFY.load(Ordering::Relaxed);
    let cap = CAP_MB.load(Ordering::Relaxed);
    let started = std::thread::Builder::new().name("crisp-dashboard".into()).spawn(move || {
        let Some(report) = crisp_guard::inspect(std::process::id(), cap as f64, None) else {
            BUSY.store(false, Ordering::Release);
            return;
        };
        let raw = Box::into_raw(Box::new(report));
        // SAFETY: the main window lives until the process ends; if the post fails the box is
        // still ours and is freed here.
        if unsafe { PostMessageW(notify as HWND, WM_DASH_REPORT, 0, raw as isize) } == 0 {
            drop(unsafe { Box::from_raw(raw) });
            BUSY.store(false, Ordering::Release);
        }
    });
    if started.is_err() {
        BUSY.store(false, Ordering::Release);
    }
}

/// Shows a reading (called by the main window when the worker's message arrives).
pub fn show(r: &Report, x: &Extra) {
    BUSY.store(false, Ordering::Release);
    let v = view(r, x);
    with_dash(|d| {
        for (h, text) in [(d.score, &v.score), (d.summary, &v.summary), (d.memory, &v.memory), (d.labels[2], &v.connections_label)] {
            if window_text(h) != *text {
                set_text(h, text);
            }
        }
        for (i, (rows, gaps)) in [v.categories, v.processes, v.connections].into_iter().zip(v.gaps).enumerate() {
            let recolor = d.gaps[i] != gaps;
            d.gaps[i] = gaps;
            update_list(d.lists[i], &mut d.shown[i], rows);
            if recolor {
                // SAFETY: live list view; null rectangle repaints all of it.
                unsafe { InvalidateRect(d.lists[i], std::ptr::null(), 0) };
            }
        }
    });
}

pub fn update_list(lv: HWND, shown: &mut Vec<Vec<String>>, rows: Vec<Vec<String>>) {
    let set = |msg: u32, row: usize, col: usize, text: &str| {
        let w = wide(text);
        let item = LVITEMW {
            mask: LVIF_TEXT,
            iItem: row as i32,
            iSubItem: col as i32,
            state: 0,
            stateMask: 0,
            pszText: w.as_ptr(),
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
        // SAFETY: item and its text outlive the synchronous SendMessage.
        unsafe { SendMessageW(lv, msg, row, &item as *const _ as isize) };
    };
    for (i, row) in rows.iter().enumerate() {
        let old = shown.get(i);
        if old.is_none() {
            set(LVM_INSERTITEMW, i, 0, &row[0]);
        }
        for (c, text) in row.iter().enumerate() {
            let same = old.and_then(|o| o.get(c)).is_some_and(|o| o == text);
            if !same && !(old.is_none() && c == 0) {
                set(LVM_SETITEMTEXTW, i, c, text);
            }
        }
    }
    for i in (rows.len()..shown.len()).rev() {
        // SAFETY: live list view; i is an existing row.
        unsafe { SendMessageW(lv, LVM_DELETEITEM, i, 0) };
    }
    *shown = rows;
}

fn apply() {
    let Some((h, text)) = with_dash(|d| (d.hwnd, window_text(d.cap))) else { return };
    match text.trim().parse::<u64>() {
        Ok(mb) if mb <= 1 << 30 => {
            CAP_MB.store(mb, Ordering::Relaxed);
            // SAFETY: posting to the live main window.
            unsafe { PostMessageW(NOTIFY.load(Ordering::Relaxed) as HWND, WM_SET_RAM_CAP, mb as usize, 0) };
            request();
        }
        _ => {
            notice(h, "Enter the RAM cap in MB, or 0 to keep every tab awake.");
        }
    }
}

/// Shows the update state (called on open and when the main window gets update::WM_UPDATE).
pub fn show_update() {
    let installable = crate::update::app_dir().is_some();
    let has_key = crate::update::source().is_some();
    let (text, button) = crate::update::describe(&crate::update::state(), has_key, installable, &crate::update::lists_in_use());
    with_dash(|d| {
        set_text(d.update, &text);
        // SAFETY: live child windows.
        unsafe {
            if let Some(b) = button {
                set_text(d.update_btn, b);
            }
            EnableWindow(d.update_btn, button.is_some() as i32);
            ShowWindow(d.update_btn, if has_key { SW_SHOW } else { SW_HIDE });
        }
    });
}

fn layout() {
    with_dash(|d| {
        let px = |v: f64| (v * d.scale).round() as i32;
        let rc = frame::client(d.hwnd);
        // SAFETY: all handles are live children of the dashboard.
        unsafe {
            let (w, h) = (rc.right, rc.bottom);
            let pad = px(8.0);
            let top = rc.top + pad;
            let inner = (w - 2 * pad).max(px(100.0));
            MoveWindow(d.score, pad, top, px(130.0), px(44.0), 1);
            MoveWindow(d.summary, pad + px(138.0), top, (inner - px(138.0)).max(px(50.0)), px(48.0), 1);
            let label_h = px(16.0);
            let mut y = top + px(56.0);
            MoveWindow(d.labels[0], pad, y, inner, label_h, 1);
            y += label_h + px(2.0);
            let cats_h = px(112.0);
            MoveWindow(d.lists[0], pad, y, inner, cats_h, 1);
            y += cats_h + pad;
            let row_h = px(22.0);
            let bottom_y = h - pad - row_h;
            // The update text can take three lines.
            let update_h = px(45.0);
            let update_y = bottom_y - pad - update_h;
            let btn_w = px(150.0);
            MoveWindow(d.update, pad, update_y, (inner - btn_w - pad).max(px(50.0)), update_h, 1);
            MoveWindow(d.update_btn, pad + inner - btn_w, update_y + (update_h - row_h) / 2, btn_w, row_h, 1);
            let rest = (update_y - pad - y - 2 * (label_h + px(2.0))).max(px(60.0));
            for i in 1..3 {
                MoveWindow(d.labels[i], pad, y, inner, label_h, 1);
                y += label_h + px(2.0);
                let lh = if i == 1 { rest / 2 } else { rest - rest / 2 };
                MoveWindow(d.lists[i], pad, y, inner, lh, 1);
                y += lh + pad;
            }
            let mut x = pad;
            let text_y = bottom_y + px(4.0);
            MoveWindow(d.cap_label, x, text_y, px(52.0), label_h, 1);
            x += px(54.0);
            MoveWindow(d.cap, x, bottom_y, px(64.0), row_h, 1);
            x += px(68.0);
            MoveWindow(d.mb, x, text_y, px(22.0), label_h, 1);
            x += px(24.0);
            MoveWindow(d.apply, x, bottom_y, px(64.0), row_h, 1);
            x += px(74.0);
            MoveWindow(d.memory, x, text_y, (w - pad - x).max(px(50.0)), label_h, 1);
        }
    });
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if msg != WM_NOTIFY
        && let Some(r) = frame::handle(hwnd, msg, wp, lp)
    {
        return r;
    }
    match msg {
        WM_SIZE => layout(),
        WM_NOTIFY => {
            // SAFETY: WM_NOTIFY's lParam points at an NMHDR.
            let hdr = unsafe { &*(lp as *const NMHDR) };
            if hdr.code == NM_CUSTOMDRAW && (ID_CATEGORIES..=ID_CONNECTIONS).contains(&(hdr.idFrom as u16)) {
                let list = hdr.idFrom - ID_CATEGORIES as usize;
                return theme::draw_rows(lp, |row| with_dash(|d| d.gaps[list].get(row).copied()).flatten().unwrap_or(false));
            }
            return unsafe { DefWindowProcW(hwnd, msg, wp, lp) };
        }
        WM_TIMER if wp == TIMER_REFRESH => request(),
        // Enter in the cap box arrives as IDOK and Escape as IDCANCEL, through IsDialogMessage.
        WM_COMMAND if (wp >> 16) as u16 == BN_CLICKED => match wp as u16 as i32 {
            x if x == ID_APPLY as i32 || x == IDOK => apply(),
            x if x == ID_UPDATE as i32 => crate::update::press(NOTIFY.load(Ordering::Relaxed)),
            IDCANCEL => {
                // SAFETY: our own live window.
                unsafe { DestroyWindow(hwnd) };
            }
            _ => {}
        },
        WM_DPICHANGED => {
            // SAFETY: lParam points at the suggested window rectangle.
            let r = unsafe { *(lp as *const RECT) };
            let scale = theme::scale(wp as u32 & 0xFFFF);
            let old = with_dash(|d| {
                let old = (d.font, d.big);
                d.scale = scale;
                d.font = ui_font(11.0 * scale, 400);
                d.big = ui_font(28.0 * scale, 700);
                set_fonts(d);
                old
            });
            // SAFETY: the old fonts are no longer selected into any control.
            unsafe {
                if let Some((a, b)) = old {
                    DeleteObject(a);
                    DeleteObject(b);
                }
                SetWindowPos(hwnd, null_mut(), r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
            }
            layout();
        }
        WM_DESTROY => {
            // SAFETY: our own window; its children are being destroyed with it.
            unsafe { KillTimer(hwnd, TIMER_REFRESH) };
            if let Some(d) = DASH.with(|s| s.borrow_mut().take()) {
                // SAFETY: the controls using these fonts are gone.
                unsafe {
                    DeleteObject(d.font);
                    DeleteObject(d.big);
                }
            }
        }
        // SAFETY: default handling for everything else.
        _ => return unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crisp_guard::process::{Integrity, Memory, ProcEntry};
    use crisp_guard::score;
    use crisp_guard::{Endpoint, ProcReport};

    fn token(integrity: Integrity, app_container: bool) -> TokenFacts {
        TokenFacts { integrity, rid: 0, app_container, restricted: false }
    }

    fn proc(pid: u32, name: &str, mb: u64, t: TokenFacts, ignored: bool) -> ProcReport {
        ProcReport {
            entry: ProcEntry { pid, ppid: 1, name: name.into(), started: 0 },
            memory: Some(Memory { private_working_set: mb << 20, working_set: mb << 20, private_commit: mb << 20 }),
            token: Some(t),
            mitigations: Some(Mitigations { dep: true, aslr: true, cfg: true, no_dynamic_code: false }),
            cpu_ms: Some(1),
            ignored,
        }
    }

    fn endpoint(process: &str, ip: &str, port: u16, name: Option<&str>, google: bool) -> Endpoint {
        Endpoint {
            process: process.into(),
            pid: 3,
            remote: ip.parse().unwrap(),
            port,
            state: "ESTABLISHED".into(),
            names: name.map(|n| vec![n.to_string()]).unwrap_or_default(),
            google,
            local_network: false,
        }
    }

    fn report(endpoints: Vec<Endpoint>) -> Report {
        let inputs = score::Inputs {
            child_processes: 3,
            sandboxed_children: 1,
            mitigations_on: 12,
            mitigation_processes: 4,
            private_working_set_mb: 300.0,
            ram_cap_mb: 1000.0,
            google_endpoints: endpoints.iter().filter(|e| e.google).count() as u32,
            idle_endpoints: None,
        };
        Report {
            root_pid: 1,
            root_name: "crisp.exe".into(),
            unix_time: 0,
            processes: vec![
                proc(1, "crisp.exe", 40, token(Integrity::Medium, false), false),
                proc(2, "WebKitWebProcess.exe", 200, token(Integrity::Low, true), false),
                proc(3, "WebKitNetworkProcess.exe", 60, token(Integrity::Medium, false), false),
                proc(4, "conhost.exe", 7, token(Integrity::Medium, false), true),
            ],
            endpoints,
            udp: vec![],
            ram_cap_mb: 1000.0,
            idle: None,
            score: score::score(&inputs),
            took_ms: 12,
        }
    }

    fn extra() -> Extra {
        Extra { tabs: 6, asleep: 2, cap_mb: 1000, blocking: "Blocking 51,234 rules".into() }
    }

    #[test]
    fn labels() {
        assert_eq!(role("WebKitWebProcess.exe"), "Pages");
        assert_eq!(role("crisp.exe"), "Browser window");
        assert_eq!(role("other.exe"), "other.exe");
        assert_eq!(sandbox_label(Some(token(Integrity::Low, true))), "Yes: AppContainer, Low integrity");
        assert_eq!(sandbox_label(Some(token(Integrity::Low, false))), "Yes: Low integrity");
        assert_eq!(sandbox_label(Some(token(Integrity::Medium, false))), "No: Medium integrity (your rights)");
        assert_eq!(sandbox_label(None), "Could not read");
        let m = |dep, aslr, cfg, acg| Some(Mitigations { dep, aslr, cfg, no_dynamic_code: acg });
        assert_eq!(protections_label(m(true, true, true, true)), "DEP, ASLR, CFG, ACG");
        assert_eq!(protections_label(m(true, true, true, false)), "DEP, ASLR, CFG; no ACG");
        assert_eq!(protections_label(m(true, false, true, false)), "DEP, CFG; no ASLR, no ACG");
        assert_eq!(protections_label(m(false, false, false, false)), "None");
    }

    #[test]
    fn says_when_a_sandbox_is_weaker() {
        let (whole, low) = (Some(token(Integrity::Low, true)), Some(token(Integrity::Low, false)));
        let note = |page, drawing| weak_note([("crisp.exe", Some(token(Integrity::Medium, false))), ("WebKitNetworkProcess.exe", low), ("WebKitWebProcess.exe", whole), ("WebKitWebProcess.exe", page), ("WebKitGPUProcess.exe", drawing)].into_iter());
        assert_eq!(note(whole, whole), None, "the browser window and the network process never have one");
        assert_eq!(note(None, None), None, "a process that has just ended");
        assert_eq!(note(low, whole).unwrap(), "Pages run with less protection than usual: see the Privacy window");
        assert_eq!(note(whole, low).unwrap(), "The drawing process runs with less protection than usual: see the Privacy window");
        assert!(note(low, low).unwrap().starts_with("Pages and the drawing process run with"));
    }

    #[test]
    fn view_lists_score_parts_and_browser_processes() {
        let r = report(vec![]);
        let v = view(&r, &extra());
        assert_eq!(v.score, format!("{} / 100", r.score.total));
        assert_eq!(v.categories.len(), 5);
        let idle = v.categories.iter().find(|c| c[0] == "Self-initiated traffic").unwrap();
        assert_eq!(idle[1], "Not measured");
        assert!(idle[2].contains("crisp-guard idle"));
        assert_eq!(v.categories[0][1], "10 / 30", "1 of 3 children sandboxed");
        // conhost is not part of the browser and is left out.
        assert_eq!(v.processes.len(), 3);
        assert_eq!(v.processes[1], ["Pages (WebKitWebProcess.exe)", "2", "200.0 MB", "Yes: AppContainer, Low integrity", "DEP, ASLR, CFG; no ACG"]);
        assert_eq!(v.connections, [["None open right now", "", "", "", ""]]);
        // Red: sandbox 10/30 and protections 16/20 (memory and Google are full, idle not
        // measured); the unsandboxed network process (not the browser window itself).
        assert_eq!(v.gaps, [vec![true, true, false, false, false], vec![false, false, true], vec![false]]);
        assert!(v.summary.contains("4 of 5 parts") && v.summary.contains("12 ms") && v.summary.ends_with("
Blocking 51,234 rules."));
        assert_eq!(v.connections_label, "Connections open right now (names from this computer's DNS cache)");
        assert_eq!(v.memory, "Using 300 MB for 6 tabs (2 asleep). Cap 1000 MB: above it, tabs unused for a while sleep and reload when shown.");
    }

    #[test]
    fn connections_group_by_server_and_flag_google() {
        let r = report(vec![
            endpoint("WebKitNetworkProcess.exe", "93.184.216.34", 443, Some("example.com"), false),
            endpoint("WebKitNetworkProcess.exe", "93.184.216.34", 443, Some("example.com"), false),
            endpoint("WebKitNetworkProcess.exe", "142.250.0.1", 443, Some("www.google.com"), true),
            endpoint("WebKitNetworkProcess.exe", "10.0.0.9", 80, None, false),
        ]);
        let v = view(&r, &extra());
        assert_eq!(v.connections.len(), 3);
        let red: Vec<&str> = v.connections.iter().zip(&v.gaps[2]).filter(|(_, g)| **g).map(|(c, _)| c[1].as_str()).collect();
        assert_eq!(red, ["www.google.com (142.250.0.1)"]);
        assert!(v.connections.contains(&vec!["Network".into(), "example.com (93.184.216.34)".into(), "443".into(), "2".into(), String::new()]));
        assert!(v.connections.contains(&vec!["Network".into(), "www.google.com (142.250.0.1)".into(), "443".into(), "1".into(), "Google-owned".into()]));
        assert!(v.connections.contains(&vec!["Network".into(), "10.0.0.9".into(), "80".into(), "1".into(), String::new()]));
        assert_eq!(v.connections_label, "Connections open right now (names from this computer's DNS cache)");
        let unnamed = view(&report(vec![endpoint("WebKitNetworkProcess.exe", "10.0.0.9", 80, None, false)]), &extra());
        assert!(unnamed.connections_label.ends_with("(no names: this computer's DNS cache has none for these addresses)"));
        let google = v.categories.iter().find(|c| c[0] == "Google contact").unwrap();
        assert_eq!(google[1], "0 / 15");
    }

    #[test]
    fn custom_draw_layout_matches_windows() {
        // x64 sizes from the Windows SDK: NMCUSTOMDRAW is 80 bytes, the text colour follows it.
        assert_eq!(size_of::<NMCUSTOMDRAW>(), 80);
        assert_eq!(std::mem::offset_of!(NMLVCUSTOMDRAW, clrText), 80);
        assert_eq!(std::mem::offset_of!(NMCUSTOMDRAW, dwItemSpec), 56);
    }

    #[test]
    fn no_cap_and_blocking_off() {
        let v = view(&report(vec![]), &Extra { tabs: 1, asleep: 0, cap_mb: 0, blocking: String::new() });
        assert!(v.memory.starts_with("Using 300 MB for 1 tab (0 asleep). No cap"));
        assert!(v.summary.ends_with("
Ad blocking off."));
    }
}
