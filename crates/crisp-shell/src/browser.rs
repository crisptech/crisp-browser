//! The browser window: classic Win32 controls (toolbar, tab strip, status bar) around one
//! WebKit view per tab.
//!
//! WebKit callbacks only post messages to the main window; all state changes happen in the
//! window procedure. App state is borrowed briefly and never held across a call into WebKit,
//! because WebKit can send window messages back to us while it works.

use crate::address;
use crate::blocking::{self, Built};
use crate::security::{self, Connection};
use crate::tabs::Tabs;
use crate::webkit::{self, Api, Ref};
use crate::win32::*;
use std::cell::RefCell;
use std::ffi::c_void;
use std::path::PathBuf;
use std::ptr::null_mut;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicPtr, Ordering};
use std::time::Instant;

static WK: OnceLock<Api> = OnceLock::new();
static MAIN: AtomicPtr<c_void> = AtomicPtr::new(null_mut());

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

const WM_TAB_STATE: u32 = WM_APP + 1;
const WM_TAB_CLOSE: u32 = WM_APP + 2;
/// lParam: Box<(String, Built)> with the rule list JSON, built on a worker thread.
const WM_RULES_BUILT: u32 = WM_APP + 3;
/// wParam: RULES_LOOKUP or RULES_COMPILE; lParam: the rule list (+1) or null on failure.
const WM_RULES_READY: u32 = WM_APP + 4;
const RULES_LOOKUP: usize = 1;
const RULES_COMPILE: usize = 2;

const ID_BACK: u16 = 101;
const ID_FORWARD: u16 = 102;
const ID_RELOAD: u16 = 103;
const ID_GO: u16 = 104;
const ID_NEW_TAB: u16 = 105;
const ID_CLOSE_TAB: u16 = 106;
const ID_ADDRESS: u16 = 110;
const ID_TABS: u16 = 111;
const ID_STATUS: u16 = 112;

pub struct Options {
    pub url: Option<String>,
    pub profile: PathBuf,
    pub compositing: bool,
    /// Filter list files for ad and tracker blocking; empty turns blocking off.
    pub filters: Vec<PathBuf>,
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
}

struct Controls {
    back: HWND,
    forward: HWND,
    reload: HWND,
    address: HWND,
    go: HWND,
    new_tab: HWND,
    close_tab: HWND,
    tabs: HWND,
    status: HWND,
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
    block: Block,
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
    started: Option<Instant>,
    /// Status bar text, such as "Blocking 51,234 rules".
    note: String,
}

fn wk() -> &'static Api {
    WK.get().expect("WebKit loaded before the window opens")
}

fn main_hwnd() -> HWND {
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
            dwICC: ICC_TAB_CLASSES | ICC_BAR_CLASSES,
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
            hbrBackground: GetSysColorBrush(COLOR_BTNFACE),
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
        let scale = GetDpiForWindow(hwnd).max(96) as f64 / 96.0;
        let c = create_controls(hwnd, instance);
        let font = make_font(scale);
        set_font(&c, font);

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
                block: Block::default(),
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
        open_tab(None, opts.url.as_deref(), true);
        if opts.url.is_none() {
            focus_address();
        }

        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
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
        tabs: child("SysTabControl32", "", WS_CLIPSIBLINGS | TCS_FOCUSNEVER, 0, ID_TABS),
        status: child("msctls_statusbar32", "", SBARS_SIZEGRIP, 0, ID_STATUS),
    }
}

fn make_font(scale: f64) -> HFONT {
    let face = wide("Microsoft Sans Serif");
    let height = -((11.0 * scale).round() as i32);
    // SAFETY: plain GDI font creation with a NUL-terminated face name.
    unsafe { CreateFontW(height, 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, face.as_ptr()) }
}

fn set_font(c: &Controls, font: HFONT) {
    for h in [c.back, c.forward, c.reload, c.address, c.go, c.new_tab, c.close_tab, c.tabs, c.status] {
        // SAFETY: h is a live child window; WM_SETFONT takes the font handle.
        unsafe { SendMessageW(h, WM_SETFONT, font as usize, 1) };
    }
}

/// WebKit context, preferences and a website data store kept in the profile folder.
fn create_engine(opts: &Options) -> (Ref, Ref, Ref) {
    let wk = wk();
    let _ = std::fs::create_dir_all(&opts.profile);
    let dir = |name: &str| wk.string(&opts.profile.join(name).to_string_lossy());
    // SAFETY: WebKit C API calls on objects created here; strings are released after use.
    unsafe {
        let ctx_conf = (wk.WKContextConfigurationCreate)();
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

        let preferences = (wk.WKPreferencesCreate)();
        // GPU compositing renders a black page in the Cairo build, so it is off by default.
        (wk.WKPreferencesSetAcceleratedCompositingEnabled)(preferences, opts.compositing);
        (context, preferences, store)
    }
}

/// Opens a tab and returns its page. `config` comes from WebKit for pop-ups; otherwise a
/// configuration is made from the shared context, preferences and data store.
fn open_tab(config: Option<Ref>, url: Option<&str>, activate: bool) -> Ref {
    let wk = wk();
    let Some((parent, context, preferences, store, controller, id)) = with_app(|a| {
        a.next_id += 1;
        (a.hwnd, a.context, a.preferences, a.store, a.block.controller, a.next_id - 1)
    }) else {
        return std::ptr::null();
    };
    // SAFETY: WebKit C API calls with objects owned by the app; the client structs are
    // copied by WebKit during the Set calls.
    let (view, page, hwnd) = unsafe {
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
        if own_config {
            wk.release(conf);
        }
        let page = (wk.WKViewGetPage)(view);
        let hwnd = (wk.WKViewGetWindow)(view);
        install_clients(page, id);
        (view, page, hwnd)
    };
    let index = with_app(|a| {
        let tab = Tab {
            id,
            view,
            page,
            hwnd,
            title: String::new(),
            url: url.unwrap_or("").to_string(),
            progress: 0.0,
            loading: false,
            can_back: false,
            can_forward: false,
            error: false,
            error_pending: false,
        };
        // Opened in the background; select_tab below hides the old view and shows this one.
        let at = a.tabs.open(tab, false);
        let label = wide(address::tab_label("", url.unwrap_or("")));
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
        unsafe { SendMessageW(a.c.tabs, TCM_INSERTITEMW, at, &item as *const _ as isize) };
        at
    });
    // SAFETY: hwnd is the new view's window.
    unsafe { ShowWindow(hwnd, SW_HIDE) };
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
    }
    if activate && let Some(i) = index {
        select_tab(i);
    }
    page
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
            let id = wk.string(blocking::RULE_LIST_ID);
            // SAFETY: live store; the callback only posts to our window.
            unsafe { (wk.WKUserContentExtensionStoreLookup)(rule_store, id, RULES_LOOKUP as *const c_void, on_rules) };
            wk.release(id);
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

fn compile_rules(json: &str, built: Built) {
    let Some(rule_store) = with_app(|a| {
        a.block.building = Some(built);
        a.block.rule_store
    }) else {
        return;
    };
    let wk = wk();
    let (id, src) = (wk.string(blocking::RULE_LIST_ID), wk.string(json));
    // SAFETY: live store; WebKit copies both strings; the callback only posts to our window.
    unsafe { (wk.WKUserContentExtensionStoreCompile)(rule_store, id, src, RULES_COMPILE as *const c_void, on_rules) };
    wk.release(id);
    wk.release(src);
}

unsafe extern "C" fn on_rules(list: Ref, _result: u32, kind: *const c_void) {
    // SAFETY: posting to our own window; WM_RULES_READY takes the +1 reference.
    unsafe { PostMessageW(main_hwnd(), WM_RULES_READY, kind as usize, list as isize) };
}

fn rules_ready(kind: usize, list: Ref) {
    let wk = wk();
    if list.is_null() {
        if kind == RULES_LOOKUP {
            // The stamp matched but WebKit's copy is gone or outdated: build it again.
            if let Some(lists) = with_app(|a| a.block.lists.clone()) {
                spawn_build(blocking::read_lists(&lists));
            }
            return;
        }
        with_app(|a| a.block.note = "Ad blocking failed to start".to_string());
    } else {
        let Some((controller, built, dir)) = with_app(|a| (a.block.controller, a.block.building, a.block.dir.clone())) else {
            return;
        };
        // SAFETY: live controller and rule list; we drop our reference after adding it.
        unsafe { (wk.WKUserContentControllerAddUserContentFilter)(controller, list) };
        wk.release(list);
        if let Some(b) = built {
            if kind == RULES_COMPILE {
                blocking::write_stamp(&dir, &b);
            }
            with_app(|a| a.block.note = blocking::summary(&b));
        }
    }
    finish_blocking();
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
    ui.slots[webkit::ui::CREATE_NEW_PAGE] = on_create_page as *const c_void;
    ui.slots[webkit::ui::RUN_JAVASCRIPT_ALERT] = on_alert as *const c_void;
    ui.slots[webkit::ui::RUN_JAVASCRIPT_CONFIRM] = on_confirm as *const c_void;
    ui.slots[webkit::ui::RUN_JAVASCRIPT_PROMPT] = on_prompt as *const c_void;

    let mut nav = webkit::NavigationClientV0 { version: 0, client_info: id as *const c_void, slots: [std::ptr::null(); 21] };
    nav.slots[webkit::nav::DID_FAIL_PROVISIONAL_NAVIGATION] = on_load_failed as *const c_void;
    nav.slots[webkit::nav::DID_COMMIT_NAVIGATION] = on_commit as *const c_void;
    // SAFETY: the structs match WebKit's layouts (tested in webkit.rs) and are copied.
    unsafe {
        (wk.WKPageSetPageStateClient)(page, &state as *const _ as *const c_void);
        (wk.WKPageSetPageUIClient)(page, &ui as *const _ as *const c_void);
        (wk.WKPageSetPageNavigationClient)(page, &nav as *const _ as *const c_void);
    }
}

/// A page failed before anything was shown (refused certificate, unknown host, no answer):
/// show Crisp's error page in its place, with the failed address kept for Back and Reload.
unsafe extern "C" fn on_load_failed(page: Ref, _navigation: Ref, error: Ref, _user_data: Ref, info: *const c_void) {
    let wk = wk();
    // SAFETY: error is live for this callback; copied strings and URLs are released by take_*.
    let (domain, code, url, detail) = unsafe {
        (
            wk.take_string((wk.WKErrorCopyDomain)(error)),
            (wk.WKErrorGetErrorCode)(error),
            wk.take_url((wk.WKErrorCopyFailingURL)(error)),
            wk.take_string((wk.WKErrorCopyLocalizedDescription)(error)),
        )
    };
    let Some(failure) = security::classify(&domain, code) else { return };
    let (_, html) = security::error_page(failure, &url, &domain, code, &detail);
    let id = info as usize;
    with_app(|a| {
        if let Some(t) = a.tabs.position(|t| t.id == id).and_then(|i| a.tabs.get_mut(i)) {
            t.error_pending = true;
        }
    });
    let (html, unreachable) = (wk.string(&html), wk.url(&url));
    // SAFETY: page is live; WebKit copies the HTML and URL. No base URL: the page is inline.
    unsafe { (wk.WKPageLoadAlternateHTMLString)(page, html, std::ptr::null(), unreachable) };
    wk.release(html);
    wk.release(unreachable);
}

unsafe extern "C" fn on_commit(_page: Ref, _navigation: Ref, _user_data: Ref, info: *const c_void) {
    let id = info as usize;
    with_app(|a| {
        if let Some(t) = a.tabs.position(|t| t.id == id).and_then(|i| a.tabs.get_mut(i)) {
            t.error = std::mem::take(&mut t.error_pending);
        }
    });
    // SAFETY: posting to our own window; the tab id travels in wParam.
    unsafe { PostMessageW(main_hwnd(), WM_TAB_STATE, id, STATE_CHANGED) };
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
unsafe extern "C" fn on_create_page(_page: Ref, config: Ref, _action: Ref, _features: Ref, _info: *const c_void) -> Ref {
    let page = open_tab(Some(config), None, true);
    if page.is_null() {
        return page;
    }
    // SAFETY: page is live; WebKit takes ownership of this reference.
    unsafe { (wk().WKRetain)(page) }
}

unsafe extern "C" fn on_alert(_page: Ref, text: Ref, _frame: Ref, _origin: Ref, listener: Ref, _info: *const c_void) {
    let wk = wk();
    message_box(main_hwnd(), &wk.read_string(text), "Message from the page", MB_OK | MB_ICONINFORMATION);
    // SAFETY: listener is live for this callback.
    unsafe { (wk.WKPageRunJavaScriptAlertResultListenerCall)(listener) };
}

unsafe extern "C" fn on_confirm(_page: Ref, text: Ref, _frame: Ref, _origin: Ref, listener: Ref, _info: *const c_void) {
    let wk = wk();
    let ok = message_box(main_hwnd(), &wk.read_string(text), "Question from the page", MB_OKCANCEL | MB_ICONQUESTION) == IDOK;
    // SAFETY: listener is live for this callback.
    unsafe { (wk.WKPageRunJavaScriptConfirmResultListenerCall)(listener, ok) };
}

/// Text prompts are not supported yet: answered as if the user pressed Cancel.
unsafe extern "C" fn on_prompt(_page: Ref, _text: Ref, _default: Ref, _frame: Ref, _origin: Ref, listener: Ref, _info: *const c_void) {
    // SAFETY: listener is live for this callback; a null string means Cancel.
    unsafe { (wk().WKPageRunJavaScriptPromptResultListenerCall)(listener, std::ptr::null()) };
}

fn active_page() -> Option<(Ref, HWND)> {
    with_app(|a| a.tabs.get(a.tabs.active()).map(|t| (t.page, t.hwnd))).flatten()
}

fn select_tab(i: usize) {
    let wk = wk();
    let Some((old, new)) = with_app(|a| {
        let old = a.tabs.get(a.tabs.active()).map(|t| (t.view, t.hwnd));
        if !a.tabs.select(i) {
            return None;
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
        {
            ShowWindow(hwnd, SW_HIDE);
            (wk.WKViewSetIsInWindow)(view, false);
        }
        (wk.WKViewSetIsInWindow)(new.0, true);
        ShowWindow(new.1, SW_SHOW);
    }
    layout();
    update_chrome();
    // SAFETY: new.1 is the active view window.
    unsafe { SetFocus(new.1) };
}

fn close_tab(i: usize) {
    let wk = wk();
    let Some((tab, now_empty, active)) = with_app(|a| {
        let tab = a.tabs.close(i)?;
        // SAFETY: tab control is live.
        unsafe { SendMessageW(a.c.tabs, TCM_DELETEITEM, i, 0) };
        Some((tab, a.tabs.is_empty(), a.tabs.active()))
    })
    .flatten() else {
        return;
    };
    // SAFETY: destroying the view window closes its page (WebView::closeInternal); then
    // our reference to the view is dropped.
    unsafe {
        DestroyWindow(tab.hwnd);
    }
    wk.release(tab.view);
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
    // SAFETY: live window.
    unsafe { SetFocus(hwnd) };
}

fn layout() {
    with_app(|a| {
        let s = a.scale;
        let px = |v: f64| (v * s).round() as i32;
        let mut rc = RECT::default();
        let mut sb = RECT::default();
        // SAFETY: all handles are live children of the main window.
        unsafe {
            GetClientRect(a.hwnd, &mut rc);
            SendMessageW(a.c.status, WM_SIZE, 0, 0);
            // Part 0: the connection label, read by the test scripts with WM_GETTEXT.
            let parts = [px(130.0), -1];
            SendMessageW(a.c.status, SB_SETPARTS, parts.len(), parts.as_ptr() as isize);
            GetWindowRect(a.c.status, &mut sb);
            let status_h = sb.bottom - sb.top;
            let (w, h) = (rc.right, rc.bottom);
            let (pad, bh, top) = (px(3.0), px(24.0), px(4.0));
            let mut x = pad;
            for (hw, width) in [(a.c.back, 52.0), (a.c.forward, 62.0), (a.c.reload, 58.0)] {
                MoveWindow(hw, x, top, px(width), bh, 1);
                x += px(width) + pad;
            }
            let right_w = px(36.0) + px(68.0) + px(72.0) + pad * 3;
            let addr_w = (w - x - right_w - pad).max(px(80.0));
            MoveWindow(a.c.address, x, top, addr_w, bh, 1);
            x += addr_w + pad;
            for (hw, width) in [(a.c.go, 36.0), (a.c.new_tab, 68.0), (a.c.close_tab, 72.0)] {
                MoveWindow(hw, x, top, px(width), bh, 1);
                x += px(width) + pad;
            }
            let tabs_y = top + bh + pad;
            let tabs_h = px(24.0);
            MoveWindow(a.c.tabs, 0, tabs_y, w, tabs_h, 1);
            let view_y = tabs_y + tabs_h;
            let view_h = (h - view_y - status_h).max(0);
            if let Some(t) = a.tabs.get(a.tabs.active()) {
                MoveWindow(t.hwnd, 0, view_y, w, view_h, 1);
            }
        }
    });
}

/// Copies the active tab's state into the toolbar, status bar and window title.
fn update_chrome() {
    with_app(|a| {
        let Some(t) = a.tabs.get(a.tabs.active()) else { return };
        // SAFETY: all handles are live children of the main window.
        unsafe {
            if GetFocus() != a.c.address {
                set_text(a.c.address, &t.url);
            }
            EnableWindow(a.c.back, t.can_back as i32);
            EnableWindow(a.c.forward, t.can_forward as i32);
            set_text(a.c.reload, if t.loading { "Stop" } else { "Reload" });
            let mut status = if !a.block.ready {
                "Loading filter lists...".to_string()
            } else if t.loading {
                format!("Loading {:.0}%", t.progress * 100.0)
            } else {
                "Done".to_string()
            };
            if a.block.ready && !a.block.note.is_empty() {
                status.push_str("    ");
                status.push_str(&a.block.note);
            }
            let ws = wide(status);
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
    // SAFETY: page belongs to a live tab; copied strings are released by take_*.
    let (title, url, progress, back, forward) = unsafe {
        (
            wk.take_string((wk.WKPageCopyTitle)(page)),
            wk.take_url((wk.WKPageCopyActiveURL)(page)),
            (wk.WKPageGetEstimatedProgress)(page),
            (wk.WKPageCanGoBack)(page),
            (wk.WKPageCanGoForward)(page),
        )
    };
    let active = with_app(|a| {
        let i = a.tabs.position(|t| t.id == id)?;
        let t = a.tabs.get_mut(i)?;
        if toggled_loading {
            t.loading = !t.loading;
        }
        t.title = title;
        if !url.is_empty() {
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
}

fn navigate_from_address() {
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
        }
    });
    update_chrome();
}

fn focus_address() {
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
fn reload_or_stop() {
    let loading = with_app(|a| a.tabs.get(a.tabs.active()).is_some_and(|t| t.loading)).unwrap_or(false);
    if loading {
        page_action(|wk, p| unsafe { (wk.WKPageStopLoading)(p) });
    } else {
        page_action(|wk, p| unsafe { (wk.WKPageReload)(p) });
    }
}

fn new_blank_tab() {
    open_tab(None, None, true);
    focus_address();
}

fn close_active() {
    if let Some(i) = with_app(|a| a.tabs.active()) {
        close_tab(i);
    }
}

/// Browser keyboard shortcuts, checked before normal message dispatch. Returns true when the
/// key was used.
fn handle_key(msg: &MSG) -> bool {
    let address = with_app(|a| a.c.address).unwrap_or(null_mut());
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
            close_tab(i as usize);
        }
        return true;
    }
    let vk = msg.wParam as u16;
    let ctrl = key_down(VK_CONTROL);
    let shift = key_down(VK_SHIFT);
    if msg.message == WM_SYSKEYDOWN && key_down(VK_MENU) {
        match vk {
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
            VK_RETURN => navigate_from_address(),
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
            }
            _ => return false,
        }
        return true;
    }
    match (ctrl, vk) {
        (true, 0x54) => new_blank_tab(),            // Ctrl+T
        (true, 0x57) | (true, VK_F4) => close_active(), // Ctrl+W, Ctrl+F4
        (true, 0x4C) | (false, VK_F6) => focus_address(), // Ctrl+L, F6
        (true, 0x52) | (false, VK_F5) => page_action(|wk, p| unsafe { (wk.WKPageReload)(p) }), // Ctrl+R, F5
        (true, VK_TAB) => {
            if let Some(next) = with_app(|a| a.tabs.cycle(!shift)) {
                select_tab(next);
            }
        }
        _ => return false,
    }
    true
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_SIZE => layout(),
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
            _ => {}
        },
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
        WM_TAB_CLOSE => {
            if let Some(i) = with_app(|a| a.tabs.position(|t| t.id == wp)).flatten() {
                close_tab(i);
            }
        }
        WM_RULES_BUILT => {
            // SAFETY: spawn_build posted this box and gave up ownership.
            let built = unsafe { Box::from_raw(lp as *mut (String, Built)) };
            compile_rules(&built.0, built.1);
        }
        WM_RULES_READY => rules_ready(wp, lp as Ref),
        WM_DPICHANGED => {
            // SAFETY: lParam points at the suggested window rectangle.
            let r = unsafe { *(lp as *const RECT) };
            let scale = (wp & 0xFFFF) as f64 / 96.0;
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
        WM_DESTROY => {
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
