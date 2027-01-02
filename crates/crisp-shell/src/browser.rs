//! The browser window: classic Win32 controls (toolbar, tab strip, status bar) around one
//! WebKit view per tab. Over the RAM cap, background tabs sleep: their view and page process
//! close and their history is kept until they are selected again (see sleep.rs).
//!
//! WebKit callbacks only post messages to the main window; all state changes happen in the
//! window procedure. App state is borrowed briefly and never held across a call into WebKit,
//! because WebKit can send window messages back to us while it works.

use crate::address;
use crate::ask::{self, Field, notice};
use crate::blocking::{self, Built};
use crate::cleardata::{self, Left};
use crate::dashboard;
use crate::downloads;
use crate::filename::{self, Answer};
use crate::frame;
use crate::fullscreen;
use crate::history;
use crate::keys::{self, Action};
use crate::library::{self, View};
use crate::menu;
use crate::passwords::{self, Secret};
use crate::pdf;
use crate::print::{self, Printed, Turn};
use crate::savepage;
use crate::security::{self, Connection};
use crate::session::{End, Keeper, Session};
use crate::settings;
use crate::sleep;
use crate::store;
use crate::suggest;
use crate::tabs::Tabs;
use crate::theme;
use crate::upload;
use crate::webkit::{self, Api, Ref};
use crate::win32::*;
use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::c_void;
use std::path::PathBuf;
use std::ptr::null_mut;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicPtr, Ordering};
use std::time::{Duration, Instant};

static WK: OnceLock<Api> = OnceLock::new();
static MAIN: AtomicPtr<c_void> = AtomicPtr::new(null_mut());

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

const WM_TAB_STATE: u32 = WM_APP + 1;
const WM_TAB_CLOSE: u32 = WM_APP + 2;
/// lParam: Box<([String; 2], Built)> with the rule lists as JSON, built on a worker thread.
const WM_RULES_BUILT: u32 = WM_APP + 3;
/// wParam: RULES_LOOKUP or RULES_COMPILE, plus the list's place in RULE_LIST_IDS; lParam: the rule list (+1) or null
/// on failure.
const WM_RULES_READY: u32 = WM_APP + 4;
const RULES_LOOKUP: usize = 10;
const RULES_COMPILE: usize = 20;
const TIMER_SLEEP: usize = 1;
const TIMER_DOWNLOADS: usize = 2;
const TIMER_HISTORY: usize = 3;
const TIMER_NOTE: usize = 4;
const TIMER_TABS: usize = 5;
const TIMER_CLEAR: usize = 6;
/// How long history waits before it is written, so browsing does not write after every page.
const HISTORY_DELAY_MS: u32 = 20_000;
/// How long the list of open tabs waits. A crash loses what changed in this time.
const TABS_DELAY_MS: u32 = 5_000;
/// Closed tabs that can be opened again.
const MAX_CLOSED: usize = 10;
/// A page that changes its own address (a map being dragged) leaves one entry per this long.
const SAME_PAGE: Duration = Duration::from_secs(10);
/// wParam: the tab whose right-click menu was used; lParam: one of menu::tag's own entries.
const WM_MENU_ITEM: u32 = WM_APP + 11;
/// wParam: a tab whose new tab page may have been replaced by an empty one (Reload does that).
const WM_NEW_TAB_PAGE: u32 = WM_APP + 12;
/// wParam: 1 when Tab went past the end of the page, 0 when Shift+Tab went past its start.
const WM_TAKE_FOCUS: u32 = WM_APP + 13;
/// wParam: a tab whose sign-in form or typed password changed.
const WM_PASSWORDS: u32 = WM_APP + 14;
/// A dangerous site was not opened: its warning goes in the tab whose id is in wParam.
const WM_DANGER: u32 = WM_APP + 15;
/// What dashboard::weak says has changed.
const WM_WEAK: u32 = WM_APP + 16;
/// The page of the tab in wParam wants the whole screen; lParam: its question (+1), to be answered once.
const WM_FULL_SCREEN: u32 = WM_APP + 17;
/// The page of the tab in wParam gave the screen back, or is gone.
const WM_FULL_SCREEN_OVER: u32 = WM_APP + 18;
/// A PDF waits in `print_next` to be printed.
const WM_PRINT_PDF: u32 = WM_APP + 19;
const BLANK: &str = "about:blank";
const TIME_TO_READ: Duration = Duration::from_secs(3);
/// Finds sign-in forms and fills them. The page's own scripts cannot reach its world.
const PASSWORD_SCRIPT: &str = include_str!("passwords.js");
const PASSWORD_WORLD: &str = "Crisp";
/// An offer to save a password stays over the pages a sign-in leads through for this long.
const OFFER_TIME: Duration = Duration::from_secs(60);
/// More matches than this are shown as "more than".
const MAX_MATCHES: u32 = 1000;

const ID_BACK: u16 = 101;
const ID_FORWARD: u16 = 102;
const ID_RELOAD: u16 = 103;
const ID_GO: u16 = 104;
const ID_NEW_TAB: u16 = 105;
const ID_CLOSE_TAB: u16 = 106;
const ID_PRIVACY: u16 = 107;
const ID_MENU: u16 = 108;
const ID_ADDRESS: u16 = 110;
const ID_TABS: u16 = 111;
const ID_STATUS: u16 = 112;
// The Menu button's entries and the find bar.
const ID_FIND: u16 = 120;
const ID_FIND_NEXT: u16 = 121;
const ID_FIND_PREVIOUS: u16 = 122;
const ID_FIND_CLOSE: u16 = 123;
const ID_ZOOM_IN: u16 = 124;
const ID_ZOOM_OUT: u16 = 125;
const ID_ZOOM_RESET: u16 = 126;
const ID_DOWNLOADS: u16 = 127;
const ID_FIND_BOX: u16 = 128;
const ID_FIND_LABEL: u16 = 129;
const ID_FIND_COUNT: u16 = 130;
const ID_BOOKMARK_PAGE: u16 = 131;
const ID_BOOKMARKS: u16 = 132;
const ID_HISTORY: u16 = 133;
const ID_PASSWORDS: u16 = 140;
const ID_LOGIN_LABEL: u16 = 141;
const ID_LOGIN_USER: u16 = 142;
const ID_LOGIN_DO: u16 = 143;
const ID_LOGIN_NEVER: u16 = 144;
const ID_LOGIN_CLOSE: u16 = 145;
const ID_PRINT: u16 = 146;
const ID_SAVE_PDF: u16 = 147;
const ID_SAVE_PAGE: u16 = 148;
const ID_REOPEN_TAB: u16 = 149;
const ID_FULL_SCREEN: u16 = 150;
const ID_DELETE_DATA: u16 = 151;
const ID_TABS_AT_START: u16 = 152;
const ID_BLOCK_ADS: u16 = 153;
/// The themes, in the order of the menu.
const ID_THEMES: u16 = 134;
const THEMES: [(theme::Choice, &str); 3] = [(theme::Choice::System, "Match Windows"), (theme::Choice::Light, "Light"), (theme::Choice::Dark, "Dark")];

pub struct Options {
    pub url: Option<String>,
    pub profile: PathBuf,
    /// Frames from other sites run in a process of their own.
    pub site_isolation: bool,
    /// Filter list files for ad and tracker blocking; empty turns blocking off.
    pub filters: Vec<PathBuf>,
    /// List of revoked certificates; None uses the one next to crisp.exe.
    pub revoked_list: Option<PathBuf>,
    /// Lists of dangerous and of well-known sites; None uses those next to crisp.exe.
    pub dangerous_sites: Option<PathBuf>,
    pub known_sites: Option<PathBuf>,
    /// The names of YouTube's ad fields; None uses the file next to crisp.exe.
    pub youtube_fields: Option<PathBuf>,
    /// Memory cap for the whole browser in MB for this run; 0 keeps every tab awake. `None`
    /// uses the cap saved in the profile (set in the dashboard), or the default.
    pub ram_cap_mb: Option<u64>,
}

struct Tab {
    id: usize,
    view: Ref,
    page: Ref,
    hwnd: HWND,
    title: String,
    url: String,
    progress: f64,
    loading: bool,
    can_back: bool,
    can_forward: bool,
    /// The tab shows Crisp's error page (set when that page commits).
    error: bool,
    /// An error page was requested; the next commit is that page.
    error_pending: bool,
    /// Sleeping: view, page and hwnd are null and `session` holds the saved history (or is null
    /// when there was nothing to save; `url` is loaded then).
    asleep: bool,
    session: Ref,
    /// When the tab last stopped being the shown tab (or was opened), to pick the tabs that
    /// sleep first and to let a page settle before it can sleep.
    left_at: Instant,
    /// The tab whose page opened this one (window.open). Neither sleeps while both are open, so
    /// the pages can still talk to each other (sign-in pop-ups do).
    opener: Option<usize>,
    /// Page zoom in percent.
    zoom: u32,
    /// It shows a PDF, which has a zoom of its own.
    pdf: bool,
    /// The user's click opened the tab (a link or the right-click menu), so a download it turns
    /// into before showing anything was asked for.
    from_click: bool,
    /// Something was shown in the tab. One that a link opened and that turned into a download
    /// before that is closed again.
    committed: bool,
    /// The user cancelled a download this page started by itself; it gets no more.
    no_downloads: bool,
    /// The address recorded in history last, so the same page is not recorded twice.
    visited: String,
    /// The page changed its address to that one itself, without loading anything, at this time.
    moved_at: Option<Instant>,
    /// Something new was loaded since then.
    fresh: bool,
    /// The user picked files for the page. It would lose them if the tab slept.
    has_files: bool,
    /// The tab shows Crisp's new tab page. Its address stays empty then.
    new: bool,
    /// The new tab page was requested; the next commit is that page.
    new_pending: bool,
    /// The sign-in form the page shows, waiting to be filled.
    form: Option<Form>,
    /// What was typed into a form of this tab, until the user says whether to save it.
    offer: Option<Offer>,
    /// A WM_PASSWORDS for the tab is on its way.
    passwords_posted: bool,
    /// The tab shows the warning about a dangerous site, or is about to.
    danger: Option<Danger>,
    /// A frame of the page that was not loaded, because its site is a dangerous one.
    blocked_part: Option<String>,
    /// The page asks for a password and its site is not a well-known one.
    stranger: Option<Stranger>,
}

struct Danger {
    /// The name on the list that covers the address.
    name: String,
    url: String,
}

struct Stranger {
    host: String,
    /// The site that the password typed here is saved for.
    reused: Option<String>,
    /// The user closed the bar, or had the note about this site before.
    quiet: bool,
    /// Since when the note is in view.
    seen: Option<Instant>,
}

/// The page's question what to fill in. It is answered once: by a click on Fill, or with nothing
/// when it is dropped. The answer reaches the document that asked and no other.
struct Reply(Ref);

impl Reply {
    fn send(self, text: &str) {
        let wk = wk();
        let s = wk.string(text);
        // SAFETY: the listener is ours and was not answered yet; forgetting self keeps Drop from
        // answering it again.
        unsafe { (wk.WKCompletionListenerComplete)(self.0, s) };
        wk.release(s);
        wk.release(self.0);
        std::mem::forget(self);
    }
}

impl Drop for Reply {
    fn drop(&mut self) {
        // SAFETY: as in send; null is JavaScript's undefined.
        unsafe { (wk().WKCompletionListenerComplete)(self.0, std::ptr::null()) };
        wk().release(self.0);
    }
}

struct Form {
    site: String,
    reply: Reply,
    /// The user closed the bar or used it already. The shortcut still fills.
    quiet: bool,
}

struct Offer {
    /// Tells offers apart, so the bar never shows the name of another one.
    number: usize,
    site: String,
    /// The user name to show, and the one the page had.
    user: String,
    typed: String,
    password: Secret,
    /// The form was one to change a password.
    change: bool,
    at: Instant,
    /// The form was sent for sure, or something happened since that says so.
    sent: bool,
    /// Checked against what is saved: whether it changes a login that is there.
    known: Option<bool>,
}

impl Tab {
    fn new(id: usize) -> Self {
        Tab {
            id,
            view: std::ptr::null(),
            page: std::ptr::null(),
            hwnd: null_mut(),
            title: String::new(),
            url: String::new(),
            progress: 0.0,
            loading: false,
            can_back: false,
            can_forward: false,
            error: false,
            error_pending: false,
            asleep: false,
            session: std::ptr::null(),
            left_at: Instant::now(),
            opener: None,
            zoom: 100,
            pdf: false,
            from_click: false,
            committed: false,
            no_downloads: false,
            visited: String::new(),
            moved_at: None,
            fresh: false,
            has_files: false,
            new: false,
            new_pending: false,
            form: None,
            offer: None,
            passwords_posted: false,
            danger: None,
            blocked_part: None,
            stranger: None,
        }
    }

    fn is_new(&self) -> bool {
        self.new || self.new_pending
    }
}

struct Controls {
    back: HWND,
    forward: HWND,
    reload: HWND,
    address: HWND,
    go: HWND,
    new_tab: HWND,
    close_tab: HWND,
    privacy: HWND,
    menu: HWND,
    tabs: HWND,
    find: FindBar,
    login: LoginBar,
    status: HWND,
}

/// The bar that offers to save a password or to fill one in, or warns about the site, above the find bar.
#[derive(Clone, Copy)]
struct LoginBar {
    label: HWND,
    user: HWND,
    action: HWND,
    never: HWND,
    close: HWND,
}

impl LoginBar {
    fn all(&self) -> [HWND; 5] {
        [self.label, self.user, self.action, self.never, self.close]
    }
}

/// What the login bar is about.
#[derive(Clone, Copy, PartialEq)]
enum Login {
    Save,
    Fill,
    Danger,
    Stranger,
    /// A password of another site was typed on one that Crisp does not know.
    Reused,
    /// Tabs were open when Crisp ended without being closed.
    Tabs,
}

/// A tab the user closed. The session has what Back and Forward lead to; it stays in memory.
struct Closed {
    session: Ref,
    url: String,
    title: String,
    zoom: u32,
    at: usize,
}

/// The bar above the status bar, hidden until Ctrl+F.
#[derive(Clone, Copy)]
struct FindBar {
    label: HWND,
    text: HWND,
    next: HWND,
    previous: HWND,
    count: HWND,
    close: HWND,
}

impl FindBar {
    fn all(&self) -> [HWND; 6] {
        [self.label, self.text, self.next, self.previous, self.count, self.close]
    }
}

struct App {
    hwnd: HWND,
    c: Controls,
    font: HFONT,
    scale: f64,
    context: Ref,
    preferences: Ref,
    store: Ref,
    tabs: Tabs<Tab>,
    next_id: usize,
    /// The question about a form without encryption is open.
    asking_form: bool,
    /// Where the user let a form go without encryption, until something else loads: that site may send
    /// it on to another of its addresses without a second question.
    agreed_form: Option<String>,
    /// Names on the list of dangerous sites that the user opened anyway, until Crisp is closed.
    opened_anyway: Vec<String>,
    /// Sites where the user turned ad blocking off (sites.rs).
    ads_allowed: Vec<String>,
    /// Hosts whose note at the password box was shown: once is enough, until Crisp is closed.
    noted: Vec<String>,
    block: Block,
    ram_cap: u64,
    /// The profile folder, where the dashboard saves settings.
    profile: PathBuf,
    finding: bool,
    login: Option<Login>,
    /// When the login bar came up. It moves what is under the mouse, so it takes no click at first.
    login_since: Instant,
    /// The offer whose user name is in the bar.
    offer_shown: usize,
    next_offer: usize,
    /// The last trouble with the password file, so it is told once and not on every page.
    password_trouble: String,
    /// The right-click menu that is open: its tab and the link and picture under the mouse.
    menu: (usize, String, String),
    /// Ctrl+P or Ctrl+S went to the page first: the time of that key press, and what to do when the page
    /// has no use for it.
    offered_key: (u32, u16),
    /// The PDF a page asked to print, until its print() has returned.
    print_next: Option<Printed>,
    /// Ctrl+wheel movement not yet turned into a zoom step.
    wheel: i32,
    /// History will be written when its timer runs out.
    saving: bool,
    /// The same for the list of open tabs.
    saving_tabs: bool,
    /// Newest last.
    closed: Vec<Closed>,
    /// Writes down the open tabs. None when another Crisp with this profile does that.
    keeper: Option<Keeper>,
    /// Tabs that a Crisp which was not closed had open, until the user says what to do with them.
    last_time: Option<Session>,
    /// A restart for an update is on its way, and the file is ready for it.
    restarting: bool,
}

/// Ad blocking state. Until the rule list is attached, tabs wait to load so no page is
/// fetched unfiltered.
#[derive(Default)]
struct Block {
    /// Shared by every page, so a rule list added later applies to all tabs.
    controller: Ref,
    rule_store: Ref,
    dir: PathBuf,
    lists: Vec<PathBuf>,
    ready: bool,
    /// Tab ids and URLs waiting for the rules.
    pending: Vec<(usize, String)>,
    building: Option<Built>,
    /// What WebKit answered for each list, until both answers are there.
    answers: [Option<Ref>; 2],
    started: Option<Instant>,
    /// Status bar text, such as "Blocking 51,234 rules".
    note: String,
}

pub fn wk() -> &'static Api {
    WK.get().expect("WebKit loaded before the window opens")
}

pub fn main_hwnd() -> HWND {
    MAIN.load(Ordering::Relaxed)
}

fn with_app<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|a| a.try_borrow_mut().ok().and_then(|mut a| a.as_mut().map(f)))
}

/// Runs the browser until its window closes. Returns the process exit code.
pub fn run(api: Api, opts: Options) -> i32 {
    let _ = WK.set(api);
    // SAFETY: Win32 setup calls with valid, NUL-terminated arguments.
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let icc = INITCOMMONCONTROLSEX {
            dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
            dwICC: ICC_TAB_CLASSES | ICC_BAR_CLASSES | ICC_LISTVIEW_CLASSES,
        };
        InitCommonControlsEx(&icc);
        let instance = GetModuleHandleW(std::ptr::null());
        let class = wide("CrispBrowser");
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
        let title = wide("Crisp");
        let hwnd = CreateWindowExW(
            0,
            class.as_ptr(),
            title.as_ptr(),
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            1280,
            860,
            null_mut(),
            null_mut(),
            instance,
            null_mut(),
        );
        if hwnd.is_null() {
            return 1;
        }
        MAIN.store(hwnd, Ordering::Relaxed);
        #[cfg(feature = "automation")]
        crate::automation::start(hwnd);
        prepare_profile(&opts.profile);
        let saved = settings::load(&opts.profile);
        crate::update::remember(saved.seen);
        theme::start(saved.theme, colours_changed);
        let scale = theme::scale(GetDpiForWindow(hwnd));
        let c = create_controls(hwnd, instance);
        let font = make_font(scale);
        set_font(&c, font);
        frame::install(hwnd);
        let ram_cap_mb = opts.ram_cap_mb.or(saved.ram_cap_mb).unwrap_or(sleep::DEFAULT_CAP_MB);

        APP.with(|a| {
            *a.borrow_mut() = Some(App {
                hwnd,
                c,
                font,
                scale,
                context: std::ptr::null(),
                preferences: std::ptr::null(),
                store: std::ptr::null(),
                tabs: Tabs::new(),
                next_id: 1,
                asking_form: false,
                agreed_form: None,
                opened_anyway: Vec::new(),
                ads_allowed: crate::sites::ads_allowed(&opts.profile),
                noted: Vec::new(),
                block: Block::default(),
                ram_cap: ram_cap_mb.saturating_mul(1 << 20),
                profile: opts.profile.clone(),
                finding: false,
                login: None,
                login_since: Instant::now(),
                offer_shown: 0,
                next_offer: 1,
                password_trouble: String::new(),
                menu: Default::default(),
                offered_key: (0, 0),
                print_next: None,
                wheel: 0,
                saving: false,
                saving_tabs: false,
                closed: Vec::new(),
                keeper: None,
                last_time: None,
                restarting: false,
            })
        });
        // Show the window first so it appears while WebKit starts up.
        ShowWindow(hwnd, SW_SHOW);
        layout();
        UpdateWindow(hwnd);

        let (context, preferences, store) = create_engine(&opts);
        let rules_dir = opts.profile.join("ContentRules");
        let (controller, rule_store) = {
            let wk = wk();
            let dir = wk.string(&rules_dir.to_string_lossy());
            let r = ((wk.WKUserContentControllerCreate)(), (wk.WKUserContentExtensionStoreCreate)(dir));
            wk.release(dir);
            watch_sign_ins(r.0);
            r
        };
        with_app(|a| {
            a.context = context;
            a.preferences = preferences;
            a.store = store;
            a.block.controller = controller;
            a.block.rule_store = rule_store;
            a.block.dir = rules_dir;
            a.block.lists = opts.filters.clone();
        });
        start_blocking();
        library::start(&opts.profile);
        if let Some(app) = crate::update::app_dir()
            && (app.join(".old").exists() || app.join(".update").exists())
        {
            std::thread::spawn(move || crate::update::clean_up(&app));
        }
        if ram_cap_mb > 0 {
            SetTimer(hwnd, TIMER_SLEEP, sleep::CHECK_INTERVAL_MS, std::ptr::null());
        }
        let shown = open_last_tabs(&opts.profile, saved.reopen_tabs);
        if opts.url.is_some() || !shown {
            open_tab(None, None, opts.url.as_deref(), true);
        }
        if opts.url.is_none() && !shown {
            focus_address();
        }
        show_login_bar();

        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            // The browser's other windows get dialog keys (Tab, Enter, Escape closes) and none of
            // its shortcuts.
            if [dashboard::hwnd(), downloads::hwnd()].into_iter().chain(library::hwnds()).flatten().any(|d| theme::dialog_message(d, &msg)) {
                continue;
            }
            if handle_key(&msg) {
                continue;
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    0
}

unsafe fn create_controls(hwnd: HWND, instance: HINSTANCE) -> Controls {
    let child = |class: &str, text: &str, style: u32, ex: u32, id: u16| -> HWND {
        let (cl, tx) = (wide(class), wide(text));
        // SAFETY: valid class and text strings; parent is our live window.
        unsafe {
            CreateWindowExW(
                ex,
                cl.as_ptr(),
                tx.as_ptr(),
                WS_CHILD | WS_VISIBLE | style,
                0,
                0,
                10,
                10,
                hwnd,
                id as usize as HMENU,
                instance,
                null_mut(),
            )
        }
    };
    let button = WS_TABSTOP | BS_PUSHBUTTON;
    Controls {
        back: child("BUTTON", "Back", button, 0, ID_BACK),
        forward: child("BUTTON", "Forward", button, 0, ID_FORWARD),
        reload: child("BUTTON", "Reload", button, 0, ID_RELOAD),
        address: child("EDIT", "", WS_TABSTOP | ES_AUTOHSCROLL, WS_EX_CLIENTEDGE, ID_ADDRESS),
        go: child("BUTTON", "Go", button, 0, ID_GO),
        new_tab: child("BUTTON", "New Tab", button, 0, ID_NEW_TAB),
        close_tab: child("BUTTON", "Close Tab", button, 0, ID_CLOSE_TAB),
        privacy: child("BUTTON", "Privacy", button, 0, ID_PRIVACY),
        menu: child("BUTTON", "&Menu", button, 0, ID_MENU),
        tabs: child("SysTabControl32", "", WS_CLIPSIBLINGS | TCS_FOCUSNEVER, 0, ID_TABS),
        find: FindBar {
            label: child("STATIC", "Find:", SS_LEFT, 0, ID_FIND_LABEL),
            text: child("EDIT", "", WS_TABSTOP | ES_AUTOHSCROLL, WS_EX_CLIENTEDGE, ID_FIND_BOX),
            next: child("BUTTON", "&Next", button, 0, ID_FIND_NEXT),
            previous: child("BUTTON", "&Previous", button, 0, ID_FIND_PREVIOUS),
            count: child("STATIC", "", SS_LEFT, 0, ID_FIND_COUNT),
            close: child("BUTTON", "Close", button, 0, ID_FIND_CLOSE),
        },
        login: LoginBar {
            label: child("STATIC", "", SS_LEFT | SS_NOPREFIX | SS_ENDELLIPSIS, 0, ID_LOGIN_LABEL),
            user: child("EDIT", "", WS_TABSTOP | ES_AUTOHSCROLL, WS_EX_CLIENTEDGE, ID_LOGIN_USER),
            action: child("BUTTON", "Save", button, 0, ID_LOGIN_DO),
            never: child("BUTTON", "Never for this site", button, 0, ID_LOGIN_NEVER),
            close: child("BUTTON", "Not now", button, 0, ID_LOGIN_CLOSE),
        },
        status: child("msctls_statusbar32", "", SBARS_SIZEGRIP, 0, ID_STATUS),
    }
}

fn make_font(scale: f64) -> HFONT {
    ui_font(11.0 * scale, 400)
}

fn set_font(c: &Controls, font: HFONT) {
    let bar = [c.back, c.forward, c.reload, c.address, c.go, c.new_tab, c.close_tab, c.privacy, c.menu, c.tabs, c.status];
    for h in bar.into_iter().chain(c.find.all()).chain(c.login.all()) {
        // SAFETY: h is a live child window; WM_SETFONT takes the font handle.
        unsafe { SendMessageW(h, WM_SETFONT, font as usize, 1) };
    }
}

/// Creates the profile folder and sets who may use it. WebKit's sandboxed network process keeps
/// cookies, cache and site storage in it. If it cannot be opened to that process, pages still load
/// but nothing it stores is kept. The private folder inside stays closed to it.
fn prepare_profile(profile: &std::path::Path) {
    let _ = std::fs::create_dir_all(profile);
    let _ = crate::lowlabel::ensure_low(profile);
    let _ = crate::lowlabel::ensure_network_access(profile);
    let done = store::prepare(profile).and_then(|new| if new { settings::take_over(profile) } else { Ok(()) });
    if let Err(e) = done {
        notice(main_hwnd(), &format!("Settings, bookmarks and history may not be kept: {e}"));
    }
    use_temp_folder(&profile.join("Temp"));
}

/// The network process cannot write to Windows' Temp folder, and a page that keeps a file in its
/// own database needs a copy there for a moment. Its children get a Temp folder in the profile.
/// Copies left behind by a crash are deleted a day later.
fn use_temp_folder(dir: &std::path::Path) {
    if std::fs::create_dir_all(dir).is_err() {
        return;
    }
    let day = Duration::from_secs(86_400);
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let old = e.metadata().ok().filter(|m| m.is_file()).and_then(|m| m.modified().ok()).and_then(|t| t.elapsed().ok()).is_some_and(|age| age > day);
        if old && e.path().extension().is_some_and(|x| x.eq_ignore_ascii_case("tmp")) {
            let _ = std::fs::remove_file(e.path());
        }
    }
    for name in ["TEMP", "TMP"] {
        // SAFETY: on Windows this is SetEnvironmentVariableW, which takes the process's own lock;
        // nothing in Crisp holds a pointer into the environment.
        unsafe { std::env::set_var(name, dir) };
    }
}

/// WebKit context, preferences and a website data store kept in the profile folder.
fn create_engine(opts: &Options) -> (Ref, Ref, Ref) {
    let wk = wk();
    let dir = |name: &str| wk.string(&opts.profile.join(name).to_string_lossy());
    // SAFETY: WebKit C API calls on objects created here; strings are released after use.
    unsafe {
        let ctx_conf = (wk.WKContextConfigurationCreate)();
        // With site isolation WebKit would keep two empty processes ready. They only make the first page with
        // frames faster (0.1 s), and take memory all the time.
        (wk.WKContextConfigurationSetPrewarmsProcessesAutomatically)(ctx_conf, false);
        let context = (wk.WKContextCreateWithConfiguration)(ctx_conf);
        wk.release(ctx_conf);

        let conf = (wk.WKWebsiteDataStoreConfigurationCreate)();
        let set: [(unsafe extern "C" fn(Ref, Ref), &str); 7] = [
            (wk.WKWebsiteDataStoreConfigurationSetGeneralStorageDirectory, "Storage"),
            (wk.WKWebsiteDataStoreConfigurationSetNetworkCacheDirectory, "Cache"),
            (wk.WKWebsiteDataStoreConfigurationSetCookieStorageFile, "Cookies.db"),
            (wk.WKWebsiteDataStoreConfigurationSetLocalStorageDirectory, "LocalStorage"),
            (wk.WKWebsiteDataStoreConfigurationSetIndexedDBDatabaseDirectory, "IndexedDB"),
            (wk.WKWebsiteDataStoreConfigurationSetCacheStorageDirectory, "CacheStorage"),
            (wk.WKWebsiteDataStoreConfigurationSetServiceWorkerRegistrationDirectory, "ServiceWorkers"),
        ];
        for (f, name) in set {
            let s = dir(name);
            f(conf, s);
            wk.release(s);
        }
        let store = (wk.WKWebsiteDataStoreCreateWithConfiguration)(conf);
        wk.release(conf);
        #[cfg(feature = "automation")]
        crate::automation::use_test_net(wk, store);

        let preferences = (wk.WKPreferencesCreate)();
        #[cfg(feature = "automation")]
        crate::automation::free_sound(wk, preferences);
        // Frames from other sites can only be drawn by putting the page together in the GPU process.
        (wk.WKPreferencesSetAcceleratedCompositingEnabled)(preferences, opts.site_isolation);
        let feature = wk.string("SiteIsolationEnabled");
        (wk.WKPreferencesSetExperimentalFeatureForKey)(preferences, opts.site_isolation, feature);
        wk.release(feature);
        // Without it the Tab key passes over links.
        (wk.WKPreferencesSetTabsToLinks)(preferences, true);
        (wk.WKPreferencesSetFullScreenEnabled)(preferences, true);
        // Frames of other sites store things per page they are on, and only while Crisp runs (kWKBlockThirdPartyStorage).
        (wk.WKPreferencesSetStorageBlockingPolicy)(preferences, 1);
        (context, preferences, store)
    }
}

/// Opens a tab and returns its page. `config` comes from WebKit for pop-ups (then `opener` is
/// the tab that opened it); otherwise a configuration is made from the shared context,
/// preferences and data store.
fn open_tab(config: Option<Ref>, opener: Option<usize>, url: Option<&str>, activate: bool) -> Ref {
    let Some(id) = with_app(|a| {
        a.next_id += 1;
        a.next_id - 1
    }) else {
        return std::ptr::null();
    };
    let own = config.is_none();
    let Some((view, page, hwnd)) = create_view(config, id) else {
        return std::ptr::null();
    };
    let index = with_app(|a| {
        // Opened in the background; select_tab below hides the old view and shows this one.
        let at = a.tabs.open(Tab { view, page, hwnd, url: url.unwrap_or("").to_string(), opener, ..Tab::new(id) }, false);
        add_label(a, at);
        at
    });
    if let Some(u) = url {
        let wait = with_app(|a| {
            if !a.block.ready {
                a.block.pending.push((id, u.to_string()));
            }
            !a.block.ready
        });
        if wait == Some(false) {
            load(page, u);
        }
    } else if own {
        show_new_tab_page(id);
    }
    if activate && let Some(i) = index {
        select_tab(i);
    }
    tabs_changed();
    page
}

/// Adds the label of tab `i` to the tab strip.
fn add_label(a: &App, i: usize) {
    let Some(t) = a.tabs.get(i) else { return };
    let label = wide(address::tab_label(&t.title, &t.url));
    let item = TCITEMW { mask: TCIF_TEXT, dwState: 0, dwStateMask: 0, pszText: label.as_ptr(), cchTextMax: 0, iImage: 0, lParam: 0 };
    // SAFETY: live tab strip; item and label outlive the synchronous SendMessage.
    unsafe { SendMessageW(a.c.tabs, TCM_INSERTITEMW, i, &item as *const _ as isize) };
}

/// Adds a tab that is asleep, at place `at` or the end. Choosing it loads it. Takes over `session`.
fn add_asleep(at: usize, url: String, title: String, zoom: u32, session: Ref) -> Option<usize> {
    with_app(|a| {
        a.next_id += 1;
        let tab = Tab { url, title, zoom, session, asleep: true, ..Tab::new(a.next_id - 1) };
        let i = a.tabs.insert(at, tab);
        add_label(a, i);
        i
    })
}

// The tabs that come back (session.rs).

/// The open tabs, with those the user has not decided about yet.
fn open_session(a: &App) -> Session {
    let tab = |t: &Tab| (t.url.clone(), t.title.clone(), t.zoom);
    let last = a.last_time.iter().flat_map(|s| &s.tabs).map(|t| (t.url.clone(), t.title.clone(), t.zoom));
    let before = last.clone().count();
    Session::new(last.chain(a.tabs.iter().map(tab)), before + a.tabs.active())
}

/// Something about the open tabs changed: they are written down a little later.
fn tabs_changed() {
    if with_app(|a| a.keeper.is_some() && !std::mem::replace(&mut a.saving_tabs, true)) == Some(true) {
        // SAFETY: our own live window.
        unsafe { SetTimer(main_hwnd(), TIMER_TABS, TABS_DELAY_MS, std::ptr::null()) };
    }
}

/// Writes down the open tabs, or nothing when history is off. A failure is not shown: it is tried again at
/// the next change.
pub fn save_tabs() {
    let keep = library::keeps();
    with_app(|a| {
        a.saving_tabs = false;
        // SAFETY: our own live window.
        unsafe { KillTimer(a.hwnd, TIMER_TABS) };
        if a.restarting {
            return;
        }
        let s = open_session(a);
        if let Some(k) = a.keeper.as_mut() {
            let _ = if keep && !s.tabs.is_empty() { k.save(s) } else { k.forget() };
        }
    });
}

/// Writes the file for the restart after an update, also when history is off: the new Crisp deletes it as
/// soon as it has read it.
fn save_tabs_for_restart() -> bool {
    with_app(|a| {
        let s = Session { end: End::Restart, ..open_session(a) };
        a.restarting = a.keeper.as_mut().is_some_and(|k| k.save(s).is_ok());
        a.restarting
    }) == Some(true)
}

/// Crisp closes: only tabs that will be opened or asked about at the next start stay written down.
fn save_tabs_at_end() {
    let keep = library::keeps();
    with_app(|a| {
        let reopen = settings::load(&a.profile).reopen_tabs;
        let open = Session { end: End::Closed, ..open_session(a) };
        let waiting = a.last_time.take().map(|s| Session { end: End::Running, ..s });
        let s = if reopen { Some(open) } else { waiting };
        if let Some(k) = a.keeper.as_mut().filter(|_| !a.restarting) {
            let _ = match s.filter(|s| keep && !s.tabs.is_empty()) {
                Some(s) => k.save(s),
                None => k.forget(),
            };
        }
    });
}

/// At the start: opens the tabs from last time, or remembers to ask about them. Returns whether one is shown.
fn open_last_tabs(profile: &std::path::Path, reopen: bool) -> bool {
    let mut keeper = Keeper::new(&store::dir(profile));
    let found = keeper.as_mut().and_then(Keeper::take);
    with_app(|a| a.keeper = keeper);
    let Some(s) = found else { return false };
    if s.end == End::Running && !reopen {
        with_app(|a| a.last_time = Some(s));
        return false;
    }
    open_tabs(s)
}

/// Opens tabs from an earlier run after those that are open, all asleep but the one that was shown.
fn open_tabs(s: Session) -> bool {
    let first = with_app(|a| a.tabs.iter().count()).unwrap_or(0);
    for t in s.tabs {
        add_asleep(usize::MAX, t.url, t.title, t.zoom, std::ptr::null());
    }
    select_tab(first + s.active);
    tabs_changed();
    true
}

/// The answer to the question about them. An empty tab makes room.
fn open_last_time(open: bool) {
    let Some(s) = with_app(|a| a.last_time.take()).flatten() else { return };
    if open {
        let empty = with_app(|a| (a.tabs.iter().count() == 1).then(|| a.tabs.iter().find(|t| t.is_new() && t.offer.is_none()).map(|t| t.id))).flatten().flatten();
        open_tabs(s);
        if let Some(i) = empty.and_then(|id| with_app(|a| a.tabs.position(|t| t.id == id))).flatten() {
            close_tab(i, false);
        }
    }
    save_tabs();
    show_login_bar();
}

/// Ctrl+Shift+T: the tab closed last comes back where it was.
fn reopen_tab() {
    let Some(c) = with_app(|a| a.closed.pop()).flatten() else { return };
    if let Some(i) = add_asleep(c.at, c.url, c.title, c.zoom, c.session) {
        select_tab(i);
    }
    tabs_changed();
}

/// History was deleted: the closed tabs go too, and the list of open ones until something changes.
pub fn forget_closed_tabs() -> std::io::Result<()> {
    let (closed, done) = with_app(|a| {
        a.last_time = None;
        let now = open_session(a);
        (std::mem::take(&mut a.closed), a.keeper.as_mut().map_or(Ok(()), |k| k.forget_until_changed(now)))
    })
    .unwrap_or((Vec::new(), Ok(())));
    closed.into_iter().for_each(|c| wk().release(c.session));
    show_login_bar();
    done
}

fn toggle_tabs_at_start() {
    let profile = profile();
    let mut s = settings::load(&profile);
    s.reopen_tabs = !s.reopen_tabs;
    if let Err(e) = settings::save(&profile, &s) {
        notice(main_hwnd(), &format!("The choice could not be saved: {e}"));
    }
}

// Full screen (fullscreen.rs).

/// A page asks for the whole screen, which WebKit allows only after a click or a key.
unsafe extern "C" fn on_full_screen(_page: Ref, listener: Ref, info: *const c_void) {
    // SAFETY: listener is live for this callback; the message takes over the reference made here.
    unsafe {
        let ours = (wk().WKRetain)(listener);
        if PostMessageW(main_hwnd(), WM_FULL_SCREEN, info as usize, ours as isize) == 0 {
            answer_full_screen(ours, false);
        }
    }
}

/// Without this callback WebKit would call it off.
unsafe extern "C" fn on_full_screen_began(_page: Ref, _from: webkit::Rect, _to: webkit::Rect, _info: *const c_void) {}

unsafe extern "C" fn on_full_screen_over(_page: Ref, info: *const c_void) {
    // SAFETY: posting to our own window; the tab id travels in wParam.
    unsafe { PostMessageW(main_hwnd(), WM_FULL_SCREEN_OVER, info as usize, 0) };
}

unsafe extern "C" fn on_full_screen_ending(_page: Ref, _from: webkit::Rect, _to: webkit::Rect, listener: Ref, _info: *const c_void) {
    // SAFETY: listener is live for this callback. There is no animation to wait for.
    unsafe { (wk().WKCompletionListenerComplete)(listener, std::ptr::null()) };
}

/// Answers and drops the page's question.
fn answer_full_screen(listener: Ref, yes: bool) {
    let wk = wk();
    // SAFETY: listener is ours (+1) and was not answered yet.
    unsafe {
        let answer = (wk.WKBooleanCreate)(yes);
        (wk.WKCompletionListenerComplete)(listener, answer);
        wk.release(answer);
    }
    wk.release(listener);
}

/// The host to name in the note over a page: none for Crisp's own pages and local files.
fn note_host(id: usize) -> String {
    let page = with_tab(id, |t| (!t.is_new()).then_some(t.page)).flatten().filter(|p| !p.is_null());
    // SAFETY: page belongs to a live tab.
    let url = page.map(|p| wk().take_url(unsafe { (wk().WKPageCopyCommittedURL)(p) })).unwrap_or_default();
    if url.starts_with("http") { security::host_of(&url) } else { String::new() }
}

/// Not for a page in the background, under a box, or that Crisp warns about: the warning would be covered.
fn page_wants_full_screen(id: usize, listener: Ref) {
    let ok = with_app(|a| {
        // SAFETY: plain query.
        let free = unsafe { IsWindowEnabled(a.hwnd) } != 0;
        free && a.tabs.get(a.tabs.active()).is_some_and(|t| t.id == id) && !matches!(a.login, Some(Login::Danger | Login::Stranger | Login::Reused))
    }) == Some(true);
    let ok = ok && full_screen(Some(id), &note_host(id));
    answer_full_screen(listener, ok);
}

fn full_screen(page: Option<usize>, host: &str) -> bool {
    let Some((hwnd, scale)) = with_app(|a| (a.hwnd, a.scale)) else { return false };
    suggest::hide();
    if !fullscreen::enter(hwnd, page, host, scale) {
        return false;
    }
    layout();
    // SAFETY: our own live window; the view is the one of the shown tab.
    unsafe {
        SetTimer(hwnd, TIMER_NOTE, fullscreen::NOTE_MS, std::ptr::null());
        if let Some((_, view)) = active_page() {
            SetFocus(view);
        }
    }
    true
}

/// F11.
fn toggle_full_screen() {
    if fullscreen::is_on() {
        return leave_full_screen();
    }
    if let Some(id) = with_app(|a| a.tabs.get(a.tabs.active()).map(|t| t.id)).flatten() {
        full_screen(None, &note_host(id));
    }
}

/// Ends it, whoever asked for it, and tells the page. Does nothing when it is off.
pub fn leave_full_screen() {
    if !fullscreen::is_on() {
        return;
    }
    let hwnd = main_hwnd();
    // SAFETY: our own live window.
    unsafe { KillTimer(hwnd, TIMER_NOTE) };
    let page = fullscreen::leave(hwnd).and_then(|id| with_tab(id, |t| t.page)).filter(|p| !p.is_null());
    if let Some(p) = page {
        // SAFETY: page belongs to a live tab.
        unsafe { (wk().WKPageRequestExitFullScreen)(p) };
    }
    layout();
    update_chrome();
}

/// The page has given the screen back. With F11 the window stays as it is.
fn full_screen_over(id: usize) {
    if fullscreen::page_left(id) {
        leave_full_screen();
    } else if fullscreen::is_on() {
        layout();
    }
}

/// Another page is shown. A full screen that belonged to the last one ends; with F11 the note names the new one.
fn full_screen_page_changed(id: usize) {
    if fullscreen::page() == Some(id) {
        leave_full_screen();
    } else if fullscreen::is_on() && with_app(|a| a.tabs.get(a.tabs.active()).map(|t| t.id)).flatten() == Some(id) {
        full_screen(None, &note_host(id));
    }
}

/// The mouse at the top of the screen brings the note back.
fn mouse_in_full_screen(msg: &MSG) {
    const TOP: i32 = 3;
    let y = (msg.lParam >> 16) as i16 as i32;
    if y >= TOP || !fullscreen::is_on() || !active_page().is_some_and(|(_, view)| view == msg.hwnd) {
        return;
    }
    if let Some((hwnd, scale)) = with_app(|a| (a.hwnd, a.scale))
        && fullscreen::show_note_again(hwnd, scale)
    {
        // SAFETY: our own live window.
        unsafe { SetTimer(hwnd, TIMER_NOTE, fullscreen::NOTE_MS, std::ptr::null()) };
    }
}

// "Delete browsing data" (cleardata.rs).

fn delete_data() {
    let Some(_turn) = Turn::take() else { return };
    let Some(what) = cleardata::ask() else { return };
    let (hwnd, store, ids, active) = match with_app(|a| (a.hwnd, a.store, a.tabs.iter().map(|t| t.id).collect::<Vec<_>>(), a.tabs.active())) {
        Some(x) => x,
        None => return,
    };
    let mut left = Left::Nothing;
    if what.sites || what.copies {
        close_find();
        ids.into_iter().for_each(put_to_sleep);
        // Boxes wait for messages; this one makes them look at the clock.
        // SAFETY: our own live window.
        unsafe { SetTimer(hwnd, TIMER_CLEAR, 50, std::ptr::null()) };
        left = cleardata::delete(store, what);
        // SAFETY: as above.
        unsafe { KillTimer(hwnd, TIMER_CLEAR) };
    }
    let history = if what.history { library::clear_history().and(forget_closed_tabs()).err().map(|e| e.to_string()) } else { None };
    show_only(active);
    new_tab_pages_changed();
    notice(hwnd, &cleardata::report(what, left, history.as_deref()));
}

/// Creates a hidden view, page and window for tab `id`, with WebKit's configuration for a
/// pop-up or one made from the shared context, preferences, data store and rules.
fn create_view(config: Option<Ref>, id: usize) -> Option<(Ref, Ref, HWND)> {
    let wk = wk();
    let (parent, context, preferences, store, controller) =
        with_app(|a| (a.hwnd, a.context, a.preferences, a.store, a.block.controller))?;
    // SAFETY: WebKit C API calls with objects owned by the app; the client structs are
    // copied by WebKit during the Set calls.
    unsafe {
        let own_config = config.is_none();
        let conf = config.unwrap_or_else(|| {
            let c = (wk.WKPageConfigurationCreate)();
            (wk.WKPageConfigurationSetContext)(c, context);
            (wk.WKPageConfigurationSetPreferences)(c, preferences);
            (wk.WKPageConfigurationSetWebsiteDataStore)(c, store);
            (wk.WKPageConfigurationSetUserContentController)(c, controller);
            c
        });
        let view = (wk.WKViewCreate)(RECT::default(), conf, parent);
        // The GPU process hands its picture back and this process draws it: a window that belongs to
        // this process cannot be drawn into by one that is sandboxed. Without compositing it is not used.
        (wk.WKViewSetUsesOffscreenRendering)(view, true);
        (wk.WKViewSetUseDarkAppearance)(view, theme::palette().dark);
        if own_config {
            wk.release(conf);
        }
        let page = (wk.WKViewGetPage)(view);
        #[cfg(feature = "automation")]
        crate::automation::mute(page);
        let hwnd = (wk.WKViewGetWindow)(view);
        install_clients(page, id);
        ShowWindow(hwnd, SW_HIDE);
        Some((view, page, hwnd))
    }
}

/// Puts background tab `id` to sleep: saves its history, then closes its view, which ends its
/// page process. Does nothing to the active tab or one already asleep.
fn sleep_tab(id: usize) {
    if with_app(|a| a.tabs.get(a.tabs.active()).map(|t| t.id)).flatten() != Some(id) {
        put_to_sleep(id);
    }
}

/// The same, also for the tab that is shown: the caller wakes it again.
fn put_to_sleep(id: usize) {
    let wk = wk();
    let Some((view, page, hwnd)) = with_tab(id, |t| {
        t.form = None;
        (!t.asleep).then_some((t.view, t.page, t.hwnd))
    })
    .flatten() else {
        return;
    };
    // SAFETY: page is live; the odd context asks for a session object (+1, kept in the tab).
    // Destroying the view window closes the page, as close_tab does.
    let session = unsafe {
        let session = (wk.WKPageCopySessionState)(page, std::ptr::without_provenance::<c_void>(1), std::ptr::null());
        DestroyWindow(hwnd);
        session
    };
    wk.release(view);
    with_app(|a| {
        if let Some(t) = a.tabs.position(|t| t.id == id).and_then(|i| a.tabs.get_mut(i)) {
            (t.view, t.page, t.hwnd) = (std::ptr::null(), std::ptr::null(), null_mut());
            t.session = session;
            t.asleep = true;
            t.loading = false;
            t.progress = 0.0;
        }
    });
}

/// Wakes tab `i`: a new view and page process, then its saved history, which loads the page it
/// showed and returns to its scroll position.
fn wake_tab(i: usize) {
    let wk = wk();
    let Some((id, session, url)) = with_app(|a| {
        let t = a.tabs.get_mut(i).filter(|t| t.asleep)?;
        t.asleep = false;
        Some((t.id, std::mem::replace(&mut t.session, std::ptr::null()), t.url.clone()))
    })
    .flatten() else {
        return;
    };
    let Some((view, page, hwnd)) = create_view(None, id) else { return };
    let zoom = with_app(|a| {
        let t = a.tabs.get_mut(i)?;
        (t.view, t.page, t.hwnd) = (view, page, hwnd);
        Some(t.zoom)
    });
    if let Some(z) = zoom.flatten().filter(|&z| z != 100) {
        // SAFETY: page is live.
        unsafe { (wk.WKPageSetPageZoomFactor)(page, z as f64 / 100.0) };
    }
    if url.is_empty() {
        show_new_tab_page(id);
    } else if session.is_null() {
        // At the start the filter lists may not be ready yet.
        let wait = with_app(|a| {
            if !a.block.ready {
                a.block.pending.push((id, url.clone()));
            }
            !a.block.ready
        });
        if wait == Some(false) {
            load(page, &url);
        }
    } else {
        // SAFETY: page is live; WebKit copies the session state, then ours is dropped.
        unsafe { (wk.WKPageRestoreFromSessionState)(page, session) };
    }
    wk.release(session);
}

/// Shows bookmarks and recent pages in a tab that has no page yet (newtab.rs). It gets no entry in
/// the tab's history, so Back does not lead to it.
fn show_new_tab_page(id: usize) {
    let Some(page) = with_tab(id, |t| {
        t.new_pending = !t.page.is_null();
        t.page
    })
    .filter(|p| !p.is_null()) else {
        return;
    };
    let wk = wk();
    let html = wk.string(&library::new_tab_page());
    // SAFETY: page is live; WebKit copies the HTML. No address: the page is inline.
    unsafe { (wk.WKPageLoadAlternateHTMLString)(page, html, std::ptr::null(), std::ptr::null()) };
    wk.release(html);
}

/// Bookmarks or history changed in their windows: what new tab pages show must not outlive that.
pub fn new_tab_pages_changed() {
    let ids = with_app(|a| a.tabs.iter().filter(|t| t.is_new()).map(|t| t.id).collect::<Vec<_>>()).unwrap_or_default();
    for id in ids {
        show_new_tab_page(id);
    }
}

/// The theme changed: tells the pages, which may have a dark look of their own.
fn colours_changed() {
    let views = with_app(|a| a.tabs.iter().filter(|t| !t.view.is_null()).map(|t| t.view).collect::<Vec<_>>()).unwrap_or_default();
    for v in views {
        // SAFETY: the views of awake tabs are live.
        unsafe { (wk().WKViewSetUseDarkAppearance)(v, theme::palette().dark) };
    }
}

/// Keeps the newest dates the updater has seen, so that an older file is known after a restart too.
fn keep_seen() {
    let profile = profile();
    let mut s = settings::load(&profile);
    if s.seen != crate::update::seen() {
        s.seen = crate::update::seen();
        if let Err(e) = settings::save(&profile, &s) {
            notice(dashboard::hwnd().unwrap_or(main_hwnd()), &format!("The date of the newest update file could not be saved: {e}"));
        }
    }
}

fn choose_theme(choice: theme::Choice) {
    theme::choose(choice);
    let profile = profile();
    let mut s = settings::load(&profile);
    s.theme = choice;
    if let Err(e) = settings::save(&profile, &s) {
        notice(main_hwnd(), &format!("The theme is set for now but could not be saved: {e}"));
    }
}

/// Measures the browser's processes and sleeps the least recently used background tabs while
/// the total is over the cap.
fn check_memory() {
    let wk = wk();
    struct Seen {
        id: usize,
        page: Ref,
        idle_ms: u64,
        asleep: bool,
        keep: bool,
    }
    let Some((cap, seen)) = with_app(|a| {
        let active = a.tabs.active();
        let seen: Vec<Seen> = (0..)
            .map_while(|i| a.tabs.get(i).map(|t| (i, t)))
            .map(|(i, t)| {
                let waiting = a.block.pending.iter().any(|(id, _)| *id == t.id);
                let has_opener = t.opener.is_some_and(|o| a.tabs.position(|x| x.id == o).is_some());
                let has_popup = a.tabs.position(|x| x.opener == Some(t.id)).is_some();
                Seen { id: t.id, page: t.page, idle_ms: t.left_at.elapsed().as_millis() as u64, asleep: t.asleep, keep: i == active || waiting || has_opener || has_popup || t.has_files || t.offer.as_ref().is_some_and(|o| o.known.is_some()) }
            })
            .collect();
        (a.ram_cap, seen)
    }) else {
        return;
    };
    // Nothing could sleep (one tab, or every other tab kept awake or already asleep): skip the
    // process snapshot.
    if !seen.iter().any(|t| !t.asleep && !t.keep) {
        return;
    }
    let pids: Vec<(usize, Option<u32>, bool)> = seen
        .iter()
        .map(|t| {
            if t.asleep || t.page.is_null() {
                return (t.id, None, false);
            }
            // SAFETY: the pages of awake tabs are live.
            let (pid, audio) = unsafe { ((wk.WKPageGetProcessIdentifier)(t.page), (wk.WKPageIsPlayingAudio)(t.page)) };
            (t.id, u32::try_from(pid).ok().filter(|&p| p != 0), audio)
        })
        .collect();
    let all = crisp_guard::process::snapshot();
    let mut bytes: HashMap<u32, u64> = HashMap::new();
    for p in crisp_guard::process::tree(&all, std::process::id()) {
        if let Some(m) = crisp_guard::ffi::open_process(p.pid).and_then(|h| crisp_guard::process::memory(&h)) {
            bytes.insert(p.pid, m.private_working_set);
        }
    }
    let total = bytes.values().sum();
    let tab_pids: Vec<(usize, Option<u32>)> = pids.iter().map(|&(id, pid, _)| (id, pid)).collect();
    let shares = sleep::share_by_process(&tab_pids, &bytes);
    let infos: Vec<sleep::TabInfo> = seen
        .iter()
        .zip(&pids)
        .map(|(t, &(_, _, audio))| sleep::TabInfo {
            id: t.id,
            idle_ms: t.idle_ms,
            bytes: shares[&t.id],
            keep_awake: t.keep || audio,
            asleep: t.asleep,
        })
        .collect();
    let chosen = sleep::choose(&infos, total, cap);
    for &id in &chosen {
        sleep_tab(id);
    }
    if !chosen.is_empty() {
        update_chrome();
    }
}

fn load(page: Ref, url: &str) {
    let wk = wk();
    let r = wk.url(url);
    // SAFETY: page is live; the URL is released after the call.
    unsafe { (wk.WKPageLoadURL)(page, r) };
    wk.release(r);
}

/// Attaches the compiled rule list from the profile if it matches the filter lists, or
/// builds and compiles it on a worker thread. Tabs load once this finishes.
fn start_blocking() {
    let Some(lists) = with_app(|a| {
        a.block.started = Some(Instant::now());
        a.block.lists.clone()
    }) else {
        return;
    };
    if lists.is_empty() {
        with_app(|a| a.block.note = "Ad blocking off".to_string());
        finish_blocking();
        return;
    }
    let texts = blocking::read_lists(&lists);
    let Some((dir, rule_store)) = with_app(|a| (a.block.dir.clone(), a.block.rule_store)) else { return };
    match blocking::read_stamp(&dir, blocking::fingerprint(&texts)) {
        Some(b) => {
            with_app(|a| a.block.building = Some(b));
            let wk = wk();
            for (i, name) in blocking::RULE_LIST_IDS.iter().enumerate().filter(|(i, _)| b.parts()[*i]) {
                let id = wk.string(name);
                // SAFETY: live store; the callback only posts to our window.
                unsafe { (wk.WKUserContentExtensionStoreLookup)(rule_store, id, (RULES_LOOKUP + i) as *const c_void, on_rules) };
                wk.release(id);
            }
        }
        None => spawn_build(texts),
    }
}

/// Parses and exports the lists off the UI thread (large lists take a while).
fn spawn_build(texts: Vec<String>) {
    std::thread::spawn(move || {
        let built = Box::new(blocking::build(&texts));
        let p = Box::into_raw(built);
        // SAFETY: posting to our own window; WM_RULES_BUILT takes ownership of the box.
        if unsafe { PostMessageW(main_hwnd(), WM_RULES_BUILT, 0, p as isize) } == 0 {
            // SAFETY: the message was not posted, so the box is still ours.
            drop(unsafe { Box::from_raw(p) });
        }
    });
}

fn compile_rules(json: &[String; 2], built: Built) {
    let Some(rule_store) = with_app(|a| {
        a.block.building = Some(built);
        a.block.rule_store
    }) else {
        return;
    };
    let wk = wk();
    if built.parts() == [false; 2] {
        with_app(|a| a.block.note = "No ad blocking rules".to_string());
        return finish_blocking();
    }
    for (i, name) in blocking::RULE_LIST_IDS.iter().enumerate().filter(|(i, _)| built.parts()[*i]) {
        let (id, src) = (wk.string(name), wk.string(&json[i]));
        // SAFETY: live store; WebKit copies both strings; the callback only posts to our window.
        unsafe { (wk.WKUserContentExtensionStoreCompile)(rule_store, id, src, (RULES_COMPILE + i) as *const c_void, on_rules) };
        wk.release(id);
        wk.release(src);
    }
}

unsafe extern "C" fn on_rules(list: Ref, _result: u32, kind: *const c_void) {
    // SAFETY: posting to our own window; WM_RULES_READY takes the +1 reference.
    unsafe { PostMessageW(main_hwnd(), WM_RULES_READY, kind as usize, list as isize) };
}

fn rules_ready(kind: usize, list: Ref) {
    let wk = wk();
    let (what, which) = (kind / 10 * 10, kind % 10);
    let Some(Some((answers, built))) = with_app(|a| {
        let b = a.block.building?;
        *a.block.answers.get_mut(which)? = Some(list);
        let all = b.parts().iter().zip(&a.block.answers).all(|(wanted, got)| !wanted || got.is_some());
        all.then(|| (std::mem::take(&mut a.block.answers), b))
    }) else {
        return;
    };
    let lists = answers.map(|l| l.filter(|l| !l.is_null()));
    let works = lists.map(|l| l.is_some());
    if what == RULES_LOOKUP && works != built.parts() {
        lists.into_iter().flatten().for_each(|l| wk.release(l));
        // The stamp matched but WebKit's copy is gone or outdated: build it again.
        if let Some(lists) = with_app(|a| a.block.lists.clone()) {
            spawn_build(blocking::read_lists(&lists));
        }
        return;
    }
    let Some((controller, dir)) = with_app(|a| (a.block.controller, a.block.dir.clone())) else { return };
    for l in lists.into_iter().flatten() {
        // SAFETY: live controller and rule list; we drop our reference after adding it.
        unsafe { (wk.WKUserContentControllerAddUserContentFilter)(controller, l) };
        wk.release(l);
    }
    // Without the stamp the next start tries again.
    if what == RULES_COMPILE && works == built.parts() {
        blocking::write_stamp(&dir, &built);
    }
    with_app(|a| a.block.note = blocking::summary(&built, works));
    finish_blocking();
}

/// Whether the user turned ad blocking off for the site of this address.
fn ads_allowed(url: &str) -> bool {
    crate::sites::site(url).is_some_and(|s| with_app(|a| a.ads_allowed.contains(&s)) == Some(true))
}

/// "Block ads on this site": on or off for the site shown, whose page loads again.
fn toggle_block_ads() {
    let Some((url, profile)) = with_app(|a| a.tabs.get(a.tabs.active()).map(|t| (t.url.clone(), a.profile.clone()))).flatten() else { return };
    let Some(site) = crate::sites::site(&url) else { return };
    let allow = !ads_allowed(&url);
    with_app(|a| if allow { a.ads_allowed.push(site.clone()) } else { a.ads_allowed.retain(|s| *s != site) });
    if let Err(e) = crate::sites::allow_ads(&profile, &site, allow) {
        notice(main_hwnd(), &format!("The choice holds until you close Crisp. It could not be saved: {e}"));
    }
    reload();
}

/// Marks blocking as settled and loads the tabs that were waiting.
fn finish_blocking() {
    let Some((pending, how, ms, dir)) = with_app(|a| {
        a.block.ready = true;
        let ms = a.block.started.map(|t| t.elapsed().as_millis()).unwrap_or(0);
        (std::mem::take(&mut a.block.pending), a.block.note.clone(), ms, a.block.dir.clone())
    }) else {
        return;
    };
    // Startup timing for the test scripts; not read by the browser.
    let _ = std::fs::create_dir_all(&dir);
    let _ = std::fs::write(dir.join("last-start.txt"), format!("{ms} ms: {how}\n"));
    for (id, url) in pending {
        if let Some(page) = with_app(|a| a.tabs.position(|t| t.id == id).and_then(|i| a.tabs.get(i)).map(|t| t.page)).flatten() {
            load(page, &url);
        }
    }
    update_chrome();
}

unsafe fn install_clients(page: Ref, id: usize) {
    let wk = wk();
    use webkit::state::*;
    let mut state = webkit::StateClientV0 { version: 0, client_info: id as *const c_void, callbacks: [None; 21] };
    state.callbacks[DID_CHANGE_IS_LOADING] = Some(on_loading);
    state.callbacks[DID_CHANGE_TITLE] = Some(on_state);
    state.callbacks[DID_CHANGE_ACTIVE_URL] = Some(on_state);
    state.callbacks[DID_CHANGE_ESTIMATED_PROGRESS] = Some(on_state);
    state.callbacks[DID_CHANGE_CAN_GO_BACK] = Some(on_state);
    state.callbacks[DID_CHANGE_CAN_GO_FORWARD] = Some(on_state);

    let mut ui = webkit::UiClientV13 { version: 13, client_info: id as *const c_void, slots: [std::ptr::null(); 72] };
    ui.slots[webkit::ui::CLOSE] = on_close as *const c_void;
    ui.slots[webkit::ui::TAKE_FOCUS] = on_take_focus as *const c_void;
    ui.slots[webkit::ui::CREATE_NEW_PAGE] = on_create_page as *const c_void;
    ui.slots[webkit::ui::RUN_JAVASCRIPT_ALERT] = on_alert as *const c_void;
    ui.slots[webkit::ui::RUN_JAVASCRIPT_CONFIRM] = on_confirm as *const c_void;
    ui.slots[webkit::ui::RUN_JAVASCRIPT_PROMPT] = on_prompt as *const c_void;
    ui.slots[webkit::ui::DID_NOT_HANDLE_KEY_EVENT] = on_unused_key as *const c_void;
    ui.slots[webkit::ui::PRINT_FRAME] = on_print as *const c_void;
    ui.slots[webkit::ui::RUN_OPEN_PANEL] = upload::on_open_panel as *const c_void;

    let mut nav = webkit::NavigationClientV3 { version: 3, client_info: id as *const c_void, slots: [std::ptr::null(); 27] };
    nav.slots[webkit::nav::DECIDE_POLICY_FOR_ACTION] = on_decide_action as *const c_void;
    nav.slots[webkit::nav::DECIDE_POLICY_FOR_RESPONSE] = on_decide_response as *const c_void;
    nav.slots[webkit::nav::ACTION_BECAME_DOWNLOAD] = on_download as *const c_void;
    nav.slots[webkit::nav::RESPONSE_BECAME_DOWNLOAD] = on_download as *const c_void;
    nav.slots[webkit::nav::CONTEXT_MENU_CREATED_DOWNLOAD] = on_menu_download as *const c_void;
    nav.slots[webkit::nav::DID_FAIL_PROVISIONAL_NAVIGATION] = on_load_failed as *const c_void;
    nav.slots[webkit::nav::DID_COMMIT_NAVIGATION] = on_commit as *const c_void;
    #[cfg(feature = "automation")]
    {
        nav.slots[webkit::nav::AUTHENTICATION_CHALLENGE] = crate::automation::challenge_callback();
    }
    let find = webkit::FindClientV0 {
        version: 0,
        client_info: id as *const c_void,
        slots: [on_found as *const c_void, on_not_found as *const c_void, std::ptr::null()],
    };
    let context_menu = webkit::ContextMenuClientV2 {
        version: 2,
        client_info: id as *const c_void,
        slots: [std::ptr::null(), on_menu_item as *const c_void, std::ptr::null(), on_menu as *const c_void],
    };
    let full_screen = webkit::FullScreenClientV0 {
        version: 0,
        client_info: id as *const c_void,
        slots: [on_full_screen as *const c_void, on_full_screen_began as *const c_void, on_full_screen_over as *const c_void, on_full_screen_ending as *const c_void],
    };
    // SAFETY: the structs match WebKit's layouts (tested in webkit.rs) and are copied.
    unsafe {
        (wk.WKPageSetFullScreenClientForTesting)(page, &full_screen as *const _ as *const c_void);
        (wk.WKPageSetPageStateClient)(page, &state as *const _ as *const c_void);
        (wk.WKPageSetPageUIClient)(page, &ui as *const _ as *const c_void);
        (wk.WKPageSetPageNavigationClient)(page, &nav as *const _ as *const c_void);
        (wk.WKPageSetPageFindClient)(page, &find as *const _ as *const c_void);
        (wk.WKPageSetPageContextMenuClient)(page, &context_menu as *const _ as *const c_void);
    }
}

const FORM_SUBMITTED: u32 = 1;

/// Links with a download attribute are saved; everything else goes on to its response. A form that a
/// secure page sends without encryption only goes when the user says so.
unsafe extern "C" fn on_decide_action(page: Ref, action: Ref, listener: Ref, _user_data: Ref, info: *const c_void) {
    let wk = wk();
    // SAFETY: page and action are live for this callback; what is copied from them is released.
    let (to, method, form, redirect, main_frame, new_window, shown) = unsafe {
        let request = (wk.WKNavigationActionCopyRequest)(action);
        let target = (wk.WKNavigationActionCopyTargetFrameInfo)(action);
        let out = (
            wk.take_url((wk.WKURLRequestCopyURL)(request)),
            wk.take_string((wk.WKURLRequestCopyHTTPMethod)(request)),
            (wk.WKNavigationActionGetNavigationType)(action) == FORM_SUBMITTED,
            (wk.WKNavigationActionIsRedirect)(action),
            !target.is_null() && (wk.WKFrameInfoGetIsMainFrame)(target),
            target.is_null(),
            from_page((wk.WKNavigationActionCopySourceFrameInfo)(action)).unwrap_or_else(|| wk.take_url((wk.WKPageCopyCommittedURL)(page))),
        );
        wk.release(request);
        wk.release(target);
        out
    };
    if !redirect {
        with_app(|a| a.agreed_form = None);
    }
    // A new window asks again for itself.
    if !new_window && let Some(name) = dangerous(&to) {
        // SAFETY: listener is live for this callback.
        unsafe { (wk.WKFramePolicyListenerIgnore)(listener) };
        let id = info as usize;
        with_tab(id, |t| if main_frame { t.danger = Some(Danger { name, url: to }) } else { t.blocked_part = Some(name) });
        // SAFETY: posting to our own window; the tab id travels in wParam.
        unsafe { PostMessageW(main_hwnd(), if main_frame { WM_DANGER } else { WM_TAB_STATE }, id, STATE_CHANGED) };
        return;
    }
    // WebKit itself refuses plain frames in a secure page.
    if (main_frame || new_window) && let Some(host) = security::form_in_the_clear(&shown, &to, form, redirect, &method) && !send_in_the_clear(&shown, &host) {
        // SAFETY: listener is live for this callback.
        unsafe { (wk.WKFramePolicyListenerIgnore)(listener) };
        return;
    }
    // A frame goes by the site of its tab.
    let tab = if main_frame || new_window { to } else { wk.take_url(unsafe { (wk.WKPageCopyCommittedURL)(page) }) };
    // SAFETY: action and listener are live for this callback; the policies are ours to release.
    unsafe {
        if (wk.WKNavigationActionShouldPerformDownload)(action) {
            (wk.WKFramePolicyListenerDownload)(listener)
        } else if ads_allowed(&tab) {
            let policies = (wk.WKWebsitePoliciesCreate)();
            (wk.WKWebsitePoliciesSetContentBlockersEnabled)(policies, false);
            (wk.WKFramePolicyListenerUseWithPolicies)(listener, policies);
            wk.release(policies);
        } else {
            (wk.WKFramePolicyListenerUse)(listener)
        }
    }
}

/// Shows the warning in place of the dangerous site a tab was about to open.
fn show_danger(id: usize) {
    leave_full_screen();
    let Some((page, url)) = with_tab(id, |t| {
        let url = t.danger.as_ref()?.url.clone();
        t.error_pending = !t.page.is_null();
        t.error_pending.then_some((t.page, url))
    })
    .flatten() else {
        return;
    };
    let made = crate::sites::dangerous_made().map(crate::update::date).unwrap_or_default();
    load_notice(page, &security::danger_page(&url, &made), &url);
}

/// Shows a page of Crisp's own in place of `url`, which Back and Reload go by.
fn load_notice(page: Ref, html: &str, url: &str) {
    let wk = wk();
    let (html, unreachable) = (wk.string(html), wk.url(url));
    // SAFETY: page is live; WebKit copies the HTML and URL. No base URL: the page is inline.
    unsafe { (wk.WKPageLoadAlternateHTMLString)(page, html, std::ptr::null(), unreachable) };
    wk.release(html);
    wk.release(unreachable);
}

/// The name on the list of dangerous sites that covers an address, unless the user opened that site anyway.
pub fn dangerous(url: &str) -> Option<String> {
    crate::sites::dangerous(url).filter(|n| with_app(|a| a.opened_anyway.contains(n)) != Some(true))
}

/// The warning's buttons: away from the site, or on to it.
fn leave_danger(open: bool) {
    let Some((id, page)) = with_app(|a| a.tabs.get(a.tabs.active()).map(|t| (t.id, t.page))).flatten() else { return };
    let Some(danger) = with_tab(id, |t| t.danger.take()).flatten() else { return };
    if open {
        with_app(|a| a.opened_anyway.push(danger.name));
        load(page, &danger.url);
    } else {
        leave_page();
    }
    show_login_bar();
}

/// Back to where the tab was before, or to the new tab page. Dangerous sites are passed over: Reload leaves a second
/// entry of the one that was not opened.
fn leave_page() {
    let Some((id, page)) = with_app(|a| a.tabs.get(a.tabs.active()).map(|t| (t.id, t.page))).flatten().filter(|t| !t.1.is_null()) else { return };
    let wk = wk();
    // SAFETY: page is live; the list and its items belong to it, and the copied URL is released.
    let back = unsafe {
        let list = (wk.WKPageGetBackForwardList)(page);
        let items = (1..=(wk.WKBackForwardListGetBackListCount)(list) as i32).map(|i| (wk.WKBackForwardListGetItemAtIndex)(list, -i));
        items.filter(|i| !i.is_null()).find(|&i| dangerous(&wk.take_url((wk.WKBackForwardListItemCopyURL)(i))).is_none())
    };
    match back {
        // SAFETY: as above.
        Some(item) => unsafe { (wk.WKPageGoToBackForwardListItem)(page, item) },
        None => show_new_tab_page(id),
    }
}

/// The address of the site whose page or frame asked for a navigation. That can be another tab than the one
/// that navigates: a form can be sent into a window its page opened. Takes over `frame`.
fn from_page(frame: Ref) -> Option<String> {
    if frame.is_null() {
        return None;
    }
    let wk = wk();
    // SAFETY: frame is ours (+1) and released here, like what is copied from it; its page is not ours.
    unsafe {
        let origin = (wk.WKFrameInfoCopySecurityOrigin)(frame);
        let scheme = if origin.is_null() { String::new() } else { wk.take_string((wk.WKSecurityOriginCopyProtocol)(origin)) };
        let site = if scheme.is_empty() {
            // A sandboxed frame does not say where it is from: go by the page it is in.
            let page = (wk.WKFrameInfoGetPage)(frame);
            (!page.is_null()).then(|| wk.take_url((wk.WKPageCopyCommittedURL)(page)))
        } else {
            Some(format!("{scheme}://{}/", site_of(origin)))
        };
        wk.release(origin);
        wk.release(frame);
        site
    }
}

/// Asks before a form leaves a secure page without encryption. While one such question is open a page
/// cannot put a second one over it.
fn send_in_the_clear(page: &str, host: &str) -> bool {
    if with_app(|a| a.agreed_form.as_deref() == Some(host)) == Some(true) {
        return true;
    }
    if with_app(|a| std::mem::replace(&mut a.asking_form, true)) != Some(false) {
        return false;
    }
    let text = format!("What you entered on {} would be sent to {host} without encryption. Anyone on the network could read it or change it.", security::host_of(page));
    let send = ask::confirm(main_hwnd(), &text, "Send anyway", "Do not send");
    with_app(|a| {
        a.asking_form = false;
        a.agreed_form = send.then(|| host.to_string());
    });
    send
}

/// What the site marks as an attachment, or WebKit cannot show, is saved instead of shown.
unsafe extern "C" fn on_decide_response(_page: Ref, response: Ref, listener: Ref, _user_data: Ref, _info: *const c_void) {
    let wk = wk();
    // SAFETY: response and listener are live for this callback; the copied response is released.
    unsafe {
        let r = (wk.WKNavigationResponseCopyResponse)(response);
        let answer = filename::answer(
            (wk.WKURLResponseHTTPStatusCode)(r),
            (wk.WKURLResponseIsAttachment)(r),
            &wk.take_string((wk.WKURLResponseCopyMIMEType)(r)),
            (wk.WKNavigationResponseCanShowMIMEType)(response),
            &wk.take_url((wk.WKURLResponseCopyURL)(r)),
        );
        wk.release(r);
        match answer {
            Answer::Show => (wk.WKFramePolicyListenerUse)(listener),
            Answer::Save => (wk.WKFramePolicyListenerDownload)(listener),
            Answer::Nothing => (wk.WKFramePolicyListenerIgnore)(listener),
        }
    }
}

/// A navigation in this tab turned into a download.
unsafe extern "C" fn on_download(_page: Ref, _from: Ref, download: Ref, info: *const c_void) {
    let id = info as usize;
    let (opened_for_it, left_empty) = with_tab(id, |t| (!t.committed && t.from_click, !t.committed && (t.from_click || t.opener.is_some()))).unwrap_or_default();
    // SAFETY: download is live for this callback.
    downloads::adopt(download, id, opened_for_it || unsafe { (wk().WKDownloadGetWasUserInitiated)(download) });
    if left_empty {
        // SAFETY: posting to our own window; the tab id travels in wParam.
        unsafe { PostMessageW(main_hwnd(), WM_TAB_CLOSE, id, 0) };
    }
}

/// "Save link as..." or "Save picture as..." from the right-click menu.
unsafe extern "C" fn on_menu_download(_page: Ref, download: Ref, info: *const c_void) {
    downloads::adopt(download, info as usize, true);
}

fn with_tab<R>(id: usize, f: impl FnOnce(&mut Tab) -> R) -> Option<R> {
    with_app(|a| a.tabs.position(|t| t.id == id).and_then(|i| a.tabs.get_mut(i)).map(f)).flatten()
}

pub fn profile() -> PathBuf {
    with_app(|a| a.profile.clone()).unwrap_or_default()
}

pub fn downloads_declined(tab: usize) -> bool {
    with_tab(tab, |t| t.no_downloads).unwrap_or(false)
}

/// The page in `tab` was given files, so the tab stays awake until another page loads in it.
pub fn files_picked(tab: usize) {
    with_tab(tab, |t| t.has_files = true);
}

/// After a Cancel: the page may not start another download until something else loads.
pub fn decline_downloads(tab: usize) {
    with_tab(tab, |t| t.no_downloads = true);
}

/// The right-click menu for what was clicked, built from the entries Crisp knows (menu.rs).
unsafe extern "C" fn on_menu(page: Ref, proposed: Ref, out: *mut Ref, hit: Ref, _user_data: Ref, info: *const c_void) {
    let wk = wk();
    // SAFETY: proposed and hit are live for this callback, `out` is WebKit's variable for the
    // new menu (+1). The array takes over the items' references.
    unsafe {
        let offered: Vec<(u32, bool)> = (0..(wk.WKArrayGetSize)(proposed))
            .map(|i| (wk.WKArrayGetItemAtIndex)(proposed, i))
            .map(|item| ((wk.WKContextMenuItemGetTag)(item), (wk.WKContextMenuItemGetEnabled)(item)))
            .collect();
        let link = wk.take_url((wk.WKHitTestResultCopyAbsoluteLinkURL)(hit));
        let image = wk.take_url((wk.WKHitTestResultCopyAbsoluteImageURL)(hit));
        let shown = wk.take_url((wk.WKPageCopyActiveURL)(page));
        let tags: Vec<u32> = offered.iter().map(|o| o.0).collect();
        let items: Vec<Ref> = menu::build(&tags, &link, &image, &shown)
            .into_iter()
            .map(|e| match e {
                menu::Entry::Separator => (wk.WKRetain)((wk.WKContextMenuItemSeparatorItem)()),
                menu::Entry::Item(tag, title) => {
                    let title = wk.string(title);
                    let enabled = offered.iter().find(|o| o.0 == tag).is_none_or(|o| o.1);
                    let item = (wk.WKContextMenuItemCreateAsAction)(tag, title, enabled);
                    wk.release(title);
                    item
                }
            })
            .collect();
        *out = (wk.WKArrayCreateAdoptingValues)(items.as_ptr(), items.len());
        with_app(|a| a.menu = (info as usize, link, image));
    }
}

/// One of Crisp's own entries was chosen.
unsafe extern "C" fn on_menu_item(_page: Ref, item: Ref, info: *const c_void) {
    // SAFETY: item is live for this callback; posting to our own window.
    unsafe { PostMessageW(main_hwnd(), WM_MENU_ITEM, info as usize, (wk().WKContextMenuItemGetTag)(item) as isize) };
}

fn menu_item(id: usize, tag: u32) {
    let Some((tab, link, image)) = with_app(|a| std::mem::take(&mut a.menu)) else { return };
    match tag {
        menu::tag::FIND => open_find(),
        menu::tag::PRINT => print_page(),
        menu::tag::SAVE_PAGE => save_page(false),
        menu::tag::OPEN_LINK if tab == id => open_behind(&link),
        menu::tag::OPEN_IMAGE if tab == id => open_behind(&image),
        _ => {}
    }
}

/// Opens an address from the right-click menu in a new tab behind this one.
fn open_behind(url: &str) {
    if open_tab(None, None, Some(url), false).is_null() {
        return;
    }
    with_app(|a| {
        let last = a.tabs.iter().count() - 1;
        if let Some(t) = a.tabs.get_mut(last) {
            t.from_click = true;
        }
    });
}

unsafe extern "C" fn on_found(_page: Ref, text: Ref, count: u32, info: *const c_void) {
    let note = match count {
        1 => "1 match".to_string(),
        n if n > MAX_MATCHES => format!("More than {MAX_MATCHES} matches"),
        n => format!("{n} matches"),
    };
    found(info as usize, &wk().read_string(text), &note);
}

unsafe extern "C" fn on_not_found(_page: Ref, text: Ref, info: *const c_void) {
    found(info as usize, &wk().read_string(text), "Not found");
}

/// Shows a search result unless it is an old one (another tab, or the text has changed since).
fn found(id: usize, text: &str, note: &str) {
    with_app(|a| {
        let shown = a.tabs.get(a.tabs.active()).is_some_and(|t| t.id == id);
        if shown && a.finding && window_text(a.c.find.text) == text {
            set_text(a.c.find.count, note);
        }
    });
}

/// Searches the page shown. `backwards` goes to the match before; typing more letters stays at
/// the same match while it still fits.
fn find(backwards: bool) {
    use webkit::find::*;
    let Some((page, text, count)) = with_app(|a| a.tabs.get(a.tabs.active()).map(|t| (t.page, window_text(a.c.find.text), a.c.find.count))).flatten() else {
        return;
    };
    let wk = wk();
    if text.is_empty() {
        set_text(count, "");
        // SAFETY: page is the live active page.
        unsafe { (wk.WKPageHideFindUI)(page) };
        return;
    }
    let options = CASE_INSENSITIVE | WRAP_AROUND | SHOW_HIGHLIGHT | if backwards { BACKWARDS } else { 0 };
    let s = wk.string(&text);
    // SAFETY: as above; WebKit copies the string.
    unsafe { (wk.WKPageFindString)(page, s, options, MAX_MATCHES) };
    wk.release(s);
}

/// Shows the find bar with its text selected.
fn open_find() {
    if fullscreen::page().is_some() {
        leave_full_screen();
    }
    let Some(bar) = with_app(|a| {
        a.finding = true;
        a.c.find
    }) else {
        return;
    };
    layout();
    // SAFETY: live edit control.
    unsafe {
        SetFocus(bar.text);
        SendMessageW(bar.text, EM_SETSEL, 0, -1);
    }
}

/// F3: the next match, opening the bar when it is closed.
fn find_again(backwards: bool) {
    if with_app(|a| a.finding) != Some(true) {
        open_find();
    }
    find(backwards);
}

/// Hides the find bar and the marks in the page.
fn close_find() {
    let was_open = with_app(|a| {
        set_text(a.c.find.count, "");
        std::mem::replace(&mut a.finding, false)
    });
    if was_open != Some(true) {
        return;
    }
    if let Some((page, hwnd)) = active_page().filter(|p| !p.0.is_null()) {
        // SAFETY: live page and view window.
        unsafe {
            (wk().WKPageHideFindUI)(page);
            SetFocus(hwnd);
        }
    }
    layout();
}

/// Adds the script that finds sign-in forms to every page, and hears what it says.
fn watch_sign_ins(controller: Ref) {
    let wk = wk();
    let (source, world, name) = (wk.string(PASSWORD_SCRIPT), wk.string(PASSWORD_WORLD), wk.string("crisp"));
    // SAFETY: controller is live; WebKit keeps what it needs of the strings and the script.
    unsafe {
        let script = (wk.WKUserScriptCreateWithSourceInWorld)(source, 0, true, world);
        (wk.WKUserContentControllerAddUserScript)(controller, script);
        (wk.WKUserContentControllerAddScriptMessageHandlerInWorld)(controller, name, world, on_sign_in, std::ptr::null());
        wk.release(script);
    }
    [source, world, name].into_iter().for_each(|s| wk.release(s));
}

/// The site whose passwords the page of `tab` may use or save, from the address WebKit committed,
/// not from anything the page says.
fn password_site(id: usize) -> Option<String> {
    let page = with_tab(id, |t| (!t.asleep && !t.error && !t.is_new()).then_some(t.page)).flatten().filter(|p| !p.is_null())?;
    // SAFETY: page belongs to a live tab.
    passwords::site(&wk().take_url(unsafe { (wk().WKPageCopyCommittedURL)(page) }))
}

/// The script in a page saw a sign-in form, or one being sent.
unsafe extern "C" fn on_sign_in(message: Ref, listener: Ref, _info: *const c_void) {
    let wk = wk();
    // SAFETY: message and listener are live for this callback. The listener is retained for Reply,
    // which answers it once whatever happens below.
    let (reply, page, claimed, text) = unsafe {
        let reply = Reply((wk.WKRetain)(listener));
        let (frame, body) = ((wk.WKScriptMessageGetFrameInfo)(message), (wk.WKScriptMessageGetBody)(message));
        if frame.is_null() || body.is_null() || !(wk.WKFrameInfoGetIsMainFrame)(frame) || (wk.WKGetTypeID)(body) != (wk.WKStringGetTypeID)() {
            return;
        }
        let origin = (wk.WKFrameInfoCopySecurityOrigin)(frame);
        let (scheme, host, port) = (wk.take_string((wk.WKSecurityOriginCopyProtocol)(origin)), wk.take_string((wk.WKSecurityOriginCopyHost)(origin)), (wk.WKSecurityOriginGetPort)(origin));
        wk.release(origin);
        // An IPv6 host comes without its brackets.
        let host = if host.contains(':') && !host.starts_with('[') { format!("[{host}]") } else { host };
        let claimed = if port == 0 { format!("{scheme}://{host}") } else { format!("{scheme}://{host}:{port}") };
        (reply, (wk.WKFrameInfoGetPage)(frame), claimed, wk.read_string(body))
    };
    let text = Secret::new(text);
    let Some(id) = with_app(|a| a.tabs.iter().find(|t| !t.page.is_null() && t.page == page).map(|t| t.id)).flatten() else { return };
    let (what, typed) = text.text().split_once('\n').unwrap_or((text.text(), ""));
    if matches!(what, "asks" | "typing") {
        return stranger_asks(id, what, typed, reply);
    }
    // Both the address of the tab and the origin of the document must agree on the site. A page
    // locked in by its server's sandbox has no origin and gets nothing.
    let Some(site) = password_site(id).filter(|s| passwords::site(&claimed).as_ref() == Some(s)) else { return };
    let mut parts = text.text().splitn(4, '\n');
    let number = with_app(|a| {
        a.next_offer += 1;
        a.next_offer
    })
    .unwrap_or_default();
    let kind = parts.next().unwrap_or_default();
    with_tab(id, |t| match kind {
        "form" | "again" => t.form = Some(Form { site, reply, quiet: kind == "again" }),
        "noform" => t.form = None,
        "gone" => {
            if let Some(o) = t.offer.as_mut().filter(|o| o.site == site) {
                o.sent = true;
            }
        }
        "used" | "maybe" => {
            let change = parts.next() == Some("change");
            let (user, password) = (parts.next().unwrap_or_default().trim().to_string(), Secret::new(parts.next().unwrap_or_default().to_string()));
            let sent = kind == "used";
            match &mut t.offer {
                // The same once more: what the user may have typed in the bar stays.
                Some(o) if o.site == site && o.typed == user && o.password.text() == password.text() => o.sent |= sent,
                // A PIN or code asked for after the sign-in, not the password.
                Some(o) if o.site == site && o.sent && !o.typed.is_empty() && user.is_empty() && !change => {}
                _ => t.offer = Some(Offer { number, site, user: user.clone(), typed: user, password, change, at: Instant::now(), sent, known: None }),
            }
        }
        _ => {}
    });
    post_passwords(id);
}

/// The page of a tab asks for a password. A site that is neither well known nor known to the user gets a note, and
/// typing a password saved for another site there gets a warning. Nothing is held back.
fn stranger_asks(id: usize, what: &str, typed: &str, reply: Reply) {
    if what == "asks" {
        let page = with_tab(id, |t| (!t.asleep && !t.error && !t.is_new()).then_some(t.page)).flatten().filter(|p| !p.is_null());
        // SAFETY: page belongs to a live tab.
        let Some(host) = page.and_then(|p| crate::sites::stranger(&wk().take_url(unsafe { (wk().WKPageCopyCommittedURL)(p) }))) else { return };
        // Trouble with that file is told where passwords are filled in and saved.
        let _ = library::read_passwords();
        if library::knows(&host) {
            return;
        }
        reply.send("watch");
        let quiet = with_app(|a| a.noted.contains(&host)) == Some(true);
        with_tab(id, |t| t.stranger = Some(Stranger { host, reused: None, quiet, seen: None }));
    } else {
        let Some(host) = with_tab(id, |t| t.stranger.as_ref().map(|s| s.host.clone())).flatten() else { return };
        let reused = library::used_elsewhere(&host, typed);
        let noted = with_app(|a| a.noted.contains(&host)) == Some(true);
        let changed = with_tab(id, |t| {
            t.stranger.as_mut().is_some_and(|s| {
                let changed = s.reused != reused;
                if changed {
                    s.quiet = noted && reused.is_none();
                }
                s.reused = reused;
                changed
            })
        });
        if changed != Some(true) {
            return;
        }
    }
    post_passwords(id);
}

/// The user knows the site: it gets no more notes.
fn know_stranger() {
    let stranger = with_app(|a| {
        let i = a.tabs.active();
        a.tabs.get_mut(i)?.stranger.take()
    });
    show_login_bar();
    if let Some(Some(s)) = stranger
        && let Err(e) = library::now_known(&s.host)
    {
        notice(main_hwnd(), &format!("Crisp could not remember this site: {e}"));
    }
}

/// One message is enough however often the page speaks up before it is handled.
fn post_passwords(id: usize) {
    if with_tab(id, |t| std::mem::replace(&mut t.passwords_posted, true)) == Some(false) {
        // SAFETY: posting to our own window; the tab id travels in wParam.
        unsafe { PostMessageW(main_hwnd(), WM_PASSWORDS, id, 0) };
    }
}

/// Decides whether an offer to save is worth showing, then shows what there is for the tab.
fn passwords_changed(id: usize) {
    // Most pages have no sign-in form; the file is not opened for them.
    let wanted = with_tab(id, |t| {
        t.passwords_posted = false;
        t.form.is_some() || t.offer.is_some()
    }) == Some(true);
    let trouble = if wanted { library::read_passwords().err().unwrap_or_default() } else { String::new() };
    let is_news = with_app(|a| !trouble.is_empty() && std::mem::replace(&mut a.password_trouble, trouble.clone()) != trouble);
    if is_news == Some(true) {
        notice(main_hwnd(), &trouble);
    }
    // Taken out while it is checked: that asks Windows to open saved passwords.
    // With the file out of reach nothing is known, so nothing is offered until it is.
    if trouble.is_empty() && let Some(mut o) = with_tab(id, |t| t.offer.take()).flatten() {
        let worth = o.known.is_some() || !o.sent || {
            let found = library::worth_saving(&o.site, &o.user, &o.password, o.change);
            if let Some((user, known)) = found.clone() {
                (o.user, o.known) = (user, Some(known));
            }
            found.is_some()
        };
        with_tab(id, |t| {
            if worth && t.offer.is_none() {
                t.offer = Some(o);
            }
        });
    }
    if with_app(|a| a.tabs.get(a.tabs.active()).map(|t| t.id)).flatten() == Some(id) {
        show_login_bar();
    }
}

/// Shows, changes or hides the bar for the tab that is shown.
fn show_login_bar() {
    let site = with_app(|a| a.tabs.get(a.tabs.active()).and_then(|t| t.form.as_ref().filter(|f| !f.quiet).map(|f| f.site.clone()))).flatten();
    let users = site.as_deref().map(library::users).unwrap_or_default();
    let changed = with_app(|a| {
        let bar = a.c.login;
        let active = a.tabs.active();
        let t = a.tabs.get_mut(active)?;
        let offer = t.offer.as_ref().and_then(|o| Some((o, o.known?)));
        let before = window_text(bar.label);
        let stranger = t.stranger.as_ref().filter(|s| !s.quiet);
        let now = match (offer, site.as_deref()) {
            _ if t.danger.is_some() => {
                set_text(bar.label, "This site was not opened: it is on the list of dangerous sites.");
                set_text(bar.action, "Go back");
                set_text(bar.never, "Open it anyway");
                Some(Login::Danger)
            }
            _ if stranger.is_some_and(|s| s.reused.is_some()) => {
                let s = stranger?;
                let of = passwords::shown(s.reused.as_deref()?);
                set_text(bar.label, &format!("Careful: this is your password for {of}, but you are on {}.", s.host));
                set_text(bar.action, "Go back");
                set_text(bar.never, "I know this site");
                set_text(bar.close, "Close");
                Some(Login::Reused)
            }
            (Some((o, known)), _) => {
                let site = passwords::shown(&o.site);
                let label = if known { format!("Replace the saved password for {site}? User name:") } else { format!("Save this password for {site}? User name:") };
                // Only for another offer: the user may have corrected the name.
                if std::mem::replace(&mut a.offer_shown, o.number) != o.number {
                    set_text(bar.user, &o.user);
                }
                set_text(bar.label, &label);
                set_text(bar.action, if known { "Replace" } else { "Save" });
                set_text(bar.never, "Never for this site");
                set_text(bar.close, "Not now");
                Some(Login::Save)
            }
            (None, Some(site)) if !users.is_empty() => {
                let site = passwords::shown(site);
                let label = match users.as_slice() {
                    [u] if u.is_empty() => format!("There is a saved password for {site}."),
                    [u] => format!("There is a saved password for {u} on {site}."),
                    _ => format!("There are {} saved passwords for {site}.", users.len()),
                };
                set_text(bar.label, &label);
                set_text(bar.action, if users.len() == 1 { "Fill in" } else { "Fill in..." });
                set_text(bar.close, "Close");
                Some(Login::Fill)
            }
            _ if stranger.is_some() => {
                set_text(bar.label, &format!("Crisp does not know {}. Is that the site you want to give a password to?", stranger?.host));
                set_text(bar.action, "I know it");
                set_text(bar.close, "Close");
                Some(Login::Stranger)
            }
            _ => a.last_time.as_ref().map(|s| {
                let n = s.tabs.len();
                set_text(bar.label, &if n == 1 { "Open the tab from last time?".to_string() } else { format!("Open the {n} tabs from last time?") });
                set_text(bar.action, "Open");
                set_text(bar.close, "No");
                Login::Tabs
            }),
        };
        if now == Some(Login::Stranger) && let Some(s) = t.stranger.as_mut() {
            s.seen.get_or_insert_with(Instant::now);
        }
        let other = std::mem::replace(&mut a.login, now) != now;
        if other {
            a.login_since = Instant::now();
        }
        Some((other || now.is_some() && window_text(bar.label) != before, t.hwnd, now.is_some()))
    });
    if let Some(Some((true, view, bar))) = changed {
        if bar {
            leave_full_screen();
        }
        // What is hidden now must not keep the keyboard. Windows hands it to the main window, which cannot pass it on during layout().
        // SAFETY: plain queries, live windows.
        unsafe {
            let before = GetFocus();
            layout();
            if IsWindowVisible(before) == 0 && with_app(|a| a.c.login.all().contains(&before)) == Some(true) {
                SetFocus(view);
            }
        }
    }
}

/// The bar just came up, so a click was meant for what was there before.
fn bar_is_new() -> bool {
    const SETTLED: Duration = Duration::from_millis(500);
    with_app(|a| a.login_since.elapsed() < SETTLED) == Some(true)
}

/// The bar's first button, or Enter in its text box.
fn login_action() {
    if bar_is_new() {
        return;
    }
    match with_app(|a| a.login).flatten() {
        Some(Login::Save) => save_offer(),
        Some(Login::Fill) => fill_password(),
        Some(Login::Danger) => leave_danger(false),
        Some(Login::Stranger) => know_stranger(),
        Some(Login::Reused) => leave_page(),
        Some(Login::Tabs) => open_last_time(true),
        None => {}
    }
}

fn save_offer() {
    let Some((id, user, mut offer)) = with_app(|a| {
        let i = a.tabs.active();
        let user = window_text(a.c.login.user).trim().to_string();
        let t = a.tabs.get_mut(i)?;
        Some((t.id, user, t.offer.take()?))
    })
    .flatten() else {
        return;
    };
    let replace = offer.known == Some(true) && user == offer.user;
    let mut saved = library::save_password(&offer.site, &user, &offer.password, replace);
    // Not what the bar said: the name was changed to one that has a password, or another window saved it.
    if saved == Ok(false) && ask::confirm(main_hwnd(), &format!("There is a password for {user} on {} already. Replace it?", passwords::shown(&offer.site)), "Replace", "Cancel") {
        saved = library::save_password(&offer.site, &user, &offer.password, true);
    }
    if saved != Ok(true) {
        // Kept, so nothing typed is lost and it can be tried again.
        offer.at = Instant::now();
        with_tab(id, |t| {
            t.offer.get_or_insert(offer);
        });
    }
    if let Err(e) = saved {
        notice(main_hwnd(), &e);
    }
    show_login_bar();
}

/// The bar's Close or Not now.
fn dismiss_login() {
    if with_app(|a| a.login).flatten() == Some(Login::Tabs) {
        return open_last_time(false);
    }
    with_app(|a| {
        let (i, login) = (a.tabs.active(), a.login);
        let Some(t) = a.tabs.get_mut(i) else { return };
        match login {
            Some(Login::Save) => t.offer = None,
            Some(Login::Stranger | Login::Reused) => {
                if let Some(s) = t.stranger.as_mut() {
                    s.quiet = true;
                    a.noted.push(s.host.clone());
                }
            }
            _ => {
                if let Some(f) = t.form.as_mut() {
                    f.quiet = true;
                }
            }
        }
    });
    show_login_bar();
}

/// The bar's second button.
fn login_other() {
    match with_app(|a| a.login).flatten() {
        Some(Login::Save) => never_save(),
        Some(Login::Danger) if !bar_is_new() => leave_danger(true),
        Some(Login::Reused) if !bar_is_new() => know_stranger(),
        _ => {}
    }
}

fn never_save() {
    let site = with_app(|a| {
        let i = a.tabs.active();
        a.tabs.get_mut(i)?.offer.take().map(|o| o.site)
    });
    if let Some(Some(site)) = site
        && let Err(e) = library::never_ask(&site)
    {
        notice(main_hwnd(), &e);
    }
    show_login_bar();
}

/// Fills the form of the tab that is shown, after a click or the shortcut. With more than one login
/// for the site a menu asks which.
fn fill_password() {
    let Some((id, site)) = with_app(|a| a.tabs.get(a.tabs.active()).and_then(|t| t.form.as_ref().map(|f| (t.id, f.site.clone())))).flatten() else { return };
    let users = library::users(&site);
    let user = match users.as_slice() {
        [] => return,
        [one] => one.clone(),
        many => match choose_user(many) {
            Some(i) => many[i].clone(),
            None => return,
        },
    };
    let Some(password) = library::password(&site, &user) else {
        return notice(main_hwnd(), "Windows cannot open this password at the moment. It was left as it is.");
    };
    // The menu can stay open for a while: the tab must still be shown, at the same site.
    let shown = with_app(|a| a.tabs.get(a.tabs.active()).map(|t| t.id)).flatten();
    if shown != Some(id) || password_site(id).as_ref() != Some(&site) {
        return;
    }
    let Some((form, view)) = with_tab(id, |t| t.form.take().map(|f| (f, t.hwnd))).flatten() else { return };
    if form.site == site {
        let answer = Secret::new(format!("{site}\n{user}\n{}", password.text()));
        form.reply.send(answer.text());
        // SAFETY: live view window.
        unsafe { SetFocus(view) };
    }
    show_login_bar();
}

fn choose_user(users: &[String]) -> Option<usize> {
    const TPM_BOTTOMALIGN: u32 = 0x20;
    const TPM_RETURNCMD: u32 = 0x100;
    let (hwnd, bar) = with_app(|a| (a.hwnd, a.c.login))?;
    let mut rc = RECT::default();
    // SAFETY: the menu is created, shown and destroyed here; its texts outlive AppendMenuW.
    let chosen = unsafe {
        let m = CreatePopupMenu();
        for (i, u) in users.iter().enumerate() {
            let text = wide(if u.is_empty() { "(no user name)".to_string() } else { u.replace('&', "&&") });
            AppendMenuW(m, MF_STRING, i + 1, text.as_ptr());
        }
        let at = if IsWindowVisible(bar.action) != 0 { bar.action } else { hwnd };
        GetWindowRect(at, &mut rc);
        let (y, flags) = if at == hwnd { (rc.bottom, TPM_BOTTOMALIGN) } else { (rc.top, TPM_BOTTOMALIGN) };
        let n = TrackPopupMenu(m, flags | TPM_RETURNCMD, rc.left, y, 0, hwnd, std::ptr::null());
        DestroyMenu(m);
        n
    };
    usize::try_from(chosen).ok()?.checked_sub(1).filter(|&i| i < users.len())
}

/// Zooms the page shown: one level up or down, or back to 100%.
fn zoom(up: Option<bool>) {
    let shown = with_app(|a| a.tabs.get(a.tabs.active()).map(|t| t.page)).flatten().filter(|p| !p.is_null());
    if let Some((page, viewer)) = shown.and_then(|p| pdf::viewer(p, std::ptr::null()).map(|v| (p, v))) {
        return pdf::zoom(page, viewer, up);
    }
    let Some((page, percent)) = with_app(|a| {
        let i = a.tabs.active();
        let t = a.tabs.get_mut(i)?;
        t.zoom = up.map_or(100, |up| keys::zoom_step(t.zoom, up));
        Some((t.page, t.zoom))
    })
    .flatten() else {
        return;
    };
    // SAFETY: page is the live active page.
    unsafe { (wk().WKPageSetPageZoomFactor)(page, percent as f64 / 100.0) };
    update_chrome();
}

/// The Menu button's list. Choosing an entry sends its WM_COMMAND, as a button would.
fn show_menu(by_keyboard: bool) {
    leave_full_screen();
    const TPM_RIGHTALIGN: u32 = 8;
    const THEME: u16 = u16::MAX;
    let Some((hwnd, button, new, closed)) = with_app(|a| (a.hwnd, a.c.menu, a.tabs.get(a.tabs.active()).is_some_and(Tab::is_new), !a.closed.is_empty())) else { return };
    let (url, blocks) = with_app(|a| (a.tabs.get(a.tabs.active()).map(|t| t.url.clone()).unwrap_or_default(), !a.block.lists.is_empty())).unwrap_or_default();
    let (can_block, ads) = (blocks && crate::sites::site(&url).is_some(), ads_allowed(&url));
    let (reopen, keeps) = (settings::load(&profile()).reopen_tabs, library::keeps());
    let entries = [
        (ID_NEW_TAB, "New tab\tCtrl+T"),
        (ID_CLOSE_TAB, "Close tab\tCtrl+W"),
        (ID_REOPEN_TAB, "Reopen closed tab\tCtrl+Shift+T"),
        (ID_TABS_AT_START, "Open the tabs from last time at every start"),
        (0, ""),
        (ID_FIND, "Find in page...\tCtrl+F"),
        (ID_PRINT, "Print...\tCtrl+P"),
        (ID_SAVE_PAGE, "Save page as...\tCtrl+S"),
        (ID_SAVE_PDF, "Save as PDF..."),
        (0, ""),
        (ID_ZOOM_IN, "Zoom in\tCtrl++"),
        (ID_ZOOM_OUT, "Zoom out\tCtrl+-"),
        (ID_ZOOM_RESET, "Actual size\tCtrl+0"),
        (ID_FULL_SCREEN, "Full screen\tF11"),
        (0, ""),
        (ID_BOOKMARK_PAGE, "Bookmark this page...\tCtrl+D"),
        (ID_BOOKMARKS, "Bookmarks\tCtrl+Shift+O"),
        (ID_HISTORY, "History\tCtrl+H"),
        (ID_DOWNLOADS, "Downloads\tCtrl+J"),
        (ID_PASSWORDS, "Passwords"),
        (0, ""),
        (ID_BLOCK_ADS, "Block ads on this site"),
        (ID_PRIVACY, "Privacy dashboard\tCtrl+Shift+D"),
        (ID_DELETE_DATA, "Delete browsing data...\tCtrl+Shift+Del"),
        (0, ""),
        (THEME, "Theme"),
        (0, ""),
        (ID_RELOAD, "Reload or stop\tF5"),
    ];
    let mut rc = RECT::default();
    // SAFETY: the menu is created, shown and destroyed here; its texts outlive AppendMenuW.
    unsafe {
        let (m, themes) = (CreatePopupMenu(), CreatePopupMenu());
        for (id, (_, name)) in (ID_THEMES..).zip(THEMES) {
            let name = wide(name);
            AppendMenuW(themes, MF_STRING, id as usize, name.as_ptr());
        }
        let now = ID_THEMES as u32 + THEMES.iter().position(|t| t.0 == theme::choice()).unwrap_or(0) as u32;
        CheckMenuRadioItem(themes, ID_THEMES as u32, ID_THEMES as u32 + THEMES.len() as u32 - 1, now, 0);
        for (id, text) in entries {
            let text = wide(text);
            let (flags, id) = match id {
                0 => (MF_SEPARATOR, 0),
                // The menu takes over the list of themes and destroys it.
                THEME => (MF_POPUP, themes as usize),
                ID_RELOAD | ID_PRINT | ID_SAVE_PAGE | ID_SAVE_PDF if new => (MF_GRAYED, id as usize),
                ID_REOPEN_TAB if !closed => (MF_GRAYED, id as usize),
                // Without history nothing is written down that could be opened.
                ID_TABS_AT_START if !keeps => (MF_GRAYED, id as usize),
                ID_TABS_AT_START if reopen => (MF_CHECKED, id as usize),
                ID_BLOCK_ADS if !can_block => (MF_GRAYED, id as usize),
                ID_BLOCK_ADS if !ads => (MF_CHECKED, id as usize),
                _ => (MF_STRING, id as usize),
            };
            AppendMenuW(m, flags, id, text.as_ptr());
        }
        GetWindowRect(button, &mut rc);
        if by_keyboard {
            // Chooses the first entry once the menu is up.
            PostMessageW(hwnd, WM_KEYDOWN, VK_DOWN as usize, 0);
        }
        TrackPopupMenu(m, TPM_RIGHTALIGN, rc.right, rc.bottom, 0, hwnd, std::ptr::null());
        DestroyMenu(m);
    }
}

fn open_downloads() {
    leave_full_screen();
    if let Some(scale) = with_app(|a| a.scale) {
        downloads::open(scale);
    }
}

fn open_library(view: View) {
    leave_full_screen();
    if let Some(scale) = with_app(|a| a.scale) {
        library::open(view, scale);
    }
}

fn bookmark_page() {
    let Some((page, title)) = with_app(|a| a.tabs.get(a.tabs.active()).map(|t| (t.page, t.title.clone()))).flatten() else { return };
    let wk = wk();
    // SAFETY: page is the live active page.
    let url = wk.take_url(unsafe { (wk.WKPageCopyCommittedURL)(page) });
    library::bookmark_page(&url, &title);
}

/// Opens an address from the Bookmarks or History window: in a new tab, or in this one when it is
/// still empty.
pub fn open_page(url: &str) {
    let empty = with_app(|a| {
        let i = a.tabs.active();
        let t = a.tabs.get_mut(i).filter(|t| t.url.is_empty() && !t.loading)?;
        t.url = url.to_string();
        Some(t.page)
    })
    .flatten();
    match empty {
        Some(page) => load(page, url),
        None => {
            open_tab(None, None, Some(url), true);
        }
    }
    // SAFETY: our own live window.
    unsafe { SetForegroundWindow(main_hwnd()) };
    update_chrome();
}

/// The address box was typed in: shows matching pages from history and bookmarks.
fn suggest_pages() {
    let Some((hwnd, address, font)) = with_app(|a| (a.hwnd, a.c.address, a.font)) else { return };
    // SAFETY: plain query.
    if unsafe { GetFocus() } == address {
        suggest::show(hwnd, address, font, library::suggestions(&window_text(address)));
    }
}

fn go_to_suggestion(url: &str) {
    let Some(address) = with_app(|a| a.c.address) else { return };
    suggest::hide();
    with_app(|_| set_text(address, url));
    navigate_from_address();
}

/// Refreshes what shows downloads, and keeps doing so while there is something to show.
fn downloads_changed() {
    let busy = downloads::status_note().is_some();
    // SAFETY: our own live window.
    unsafe {
        if busy {
            SetTimer(main_hwnd(), TIMER_DOWNLOADS, 500, std::ptr::null());
        } else {
            KillTimer(main_hwnd(), TIMER_DOWNLOADS);
        }
    }
    downloads::refresh();
    update_chrome();
}

/// A page failed before anything was shown (refused certificate, unknown host, no answer):
/// show Crisp's error page in its place, with the failed address kept for Back and Reload.
unsafe extern "C" fn on_load_failed(page: Ref, _navigation: Ref, error: Ref, _user_data: Ref, info: *const c_void) {
    let wk = wk();
    // SAFETY: error is live for this callback; copied strings and URLs are released by take_*.
    let (domain, code, url) = unsafe { (wk.take_string((wk.WKErrorCopyDomain)(error)), (wk.WKErrorGetErrorCode)(error), wk.take_url((wk.WKErrorCopyFailingURL)(error))) };
    let Some(failure) = security::classify(&domain, code) else { return };
    let (_, html) = security::error_page(failure, &url, &domain, code);
    let id = info as usize;
    with_app(|a| {
        if let Some(t) = a.tabs.position(|t| t.id == id).and_then(|i| a.tabs.get_mut(i)) {
            t.error_pending = true;
            t.danger = None;
        }
    });
    load_notice(page, &html, &url);
}

unsafe extern "C" fn on_commit(page: Ref, _navigation: Ref, _user_data: Ref, info: *const c_void) {
    let id = info as usize;
    let mut replaced = false;
    // SAFETY: page is live for this callback, and its main frame with it.
    let shows_pdf = pdf::is_pdf(&wk().take_string(unsafe { (wk().WKFrameCopyMIMEType)((wk().WKPageGetMainFrame)(page)) }));
    let mut factor = None;
    with_app(|a| {
        if let Some(t) = a.tabs.position(|t| t.id == id).and_then(|i| a.tabs.get_mut(i)) {
            // A PDF zooms by itself; stretched, its pages would be blurred.
            factor = (t.zoom != 100 && (t.pdf || shows_pdf)).then(|| if shows_pdf { 1.0 } else { t.zoom as f64 / 100.0 });
            t.pdf = shows_pdf;
            t.error = std::mem::take(&mut t.error_pending);
            let was = std::mem::replace(&mut t.new, t.new_pending);
            t.new_pending = false;
            replaced = was && !t.new;
            t.committed = true;
            t.no_downloads = false;
            t.fresh = true;
            t.has_files = false;
            // The document that asked is gone.
            t.form = None;
            t.blocked_part = None;
            if !t.error {
                t.danger = None;
            }
            // Its note counts as shown only if there was time to read it.
            if let Some(s) = t.stranger.take().filter(|s| s.seen.is_some_and(|at| at.elapsed() > TIME_TO_READ)) {
                a.noted.push(s.host);
            }
            match &mut t.offer {
                Some(o) if o.at.elapsed() > OFFER_TIME => t.offer = None,
                Some(o) => o.sent = true,
                None => {}
            }
        }
        // The matches counted were on the page that is gone.
        if a.tabs.get(a.tabs.active()).is_some_and(|t| t.id == id) {
            set_text(a.c.find.count, "");
        }
    });
    if let Some(f) = factor {
        // SAFETY: page is live for this callback.
        unsafe { (wk().WKPageSetPageZoomFactor)(page, f) };
    }
    post_passwords(id);
    // SAFETY: posting to our own window; the tab id travels in wParam.
    unsafe {
        PostMessageW(main_hwnd(), WM_TAB_STATE, id, STATE_CHANGED);
        if fullscreen::is_on() {
            PostMessageW(main_hwnd(), WM_FULL_SCREEN_OVER, id, 1);
        }
        if replaced {
            PostMessageW(main_hwnd(), WM_NEW_TAB_PAGE, id, 0);
        }
    }
}

const STATE_CHANGED: isize = 0;
const LOADING_TOGGLED: isize = 1;

unsafe extern "C" fn on_state(info: *const c_void) {
    // SAFETY: posting to our own window; the tab id travels in wParam.
    unsafe { PostMessageW(main_hwnd(), WM_TAB_STATE, info as usize, STATE_CHANGED) };
}

unsafe extern "C" fn on_loading(info: *const c_void) {
    // SAFETY: as above.
    unsafe { PostMessageW(main_hwnd(), WM_TAB_STATE, info as usize, LOADING_TOGGLED) };
}

unsafe extern "C" fn on_close(_page: Ref, info: *const c_void) {
    // SAFETY: as above.
    unsafe { PostMessageW(main_hwnd(), WM_TAB_CLOSE, info as usize, 0) };
}

/// window.open and target=_blank links: open a tab with WebKit's configuration and return
/// the new page with a +1 reference, as WebKit expects.
unsafe extern "C" fn on_create_page(_page: Ref, config: Ref, action: Ref, _features: Ref, info: *const c_void) -> Ref {
    // SAFETY: action is live for this callback.
    let clicked = unsafe { (wk().WKNavigationActionHasUnconsumedUserGesture)(action) };
    let page = open_tab(Some(config), Some(info as usize), None, true);
    if page.is_null() {
        return page;
    }
    with_app(|a| {
        if let Some(t) = a.tabs.position(|t| t.page == page).and_then(|i| a.tabs.get_mut(i)) {
            t.from_click = clicked;
        }
    });
    // SAFETY: page is live; WebKit takes ownership of this reference.
    unsafe { (wk().WKRetain)(page) }
}

/// Who a message box is from. `origin` must be live.
fn site_of(origin: Ref) -> String {
    let wk = wk();
    // SAFETY: origin is live for the callback it came with; copied strings are released.
    let (scheme, host, port) = unsafe { (wk.take_string((wk.WKSecurityOriginCopyProtocol)(origin)), wk.take_string((wk.WKSecurityOriginCopyHost)(origin)), (wk.WKSecurityOriginGetPort)(origin)) };
    match (scheme.as_str(), port) {
        ("http" | "https", 0) if !host.is_empty() => host,
        ("http" | "https", _) if !host.is_empty() => format!("{host}:{port}"),
        _ => "this page".to_string(),
    }
}

/// Tab went past the last thing on the page (forward) or Shift+Tab past the first.
unsafe extern "C" fn on_take_focus(_page: Ref, direction: u32, _info: *const c_void) {
    // SAFETY: posting to our own window.
    unsafe { PostMessageW(main_hwnd(), WM_TAKE_FOCUS, (direction == 1) as usize, 0) };
}

unsafe extern "C" fn on_alert(_page: Ref, text: Ref, _frame: Ref, origin: Ref, listener: Ref, _info: *const c_void) {
    let wk = wk();
    ask::page_box(&format!("Message from {}", site_of(origin)), &wk.read_string(text), false);
    // SAFETY: listener is live for this callback.
    unsafe { (wk.WKPageRunJavaScriptAlertResultListenerCall)(listener) };
}

unsafe extern "C" fn on_confirm(_page: Ref, text: Ref, _frame: Ref, origin: Ref, listener: Ref, _info: *const c_void) {
    let wk = wk();
    let ok = ask::page_box(&format!("Question from {}", site_of(origin)), &wk.read_string(text), true);
    // SAFETY: listener is live for this callback.
    unsafe { (wk.WKPageRunJavaScriptConfirmResultListenerCall)(listener, ok) };
}

unsafe extern "C" fn on_prompt(_page: Ref, text: Ref, default: Ref, _frame: Ref, origin: Ref, listener: Ref, _info: *const c_void) {
    let wk = wk();
    let answer = ask::ask(main_hwnd(), &format!("Question from {}", site_of(origin)), &wk.read_string(text), &[Field::text("", &wk.read_string(default))]);
    let answer = answer.map_or(std::ptr::null(), |a| wk.string(&a[0]));
    // SAFETY: listener is live for this callback; a null string means Cancel.
    unsafe { (wk.WKPageRunJavaScriptPromptResultListenerCall)(listener, answer) };
    wk.release(answer);
}

/// The page calls print(). It stands still until this returns.
unsafe extern "C" fn on_print(page: Ref, frame: Ref, info: *const c_void) {
    let id = info as usize;
    // A page in the background does not get to open a window over another one.
    let shown = with_app(|a| a.tabs.get(a.tabs.active()).is_some_and(|t| t.id == id)) == Some(true);
    // SAFETY: page is live for this callback.
    let title = wk().take_string(unsafe { (wk().WKPageCopyTitle)(page) });
    // The viewer could not put pages on paper while its process waits for this.
    if shown && let Some(what) = Printed::new_pdf(page, frame, &title) {
        with_app(|a| a.print_next = Some(what));
        // SAFETY: posting to our own window.
        unsafe { PostMessageW(main_hwnd(), WM_PRINT_PDF, 0, 0) };
        return;
    }
    let Some(_turn) = Turn::take().filter(|_| shown) else { return };
    if let Some(what) = Printed::new(page, Some(frame), &title) {
        print::print(&what);
    }
}

/// The page to print or save, or None when there is nothing to.
fn page_to_print() -> Option<(Ref, String, String)> {
    with_app(|a| a.tabs.get(a.tabs.active()).filter(|t| !t.is_new() && !t.page.is_null() && t.committed).map(|t| (t.page, t.title.clone(), t.url.clone()))).flatten()
}

fn print_page() {
    let Some((_turn, (page, title, _))) = Turn::take().zip(page_to_print()) else { return };
    if let Some(what) = Printed::new_pdf(page, std::ptr::null(), &title).or_else(|| Printed::new(page, None, &title)) {
        print::print(&what);
    }
}

/// A page called print() on a PDF it shows.
fn print_next() {
    let Some(what) = with_app(|a| a.print_next.take()).flatten() else { return };
    let shown = with_app(|a| a.tabs.get(a.tabs.active()).is_some_and(|t| t.page == what.page())) == Some(true);
    if let Some(_turn) = Turn::take().filter(|_| shown) {
        print::print(&what);
    }
}

fn save_page(only_pdf: bool) {
    let Some((_turn, (page, title, url))) = Turn::take().zip(page_to_print()) else { return };
    let Some(what) = Printed::new(page, None, &title) else { return };
    // SAFETY: the page is live, and its main frame with it.
    let mime = wk().take_string(unsafe { (wk().WKFrameCopyMIMEType)((wk().WKPageGetMainFrame)(page)) });
    savepage::save(what, page, &mime, &title, &url, only_pdf);
}

/// Ctrl+P or Ctrl+S in the page. Web apps have uses of their own for these, so the page gets them first.
fn offer_key(msg: &MSG, action: Action) -> bool {
    const REPEATED: isize = 1 << 30;
    let id = match action {
        Action::Print => ID_PRINT,
        Action::SavePage => ID_SAVE_PAGE,
        _ => return false,
    };
    if msg.lParam & REPEATED != 0 || !active_page().is_some_and(|(_, view)| msg.hwnd == view) {
        return false;
    }
    with_app(|a| a.offered_key = (msg.time, id)).is_some()
}

/// The page had no use for a key.
unsafe extern "C" fn on_unused_key(_page: Ref, event: *const c_void, _info: *const c_void) {
    if event.is_null() {
        return;
    }
    // SAFETY: on Windows this is the MSG the page was given.
    let msg = unsafe { &*(event as *const MSG) };
    if msg.message != WM_KEYDOWN {
        return;
    }
    let id = with_app(|a| (a.offered_key.0 == msg.time && a.offered_key.1 != 0).then(|| std::mem::take(&mut a.offered_key).1)).flatten();
    if let Some(id) = id {
        // SAFETY: posting to our own window.
        unsafe { PostMessageW(main_hwnd(), WM_COMMAND, id as usize, 0) };
    }
}

fn active_page() -> Option<(Ref, HWND)> {
    with_app(|a| a.tabs.get(a.tabs.active()).map(|t| (t.page, t.hwnd))).flatten()
}

fn select_tab(i: usize) {
    let wk = wk();
    leave_full_screen();
    close_find();
    wake_tab(i);
    let Some((old, new)) = with_app(|a| {
        let was = a.tabs.active();
        let old = a.tabs.get(was).map(|t| (t.view, t.hwnd));
        if !a.tabs.select(i) {
            return None;
        }
        if was != i
            && let Some(t) = a.tabs.get_mut(was)
        {
            t.left_at = Instant::now();
        }
        let t = a.tabs.get(i)?;
        // SAFETY: tab control is live.
        unsafe { SendMessageW(a.c.tabs, TCM_SETCURSEL, i, 0) };
        Some((old, (t.view, t.hwnd)))
    })
    .flatten() else {
        return;
    };
    // SAFETY: views and windows are live tabs.
    unsafe {
        if let Some((view, hwnd)) = old
            && hwnd != new.1
            && !hwnd.is_null()
        {
            ShowWindow(hwnd, SW_HIDE);
            (wk.WKViewSetIsInWindow)(view, false);
        }
        (wk.WKViewSetIsInWindow)(new.0, true);
        ShowWindow(new.1, SW_SHOW);
    }
    layout();
    update_chrome();
    show_address();
    // SAFETY: new.1 is the active view window.
    unsafe { SetFocus(new.1) };
}

/// Another tab is shown: its address replaces what was typed for the last one.
fn show_address() {
    suggest::hide();
    with_app(|a| {
        if let Some(t) = a.tabs.get(a.tabs.active()) {
            set_text(a.c.address, &t.url);
        }
    });
    show_login_bar();
}

/// `keep`: the user closed it, so it can be opened again.
fn close_tab(i: usize, keep: bool) {
    let wk = wk();
    leave_full_screen();
    if with_app(|a| a.tabs.active()) == Some(i) {
        close_find();
    }
    let Some((tab, now_empty, active)) = with_app(|a| {
        let tab = a.tabs.close(i)?;
        // SAFETY: tab control is live.
        unsafe { SendMessageW(a.c.tabs, TCM_DELETEITEM, i, 0) };
        Some((tab, a.tabs.is_empty(), a.tabs.active()))
    })
    .flatten() else {
        return;
    };
    let keep = keep && !tab.url.is_empty() && !tab.is_new();
    // SAFETY: as in put_to_sleep. Destroying the view window closes its page (WebView::closeInternal);
    // then our reference to the view is dropped. A sleeping tab only has its saved history.
    let session = unsafe {
        if tab.asleep {
            tab.session
        } else {
            let session = if keep { (wk.WKPageCopySessionState)(tab.page, std::ptr::without_provenance::<c_void>(1), std::ptr::null()) } else { std::ptr::null() };
            DestroyWindow(tab.hwnd);
            wk.release(tab.view);
            session
        }
    };
    let gone = if keep {
        with_app(|a| {
            a.closed.push(Closed { session, url: tab.url.clone(), title: tab.title.clone(), zoom: tab.zoom, at: i });
            (a.closed.len() > MAX_CLOSED).then(|| a.closed.remove(0).session)
        })
        .flatten()
        .unwrap_or(std::ptr::null())
    } else {
        session
    };
    wk.release(gone);
    tabs_changed();
    if now_empty {
        // SAFETY: closing the main window ends the message loop.
        unsafe { PostMessageW(main_hwnd(), WM_CLOSE, 0, 0) };
    } else {
        show_only(active);
    }
}

/// Shows tab `i` after a close, where the previous active view no longer exists.
fn show_only(i: usize) {
    let wk = wk();
    wake_tab(i);
    let Some((view, hwnd)) = with_app(|a| {
        a.tabs.select(i);
        // SAFETY: tab control is live.
        unsafe { SendMessageW(a.c.tabs, TCM_SETCURSEL, i, 0) };
        a.tabs.get(i).map(|t| (t.view, t.hwnd))
    })
    .flatten() else {
        return;
    };
    // SAFETY: live view and window.
    unsafe {
        (wk.WKViewSetIsInWindow)(view, true);
        ShowWindow(hwnd, SW_SHOW);
    }
    layout();
    update_chrome();
    show_address();
    // SAFETY: live window.
    unsafe { SetFocus(hwnd) };
}

fn layout() {
    with_app(|a| {
        let s = a.scale;
        let px = |v: f64| (v * s).round() as i32;
        let rc = frame::client(a.hwnd);
        let mut sb = RECT::default();
        // SAFETY: all handles are live children of the main window.
        unsafe {
            SendMessageW(a.c.status, WM_SIZE, 0, 0);
            // Part 0: the connection label, read by the test scripts with WM_GETTEXT.
            let parts = [px(130.0), -1];
            SendMessageW(a.c.status, SB_SETPARTS, parts.len(), parts.as_ptr() as isize);
            GetWindowRect(a.c.status, &mut sb);
            let status_h = sb.bottom - sb.top;
            let (w, h) = (rc.right, rc.bottom);
            // Over the whole screen: only the page, and with F11 the bars that were opened.
            let (full, bars) = (fullscreen::is_on(), fullscreen::page().is_none());
            let c = &a.c;
            for hw in [c.back, c.forward, c.reload, c.address, c.go, c.new_tab, c.close_tab, c.privacy, c.menu, c.tabs, c.status] {
                ShowWindow(hw, if full { SW_HIDE } else { SW_SHOW });
            }
            let status_h = if full { 0 } else { status_h };
            let (pad, bh, top) = (px(3.0), px(24.0), rc.top + px(4.0));
            let mut x = pad;
            for (hw, width) in [(a.c.back, 52.0), (a.c.forward, 62.0), (a.c.reload, 58.0)] {
                MoveWindow(hw, x, top, px(width), bh, 1);
                x += px(width) + pad;
            }
            let right_w = px(36.0) + px(68.0) + px(72.0) + px(58.0) + px(50.0) + pad * 5;
            let addr_w = (w - x - right_w - pad).max(px(80.0));
            MoveWindow(a.c.address, x, top, addr_w, bh, 1);
            x += addr_w + pad;
            for (hw, width) in [(a.c.go, 36.0), (a.c.new_tab, 68.0), (a.c.close_tab, 72.0), (a.c.privacy, 58.0), (a.c.menu, 50.0)] {
                MoveWindow(hw, x, top, px(width), bh, 1);
                x += px(width) + pad;
            }
            let tabs_y = top + bh + pad;
            // The tabs are as tall as their text needs; under them is the line the page hangs from.
            let mut tab = RECT::default();
            let known = SendMessageW(a.c.tabs, TCM_GETITEMRECT, 0, &mut tab as *mut _ as isize) != 0;
            let tabs_h = if known { tab.bottom + px(3.0) } else { px(24.0) };
            MoveWindow(a.c.tabs, 0, tabs_y, w, tabs_h, 1);
            let view_y = if full { 0 } else { tabs_y + tabs_h };
            let (finding, asking) = (a.finding && bars, a.login.is_some() && bars);
            let find_h = if finding { bh + 2 * pad } else { 0 };
            let login_h = if asking { bh + 2 * pad } else { 0 };
            let view_h = (h - view_y - status_h - find_h - login_h).max(0);
            // The text of the login bar takes what the rest leaves.
            let y = view_y + view_h + pad;
            let (b, save, other) = (a.c.login, a.login == Some(Login::Save), matches!(a.login, Some(Login::Danger | Login::Reused)));
            let mut x = pad;
            let rest: i32 = [(166.0, save), (64.0, true), (122.0, save || other), (64.0, a.login != Some(Login::Danger))].iter().map(|&(v, on)| if on { px(v) + pad } else { 0 }).sum();
            let widest = ask::text_size(a.hwnd, a.font, &window_text(b.label), i32::MAX / 2).0 + px(4.0);
            let label_w = widest.min(w - rest - 2 * pad).max(px(40.0));
            for (hw, width, on, drop) in [(b.label, label_w, true, px(5.0)), (b.user, px(166.0), save, 0), (b.action, px(64.0), true, 0), (b.never, px(122.0), save || other, 0), (b.close, px(64.0), a.login != Some(Login::Danger), 0)] {
                let on = on && asking;
                let at = if hw == b.close { x.max(w - width - pad) } else { x };
                MoveWindow(hw, at, y + drop, width, bh - drop, 1);
                ShowWindow(hw, if on { SW_SHOW } else { SW_HIDE });
                if on {
                    x += width + pad;
                }
            }
            let (mut x, y) = (pad, view_y + view_h + login_h + pad);
            let b = a.c.find;
            for (hw, width, text) in [(b.label, 30.0, true), (b.text, 240.0, false), (b.next, 52.0, false), (b.previous, 64.0, false), (b.count, 170.0, true), (b.close, 52.0, false)] {
                // Text sits lower than a button of the same height draws it.
                let drop = if text { px(5.0) } else { 0 };
                // Close stands at the far end, away from the buttons used over and over.
                let at = if hw == b.close { x.max(w - px(width) - pad) } else { x };
                MoveWindow(hw, at, y + drop, px(width), bh - drop, 1);
                ShowWindow(hw, if finding { SW_SHOW } else { SW_HIDE });
                x += px(width) + pad;
            }
            if let Some(t) = a.tabs.get(a.tabs.active()) {
                MoveWindow(t.hwnd, 0, view_y, w, view_h, 1);
            }
        }
    });
}

/// Copies the active tab's state into the toolbar, status bar and window title.
fn update_chrome() {
    // A button that is switched off cannot keep the keyboard.
    let stuck = with_app(|a| {
        let t = a.tabs.get(a.tabs.active())?;
        // SAFETY: plain query.
        let focus = unsafe { GetFocus() };
        let off = [(a.c.back, t.can_back), (a.c.forward, t.can_forward), (a.c.reload, !t.is_new())];
        off.iter().any(|&(h, on)| h == focus && !on).then_some(t.hwnd)
    });
    if let Some(view) = stuck.flatten() {
        // SAFETY: live view window.
        unsafe { SetFocus(view) };
    }
    with_app(|a| {
        let Some(t) = a.tabs.get(a.tabs.active()) else { return };
        // SAFETY: all handles are live children of the main window.
        unsafe {
            if GetFocus() != a.c.address {
                set_text(a.c.address, &t.url);
            }
            EnableWindow(a.c.back, t.can_back as i32);
            EnableWindow(a.c.forward, t.can_forward as i32);
            EnableWindow(a.c.reload, !t.is_new() as i32);
            set_text(a.c.reload, if t.loading && !t.is_new() { "Stop" } else { "Reload" });
            let mut status = Vec::new();
            if !a.block.ready {
                status.push("Loading filter lists...".to_string());
            } else if !t.is_new() {
                status.push(if t.loading { format!("Loading {:.0}%", t.progress * 100.0) } else { "Done".to_string() });
            }
            if t.zoom != 100 && !t.pdf {
                status.push(format!("Zoom {}%", t.zoom));
            }
            status.extend(dashboard::weak());
            status.extend(downloads::status_note());
            status.extend(t.blocked_part.as_ref().map(|n| format!("Left out a part of this page: {n} is a dangerous site")));
            if a.block.ready && !a.block.note.is_empty() {
                let ads = !a.block.lists.is_empty() && crate::sites::site(&t.url).is_some_and(|s| a.ads_allowed.contains(&s));
                status.push(if ads { "Ads allowed on this site".to_string() } else { a.block.note.clone() });
            }
            let asleep = (0..).map_while(|i| a.tabs.get(i)).filter(|t| t.asleep).count();
            if asleep > 0 {
                status.push(format!("{asleep} {} asleep", if asleep == 1 { "tab" } else { "tabs" }));
            }
            let now = crate::update::now_unix();
            let old_list = || crate::update::old_list_note(now);
            status.extend(crate::update::age_note(crate::update::built_unix(), now).or_else(old_list));
            let ws = wide(status.join("    "));
            SendMessageW(a.c.status, SB_SETTEXTW, 1, ws.as_ptr() as isize);
            let connection = wide(Connection::for_url(&t.url, t.error).label());
            SendMessageW(a.c.status, SB_SETTEXTW, 0, connection.as_ptr() as isize);
            let title = if t.title.is_empty() { "Crisp".to_string() } else { format!("{} - Crisp", t.title) };
            set_text(a.hwnd, &title);
        }
    });
}

fn refresh_tab(id: usize, toggled_loading: bool) {
    let wk = wk();
    let Some(page) = with_app(|a| a.tabs.position(|t| t.id == id).and_then(|i| a.tabs.get(i)).map(|t| t.page)).flatten() else {
        return;
    };
    // A message from a tab that has gone to sleep since.
    if page.is_null() {
        return;
    }
    if toggled_loading {
        dashboard::look_for_weak(main_hwnd() as usize, WM_WEAK);
    }
    // SAFETY: page belongs to a live tab; copied strings are released by take_*.
    let (title, url, shown, progress, back, forward) = unsafe {
        (
            wk.take_string((wk.WKPageCopyTitle)(page)),
            wk.take_url((wk.WKPageCopyActiveURL)(page)),
            wk.take_url((wk.WKPageCopyCommittedURL)(page)),
            (wk.WKPageGetEstimatedProgress)(page),
            (wk.WKPageCanGoBack)(page),
            (wk.WKPageCanGoForward)(page),
        )
    };
    record_visit(id, &shown, &title);
    let active = with_app(|a| {
        let i = a.tabs.position(|t| t.id == id)?;
        let t = a.tabs.get_mut(i)?;
        if toggled_loading {
            t.loading = !t.loading;
        }
        t.title = title;
        // Another page came before the new tab page was there.
        if !shown.is_empty() && shown != BLANK {
            t.new = false;
        }
        if t.is_new() && url == BLANK {
            t.url.clear();
        } else if !url.is_empty() {
            t.url = url;
        }
        t.progress = progress;
        t.can_back = back;
        t.can_forward = forward;
        let label = wide(address::tab_label(&t.title, &t.url));
        let item = TCITEMW {
            mask: TCIF_TEXT,
            dwState: 0,
            dwStateMask: 0,
            pszText: label.as_ptr(),
            cchTextMax: 0,
            iImage: 0,
            lParam: 0,
        };
        // SAFETY: item and label outlive the synchronous SendMessage.
        unsafe { SendMessageW(a.c.tabs, TCM_SETITEMW, i, &item as *const _ as isize) };
        Some(i == a.tabs.active())
    })
    .flatten();
    if active == Some(true) {
        update_chrome();
    }
    tabs_changed();
}

/// Puts what tab `id` shows into history when it is new there, and its title when that arrives.
fn record_visit(id: usize, shown: &str, title: &str) {
    // Crisp's own error page stands at the address that failed.
    let Some(url) = history::clean(shown).filter(|_| with_tab(id, |t| t.error) == Some(false)) else { return };
    let new = with_tab(id, |t| {
        let fresh = std::mem::take(&mut t.fresh);
        if t.visited == url {
            return None;
        }
        let before = std::mem::replace(&mut t.visited, url.clone());
        let moved = t.moved_at.take().is_some_and(|at| at.elapsed() < SAME_PAGE);
        if !fresh {
            t.moved_at = Some(Instant::now());
        }
        Some((!fresh && moved).then_some(before))
    })
    .flatten();
    let unsaved = match new {
        Some(instead_of) => library::visited(&url, title, instead_of.as_deref()),
        None => library::titled(&url, title),
    };
    if unsaved {
        // SAFETY: our own live window. A timer that is already running is left alone.
        unsafe {
            if !with_app(|a| std::mem::replace(&mut a.saving, true)).unwrap_or(true) {
                SetTimer(main_hwnd(), TIMER_HISTORY, HISTORY_DELAY_MS, std::ptr::null());
            }
        }
    }
}

fn save_history() {
    with_app(|a| a.saving = false);
    // SAFETY: our own live window.
    unsafe { KillTimer(main_hwnd(), TIMER_HISTORY) };
    library::save();
}

fn navigate_from_address() {
    suggest::hide();
    let Some(text) = with_app(|a| window_text(a.c.address)) else { return };
    let Some(url) = address::resolve(&text) else { return };
    let Some((page, hwnd)) = active_page() else { return };
    let wk = wk();
    let r = wk.url(&url);
    // SAFETY: page is live; the URL is released after the call.
    unsafe {
        (wk.WKPageLoadURL)(page, r);
        SetFocus(hwnd);
    }
    wk.release(r);
    with_app(|a| {
        let i = a.tabs.active();
        if let Some(t) = a.tabs.get_mut(i) {
            t.url = url;
            t.no_downloads = false;
        }
    });
    update_chrome();
}

/// Test-only remote control (see automation.rs).
#[cfg(feature = "automation")]
fn automation_request(r: crate::automation::Request) {
    use crate::automation::Command;
    match r.command {
        Command::Ping => {
            let ready = with_app(|a| a.block.ready).unwrap_or(false);
            let _ = r.reply.send(Ok(if ready { "ready" } else { "loading" }.to_string()));
        }
        Command::Load(url) => {
            let Some(address) = with_app(|a| a.c.address) else { return };
            let text = wide(&url);
            // SAFETY: live address box; text is NUL-terminated.
            unsafe { SetWindowTextW(address, text.as_ptr()) };
            navigate_from_address();
            let _ = r.reply.send(Ok(String::new()));
        }
        Command::Eval(ref script) | Command::View(ref script) => match active_page() {
            Some((page, _)) if matches!(r.command, Command::View(_)) => crate::automation::evaluate_viewer(wk(), page, script, r.reply),
            Some((page, _)) => crate::automation::evaluate(wk(), page, script, r.reply),
            None => {
                let _ = r.reply.send(Err("no tab".to_string()));
            }
        },
    }
}

fn focus_address() {
    leave_full_screen();
    with_app(|a| {
        // SAFETY: the address box is a live child.
        unsafe {
            SetFocus(a.c.address);
            SendMessageW(a.c.address, EM_SETSEL, 0, -1);
        }
    });
}

fn page_action(action: fn(&Api, Ref)) {
    if let Some((page, _)) = active_page() {
        action(wk(), page);
    }
}

fn go_back() {
    // SAFETY (all four): page is the live active page.
    page_action(|wk, p| unsafe { (wk.WKPageGoBack)(p) });
}
fn go_forward() {
    page_action(|wk, p| unsafe { (wk.WKPageGoForward)(p) });
}
fn reload() {
    if let Some(id) = with_app(|a| a.tabs.get(a.tabs.active()).filter(|t| t.is_new()).map(|t| t.id)).flatten() {
        return show_new_tab_page(id);
    }
    // SAFETY: page is the live active page.
    page_action(|wk, p| unsafe { (wk.WKPageReload)(p) });
}
fn reload_or_stop() {
    let loading = with_app(|a| a.tabs.get(a.tabs.active()).is_some_and(|t| t.loading)).unwrap_or(false);
    if loading {
        page_action(|wk, p| unsafe { (wk.WKPageStopLoading)(p) });
    } else {
        reload();
    }
}

/// Tab and Shift+Tab through the toolbar, the page and the find bar. `from` is None when the
/// keyboard is leaving the page.
fn move_focus(from: Option<HWND>, forward: bool) {
    let Some((stops, page, address)) = with_app(|a| {
        let page = a.tabs.get(a.tabs.active()).map(|t| t.hwnd)?;
        let c = &a.c;
        let f = c.find;
        let all = [c.back, c.forward, c.reload, c.address, c.go, c.new_tab, c.close_tab, c.privacy, c.menu, page, c.login.user, c.login.action, c.login.never, c.login.close, f.text, f.next, f.previous, f.close];
        // SAFETY: plain queries of live windows.
        let stops: Vec<HWND> = all.into_iter().filter(|&h| Some(h) == from || unsafe { IsWindowEnabled(h) != 0 && IsWindowVisible(h) != 0 }).collect();
        Some((stops, page, c.address))
    })
    .flatten() else {
        return;
    };
    let from = from.unwrap_or(page);
    let Some(at) = stops.iter().position(|&h| h == from) else { return };
    let to = stops[(at + if forward { 1 } else { stops.len() - 1 }) % stops.len()];
    // SAFETY: live windows.
    unsafe {
        SetFocus(to);
        if to == address {
            SendMessageW(to, EM_SETSEL, 0, -1);
        }
    }
}

/// Keys for a toolbar or find bar control that has the keyboard. Returns true when used.
fn control_key(h: HWND, vk: u16, shift: bool) -> bool {
    // SAFETY: plain queries and a message to our own button.
    unsafe {
        if GetParent(h) != main_hwnd() || active_page().is_none_or(|p| p.1 == h) {
            return false;
        }
        match vk {
            VK_TAB => move_focus(Some(h), !shift),
            VK_RETURN if theme::is_push_button(h) => {
                SendMessageW(h, BM_CLICK, 0, 0);
            }
            VK_ESCAPE if theme::is_push_button(h) => {
                if let Some((_, view)) = active_page() {
                    SetFocus(view);
                }
            }
            _ => return false,
        }
        true
    }
}

fn new_blank_tab() {
    open_tab(None, None, None, true);
    focus_address();
}

fn close_active() {
    if let Some(i) = with_app(|a| a.tabs.active()) {
        close_tab(i, true);
    }
}

fn open_dashboard() {
    leave_full_screen();
    if let Some((scale, cap)) = with_app(|a| (a.scale, a.ram_cap >> 20)) {
        dashboard::open(main_hwnd(), scale, cap);
    }
}

/// Adds the browser's own facts (tabs, sleeping tabs, cap, blocking) to a crisp-guard reading
/// and shows it in the dashboard.
fn show_report(report: &crisp_guard::Report) {
    let extra = with_app(|a| {
        let tabs = a.tabs.iter().count();
        let asleep = a.tabs.iter().filter(|t| t.asleep).count();
        let blocking = if a.block.ready { a.block.note.clone() } else { "Loading filter lists".to_string() };
        dashboard::Extra { tabs, asleep, cap_mb: a.ram_cap >> 20, blocking }
    });
    if let Some(x) = extra {
        dashboard::show(report, &x);
    }
}

/// A new RAM cap from the dashboard: takes effect at once and is saved in the profile.
fn set_ram_cap(mb: u64) {
    let Some((hwnd, profile)) = with_app(|a| {
        a.ram_cap = mb.saturating_mul(1 << 20);
        (a.hwnd, a.profile.clone())
    }) else {
        return;
    };
    dashboard::set_cap(mb);
    // SAFETY: our own live window.
    unsafe {
        if mb > 0 {
            SetTimer(hwnd, TIMER_SLEEP, sleep::CHECK_INTERVAL_MS, std::ptr::null());
        } else {
            KillTimer(hwnd, TIMER_SLEEP);
        }
    }
    let mut s = settings::load(&profile);
    s.ram_cap_mb = Some(mb);
    if let Err(e) = settings::save(&profile, &s) {
        notice(dashboard::hwnd().unwrap_or(hwnd), &format!("The RAM cap is set for now but could not be saved: {e}"));
    }
    if mb > 0 {
        check_memory();
    }
    update_chrome();
}

/// Browser keyboard shortcuts, checked before normal message dispatch. Returns true when the
/// key was used.
fn handle_key(msg: &MSG) -> bool {
    let address = with_app(|a| a.c.address).unwrap_or(null_mut());
    let find_box = with_app(|a| a.c.find.text).unwrap_or(null_mut());
    let tabs_ctl = with_app(|a| a.c.tabs).unwrap_or(null_mut());
    if msg.message == WM_MBUTTONUP && msg.hwnd == tabs_ctl {
        #[repr(C)]
        struct HitTest {
            pt: POINT,
            flags: u32,
        }
        let mut hit = HitTest {
            pt: POINT { x: (msg.lParam & 0xFFFF) as i16 as i32, y: ((msg.lParam >> 16) & 0xFFFF) as i16 as i32 },
            flags: 0,
        };
        // SAFETY: hit outlives the synchronous SendMessage.
        let i = unsafe { SendMessageW(tabs_ctl, TCM_HITTEST, 0, &mut hit as *mut _ as isize) };
        if i >= 0 {
            close_tab(i as usize, true);
        }
        return true;
    }
    if suggest::hwnd() == Some(msg.hwnd) && (WM_MOUSEMOVE..=WM_XBUTTONDBLCLK).contains(&msg.message) {
        if let Some(url) = suggest::mouse(msg) {
            go_to_suggestion(&url);
        }
        return true;
    }
    if msg.message == WM_MOUSEWHEEL {
        return zoom_with_wheel(msg);
    }
    if msg.message == WM_MOUSEMOVE {
        mouse_in_full_screen(msg);
        return false;
    }
    let vk = msg.wParam as u16;
    // Before anything else and before the page: this must always work.
    if msg.message == WM_KEYDOWN && vk == VK_ESCAPE && fullscreen::is_on() {
        leave_full_screen();
        return true;
    }
    let ctrl = key_down(VK_CONTROL);
    let shift = key_down(VK_SHIFT);
    if msg.message == WM_SYSKEYDOWN && vk == VK_F10 && !shift {
        show_menu(true);
        return true;
    }
    if msg.message == WM_SYSKEYDOWN && key_down(VK_MENU) {
        match vk {
            0x4D => show_menu(true), // Alt+M
            // Alt+N and Alt+P: the find bar's buttons.
            0x4E | 0x50 if with_app(|a| a.finding) == Some(true) => find(vk == 0x50),
            VK_LEFT => go_back(),
            VK_RIGHT => go_forward(),
            0x44 => focus_address(), // Alt+D
            _ => return false,
        }
        return true;
    }
    if msg.message != WM_KEYDOWN {
        return false;
    }
    if msg.hwnd == address && !ctrl {
        match vk {
            VK_RETURN => {
                match suggest::chosen() {
                    Some(url) => go_to_suggestion(&url),
                    None => navigate_from_address(),
                }
                return true;
            }
            VK_UP | VK_DOWN if suggest::hwnd().is_some() => {
                suggest::step(vk == VK_DOWN);
                return true;
            }
            VK_ESCAPE if suggest::hwnd().is_some() => {
                suggest::hide();
                return true;
            }
            VK_ESCAPE => {
                with_app(|a| {
                    if let Some(t) = a.tabs.get(a.tabs.active()) {
                        set_text(a.c.address, &t.url);
                    }
                });
                if let Some((_, hwnd)) = active_page() {
                    // SAFETY: live view window.
                    unsafe { SetFocus(hwnd) };
                }
                return true;
            }
            _ => {}
        }
    }
    if msg.hwnd == find_box && !ctrl {
        match vk {
            VK_RETURN => {
                find(shift);
                return true;
            }
            VK_ESCAPE => {
                close_find();
                return true;
            }
            _ => {}
        }
    }
    if !ctrl && with_app(|a| a.c.login.user) == Some(msg.hwnd) {
        match vk {
            VK_RETURN => {
                login_action();
                return true;
            }
            VK_ESCAPE => {
                dismiss_login();
                return true;
            }
            _ => {}
        }
    }
    if !ctrl && control_key(msg.hwnd, vk, shift) {
        return true;
    }
    let Some(action) = keys::shortcut(ctrl, shift, key_down(VK_MENU), vk) else { return false };
    if offer_key(msg, action) {
        return false;
    }
    match action {
        Action::Dashboard => open_dashboard(),
        Action::Downloads => open_downloads(),
        Action::BookmarkPage => bookmark_page(),
        Action::Bookmarks => open_library(View::Bookmarks),
        Action::History => open_library(View::History),
        Action::FillPassword => fill_password(),
        Action::Print => print_page(),
        Action::SavePage => save_page(false),
        Action::NewTab => new_blank_tab(),
        Action::ReopenTab => reopen_tab(),
        Action::FullScreen => toggle_full_screen(),
        Action::DeleteData => delete_data(),
        Action::CloseTab => close_active(),
        Action::FocusAddress => focus_address(),
        Action::Reload => reload(),
        Action::NextTab | Action::PreviousTab => {
            if let Some(next) = with_app(|a| a.tabs.cycle(action == Action::NextTab)) {
                select_tab(next);
            }
        }
        Action::Find => open_find(),
        Action::FindNext => find_again(false),
        Action::FindPrevious => find_again(true),
        Action::ZoomIn => zoom(Some(true)),
        Action::ZoomOut => zoom(Some(false)),
        Action::ZoomReset => zoom(None),
    }
    true
}

/// Ctrl and the mouse wheel over the page zooms it. Touchpads send many small movements, which
/// are added up to whole wheel steps.
fn zoom_with_wheel(msg: &MSG) -> bool {
    const MK_CONTROL: usize = 8;
    const STEP: i32 = 120;
    let over_page = active_page().is_some_and(|(_, view)| msg.hwnd == view);
    if msg.wParam & MK_CONTROL == 0 || !over_page {
        return false;
    }
    let delta = (msg.wParam >> 16) as u16 as i16 as i32;
    let steps = with_app(|a| {
        a.wheel += delta;
        let steps = a.wheel / STEP;
        a.wheel %= STEP;
        steps
    })
    .unwrap_or(0);
    for _ in 0..steps.abs().min(5) {
        zoom(Some(steps > 0));
    }
    true
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if let Some(r) = frame::handle(hwnd, msg, wp, lp) {
        return r;
    }
    match msg {
        WM_SIZE => {
            suggest::hide();
            layout();
        }
        WM_MOVE => suggest::hide(),
        WM_SETFOCUS => {
            if let Some((_, view)) = active_page() {
                // SAFETY: live view window.
                unsafe { SetFocus(view) };
            }
        }
        WM_COMMAND if (wp >> 16) as u16 == BN_CLICKED => match wp as u16 {
            ID_BACK => go_back(),
            ID_FORWARD => go_forward(),
            ID_RELOAD => reload_or_stop(),
            ID_GO => navigate_from_address(),
            ID_NEW_TAB => new_blank_tab(),
            ID_CLOSE_TAB => close_active(),
            ID_PRIVACY => open_dashboard(),
            ID_MENU => show_menu(key_down(VK_SPACE as i32) || key_down(VK_RETURN as i32)),
            ID_FIND => open_find(),
            ID_FIND_NEXT => find_again(false),
            ID_FIND_PREVIOUS => find_again(true),
            ID_FIND_CLOSE => close_find(),
            ID_ZOOM_IN => zoom(Some(true)),
            ID_ZOOM_OUT => zoom(Some(false)),
            ID_ZOOM_RESET => zoom(None),
            ID_DOWNLOADS => open_downloads(),
            ID_BOOKMARK_PAGE => bookmark_page(),
            ID_BOOKMARKS => open_library(View::Bookmarks),
            ID_HISTORY => open_library(View::History),
            ID_PASSWORDS => open_library(View::Passwords),
            ID_LOGIN_DO => login_action(),
            ID_LOGIN_NEVER => login_other(),
            ID_LOGIN_CLOSE => dismiss_login(),
            ID_PRINT => print_page(),
            ID_SAVE_PDF => save_page(true),
            ID_SAVE_PAGE => save_page(false),
            ID_REOPEN_TAB => reopen_tab(),
            ID_FULL_SCREEN => toggle_full_screen(),
            ID_DELETE_DATA => delete_data(),
            ID_TABS_AT_START => toggle_tabs_at_start(),
            ID_BLOCK_ADS => toggle_block_ads(),
            id => {
                if let Some(&(choice, _)) = id.checked_sub(ID_THEMES).and_then(|i| THEMES.get(i as usize)) {
                    choose_theme(choice);
                }
            }
        },
        WM_COMMAND if wp as u16 == ID_FIND_BOX && (wp >> 16) as u16 == EN_CHANGE => find(false),
        WM_COMMAND if wp as u16 == ID_ADDRESS && (wp >> 16) as u16 == EN_CHANGE => suggest_pages(),
        WM_COMMAND if wp as u16 == ID_ADDRESS && (wp >> 16) as u16 == EN_KILLFOCUS => suggest::hide(),
        WM_NOTIFY => {
            // SAFETY: WM_NOTIFY's lParam points at an NMHDR.
            let hdr = unsafe { &*(lp as *const NMHDR) };
            if hdr.idFrom == ID_TABS as usize && hdr.code == TCN_SELCHANGE {
                let tabs_ctl = hdr.hwndFrom;
                // SAFETY: live tab control.
                let i = unsafe { SendMessageW(tabs_ctl, TCM_GETCURSEL, 0, 0) };
                if i >= 0 {
                    select_tab(i as usize);
                }
            }
        }
        WM_TAB_STATE => refresh_tab(wp, lp == LOADING_TOGGLED),
        WM_TIMER if wp == TIMER_SLEEP => check_memory(),
        WM_TIMER if wp == TIMER_DOWNLOADS => downloads_changed(),
        WM_TIMER if wp == TIMER_HISTORY => save_history(),
        WM_TIMER if wp == TIMER_TABS => save_tabs(),
        WM_TIMER if wp == TIMER_NOTE => {
            // SAFETY: our own live window.
            unsafe { KillTimer(hwnd, TIMER_NOTE) };
            fullscreen::hide_note();
        }
        WM_FULL_SCREEN => page_wants_full_screen(wp, lp as Ref),
        WM_FULL_SCREEN_OVER if lp == 1 => full_screen_page_changed(wp),
        WM_FULL_SCREEN_OVER => full_screen_over(wp),
        // Another screen size, or a screen less.
        WM_DISPLAYCHANGE => leave_full_screen(),
        downloads::WM_DOWNLOADS => downloads_changed(),
        WM_MENU_ITEM => menu_item(wp, lp as u32),
        WM_TAKE_FOCUS => move_focus(None, wp == 1),
        WM_PASSWORDS => passwords_changed(wp),
        WM_DANGER => show_danger(wp),
        WM_PRINT_PDF => print_next(),
        WM_NEW_TAB_PAGE => {
            let page = with_tab(wp, |t| t.page).filter(|p| !p.is_null());
            // SAFETY: page belongs to a live tab.
            if page.is_some_and(|p| wk().take_url(unsafe { (wk().WKPageCopyCommittedURL)(p) }) == BLANK) {
                show_new_tab_page(wp);
            }
        }
        WM_TAB_CLOSE => {
            if let Some(i) = with_app(|a| a.tabs.position(|t| t.id == wp)).flatten() {
                close_tab(i, false);
            }
        }
        WM_RULES_BUILT => {
            // SAFETY: spawn_build posted this box and gave up ownership.
            let built = unsafe { Box::from_raw(lp as *mut ([String; 2], Built)) };
            compile_rules(&built.0, built.1);
        }
        WM_RULES_READY => rules_ready(wp, lp as Ref),
        #[cfg(feature = "automation")]
        crate::automation::WM_AUTOMATION => {
            // SAFETY: the automation thread posted this box and gave up ownership.
            automation_request(*unsafe { Box::from_raw(lp as *mut crate::automation::Request) });
        }
        dashboard::WM_DASH_REPORT => {
            // SAFETY: the dashboard's worker posted this box and gave up ownership.
            let report = unsafe { Box::from_raw(lp as *mut crisp_guard::Report) };
            show_report(&report);
        }
        dashboard::WM_SET_RAM_CAP => set_ram_cap(wp as u64),
        crate::update::WM_UPDATE => {
            keep_seen();
            dashboard::show_update();
        }
        WM_WEAK => update_chrome(),
        crate::update::WM_RESTART if !downloads::may_close() => {}
        crate::update::WM_RESTART => {
            let page = with_app(|a| a.tabs.get(a.tabs.active()).map(|t| t.url.clone())).flatten();
            // The new Crisp opens all tabs from the file, or at least this page.
            let restart = |_| crate::update::restart(page.filter(|_| !save_tabs_for_restart()).as_deref());
            match crate::update::apply_now().and_then(restart) {
                // SAFETY: our own live window; the new browser waits for this process to end.
                Ok(()) => unsafe {
                    DestroyWindow(hwnd);
                },
                Err(e) => {
                    with_app(|a| a.restarting = false);
                    save_tabs();
                    notice(hwnd, &e);
                }
            }
        }
        WM_DPICHANGED => {
            // SAFETY: lParam points at the suggested window rectangle.
            let r = unsafe { *(lp as *const RECT) };
            let scale = theme::scale(wp as u32 & 0xFFFF);
            let font = make_font(scale);
            let old = with_app(|a| {
                a.scale = scale;
                set_font(&a.c, font);
                std::mem::replace(&mut a.font, font)
            });
            // SAFETY: the old font is no longer selected into any control.
            unsafe {
                if let Some(f) = old {
                    DeleteObject(f);
                }
                SetWindowPos(hwnd, null_mut(), r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
            }
            layout();
        }
        WM_CLOSE if !downloads::may_close() => {
            // The last tab may have been closed to get here.
            if with_app(|a| a.tabs.is_empty()) == Some(true) {
                new_blank_tab();
            }
        }
        // Windows is shutting down: leave no incomplete files behind.
        WM_ENDSESSION if wp != 0 => {
            downloads::stop_all();
            save_history();
            save_tabs();
        }
        WM_DESTROY => {
            // Answered while WebKit is still there.
            with_app(|a| (0..a.tabs.iter().count()).for_each(|i| a.tabs.get_mut(i).into_iter().for_each(|t| t.form = None)));
            downloads::stop_all();
            downloads::close();
            save_history();
            save_tabs_at_end();
            library::close_all();
            dashboard::close();
            // An update that was downloaded and checked goes in as the old browser closes (after
            // Restart now it is already in, and this does nothing).
            let _ = crate::update::apply_now();
            // SAFETY: ends the message loop.
            unsafe { PostQuitMessage(0) };
        }
        // SAFETY: default handling for everything else.
        _ => return unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
    0
}

/// Default profile: %LOCALAPPDATA%\Crisp\Profile.
pub fn default_profile() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    base.join("Crisp").join("Profile")
}
