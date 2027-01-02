//! WebKit's C API, loaded from WebKit2.dll at run time.
//!
//! Loading at run time (instead of linking WebKit2.lib) keeps `cargo build` and `cargo test`
//! working on machines without a WebKit build, and keeps the engine swappable.
//! Signatures follow WebKit's headers in `WebKitBuild/Release/WebKit/Headers/WebKit`.

use crate::win32::{GetProcAddress, HMODULE, HWND, LoadLibraryW, RECT, SetDllDirectoryW, wide};
use std::ffi::c_void;
use std::path::{Path, PathBuf};

pub type Ref = *const c_void;

/// Completion of a rule list compile or lookup: (rule list or null, result, context).
/// The rule list arrives retained (+1); the receiver releases it.
/// The rule list is null when the result is not success.
pub type RuleListFunction = unsafe extern "C" fn(Ref, u32, *const c_void);

macro_rules! webkit_api {
    ($($name:ident: fn($($arg:ty),*) $(-> $ret:ty)?;)*) => {
        #[allow(non_snake_case)]
        pub struct Api {
            $(pub $name: unsafe extern "C" fn($($arg),*) $(-> $ret)?,)*
        }

        impl Api {
            fn load(module: HMODULE) -> Result<Api, String> {
                Ok(Api {
                    $($name: {
                        let symbol = concat!(stringify!($name), "\0");
                        // SAFETY: the symbol name is NUL-terminated and the module is loaded.
                        let p = unsafe { GetProcAddress(module, symbol.as_ptr()) };
                        if p.is_null() {
                            return Err(format!("WebKit2.dll has no {}", stringify!($name)));
                        }
                        // SAFETY: the signature matches WebKit's C header for this export.
                        unsafe { std::mem::transmute::<*const c_void, unsafe extern "C" fn($($arg),*) $(-> $ret)?>(p) }
                    },)*
                })
            }
        }
    };
}

webkit_api! {
    WKRelease: fn(Ref);
    WKRetain: fn(Ref) -> Ref;
    WKStringCreateWithUTF8CString: fn(*const u8) -> Ref;
    WKStringGetMaximumUTF8CStringSize: fn(Ref) -> usize;
    WKStringGetUTF8CString: fn(Ref, *mut u8, usize) -> usize;
    WKURLCreateWithUTF8CString: fn(*const u8) -> Ref;
    WKURLCopyString: fn(Ref) -> Ref;
    WKContextConfigurationCreate: fn() -> Ref;
    WKContextConfigurationSetPrewarmsProcessesAutomatically: fn(Ref, bool);
    WKContextCreateWithConfiguration: fn(Ref) -> Ref;
    WKWebsiteDataStoreConfigurationCreate: fn() -> Ref;
    WKWebsiteDataStoreConfigurationSetGeneralStorageDirectory: fn(Ref, Ref);
    WKWebsiteDataStoreConfigurationSetNetworkCacheDirectory: fn(Ref, Ref);
    WKWebsiteDataStoreConfigurationSetCookieStorageFile: fn(Ref, Ref);
    WKWebsiteDataStoreConfigurationSetLocalStorageDirectory: fn(Ref, Ref);
    WKWebsiteDataStoreConfigurationSetIndexedDBDatabaseDirectory: fn(Ref, Ref);
    WKWebsiteDataStoreConfigurationSetCacheStorageDirectory: fn(Ref, Ref);
    WKWebsiteDataStoreConfigurationSetServiceWorkerRegistrationDirectory: fn(Ref, Ref);
    WKWebsiteDataStoreCreateWithConfiguration: fn(Ref) -> Ref;
    // Patch 0052: deletes site data (cookies included), stored copies or both, for all sites. The answer is the
    // number of sites that still have something.
    WKWebsiteDataStoreRemoveAllData: fn(Ref, bool, bool, *const c_void, unsafe extern "C" fn(u64, *const c_void));
    WKPreferencesCreate: fn() -> Ref;
    WKPreferencesSetAcceleratedCompositingEnabled: fn(Ref, bool);
    WKPreferencesSetTabsToLinks: fn(Ref, bool);
    WKPreferencesSetFullScreenEnabled: fn(Ref, bool);
    WKPreferencesSetStorageBlockingPolicy: fn(Ref, i32);
    WKPreferencesSetExperimentalFeatureForKey: fn(Ref, bool, Ref);
    WKPageConfigurationCreate: fn() -> Ref;
    WKPageConfigurationSetContext: fn(Ref, Ref);
    WKPageConfigurationSetPreferences: fn(Ref, Ref);
    WKPageConfigurationSetWebsiteDataStore: fn(Ref, Ref);
    WKPageConfigurationSetUserContentController: fn(Ref, Ref);
    WKUserContentControllerCreate: fn() -> Ref;
    WKUserContentControllerAddUserContentFilter: fn(Ref, Ref);
    // Patch 0033: a script and its messages in a world the page cannot reach. The second argument
    // of the script is the time (0: before the page's own scripts), the third main frames only.
    WKUserScriptCreateWithSourceInWorld: fn(Ref, u32, bool, Ref) -> Ref;
    WKUserContentControllerAddUserScript: fn(Ref, Ref);
    WKUserContentControllerAddScriptMessageHandlerInWorld: fn(Ref, Ref, Ref, unsafe extern "C" fn(Ref, Ref, *const c_void), *const c_void);
    WKScriptMessageGetBody: fn(Ref) -> Ref;
    WKScriptMessageGetFrameInfo: fn(Ref) -> Ref;
    WKFrameInfoGetIsMainFrame: fn(Ref) -> bool;
    WKFrameInfoCopySecurityOrigin: fn(Ref) -> Ref;
    WKFrameInfoGetPage: fn(Ref) -> Ref;
    WKCompletionListenerComplete: fn(Ref, Ref);
    WKGetTypeID: fn(Ref) -> u32;
    WKStringGetTypeID: fn() -> u32;
    WKUserContentExtensionStoreCreate: fn(Ref) -> Ref;
    WKUserContentExtensionStoreCompile: fn(Ref, Ref, Ref, *const c_void, RuleListFunction);
    WKUserContentExtensionStoreLookup: fn(Ref, Ref, *const c_void, RuleListFunction);
    WKViewCreate: fn(RECT, Ref, HWND) -> Ref;
    WKViewGetWindow: fn(Ref) -> HWND;
    WKViewGetPage: fn(Ref) -> Ref;
    WKViewSetIsInWindow: fn(Ref, bool);
    // Patch 0030: what prefers-color-scheme tells the page.
    WKViewSetUseDarkAppearance: fn(Ref, bool);
    WKViewSetUsesOffscreenRendering: fn(Ref, bool);
    WKPageLoadURL: fn(Ref, Ref);
    WKPageReload: fn(Ref);
    WKPageStopLoading: fn(Ref);
    WKPageGoBack: fn(Ref);
    WKPageGoToBackForwardListItem: fn(Ref, Ref);
    WKPageGetBackForwardList: fn(Ref) -> Ref;
    WKBackForwardListGetBackListCount: fn(Ref) -> u32;
    WKBackForwardListGetItemAtIndex: fn(Ref, i32) -> Ref;
    WKBackForwardListItemCopyURL: fn(Ref) -> Ref;
    WKPageGoForward: fn(Ref);
    WKPageCanGoBack: fn(Ref) -> bool;
    WKPageCanGoForward: fn(Ref) -> bool;
    WKPageCopyTitle: fn(Ref) -> Ref;
    WKPageCopyActiveURL: fn(Ref) -> Ref;
    WKPageCopyCommittedURL: fn(Ref) -> Ref;
    WKPageGetEstimatedProgress: fn(Ref) -> f64;
    WKPageSetPageStateClient: fn(Ref, *const c_void);
    WKPageSetPageUIClient: fn(Ref, *const c_void);
    WKPageSetPageNavigationClient: fn(Ref, *const c_void);
    WKPageLoadAlternateHTMLString: fn(Ref, Ref, Ref, Ref);
    WKErrorCopyDomain: fn(Ref) -> Ref;
    WKErrorGetErrorCode: fn(Ref) -> i32;
    WKErrorCopyFailingURL: fn(Ref) -> Ref;
    WKErrorCopyLocalizedDescription: fn(Ref) -> Ref;
    WKPageRunJavaScriptAlertResultListenerCall: fn(Ref);
    WKPageRunJavaScriptConfirmResultListenerCall: fn(Ref, bool);
    WKPageRunJavaScriptPromptResultListenerCall: fn(Ref, Ref);
    WKSecurityOriginCopyProtocol: fn(Ref) -> Ref;
    WKSecurityOriginCopyHost: fn(Ref) -> Ref;
    WKSecurityOriginGetPort: fn(Ref) -> u16;
    // Uploads.
    WKFrameCopyURL: fn(Ref) -> Ref;
    WKOpenPanelParametersGetAllowsDirectories: fn(Ref) -> bool;
    WKOpenPanelParametersGetAllowsMultipleFiles: fn(Ref) -> bool;
    WKOpenPanelParametersCopyAcceptedMIMETypes: fn(Ref) -> Ref;
    WKOpenPanelParametersCopyAcceptedFileExtensions: fn(Ref) -> Ref;
    WKOpenPanelResultListenerChooseFiles: fn(Ref, Ref, Ref);
    WKOpenPanelResultListenerCancel: fn(Ref);
    // Tab sleeping. An odd context makes WKPageCopySessionState return a session object instead
    // of encoded data; a null filter keeps every history item.
    WKPageCopySessionState: fn(Ref, *const c_void, *const c_void) -> Ref;
    WKPageRestoreFromSessionState: fn(Ref, Ref);
    WKPageGetProcessIdentifier: fn(Ref) -> i32;
    WKPageIsPlayingAudio: fn(Ref) -> bool;
    WKPageSetPageZoomFactor: fn(Ref, f64);
    WKPageFindString: fn(Ref, Ref, u32, u32);
    WKPageHideFindUI: fn(Ref);
    WKPageSetPageFindClient: fn(Ref, *const c_void);
    // Full screen. Patch 0052 makes the client WebKit has for its own tests work on Windows.
    WKPageSetFullScreenClientForTesting: fn(Ref, *const c_void);
    WKPageRequestExitFullScreen: fn(Ref);
    WKBooleanCreate: fn(bool) -> Ref;
    WKPageSetPageContextMenuClient: fn(Ref, *const c_void);
    WKArrayGetSize: fn(Ref) -> usize;
    WKArrayGetItemAtIndex: fn(Ref, usize) -> Ref;
    WKArrayCreateAdoptingValues: fn(*const Ref, usize) -> Ref;
    WKContextMenuItemCreateAsAction: fn(u32, Ref, bool) -> Ref;
    WKContextMenuItemSeparatorItem: fn() -> Ref;
    WKContextMenuItemGetTag: fn(Ref) -> u32;
    WKContextMenuItemGetEnabled: fn(Ref) -> bool;
    WKHitTestResultCopyAbsoluteLinkURL: fn(Ref) -> Ref;
    WKHitTestResultCopyAbsoluteImageURL: fn(Ref) -> Ref;
    // Downloads.
    WKNavigationActionShouldPerformDownload: fn(Ref) -> bool;
    WKNavigationActionHasUnconsumedUserGesture: fn(Ref) -> bool;
    WKNavigationActionIsRedirect: fn(Ref) -> bool;
    WKNavigationActionGetNavigationType: fn(Ref) -> u32;
    WKNavigationActionCopyRequest: fn(Ref) -> Ref;
    WKNavigationActionCopySourceFrameInfo: fn(Ref) -> Ref;
    WKNavigationActionCopyTargetFrameInfo: fn(Ref) -> Ref;
    WKURLRequestCopyURL: fn(Ref) -> Ref;
    WKURLRequestCopyHTTPMethod: fn(Ref) -> Ref;
    WKNavigationResponseCanShowMIMEType: fn(Ref) -> bool;
    WKNavigationResponseCopyResponse: fn(Ref) -> Ref;
    WKURLResponseIsAttachment: fn(Ref) -> bool;
    WKURLResponseHTTPStatusCode: fn(Ref) -> i32;
    WKURLResponseCopyMIMEType: fn(Ref) -> Ref;
    WKURLResponseCopyURL: fn(Ref) -> Ref;
    WKFramePolicyListenerUse: fn(Ref);
    WKFramePolicyListenerUseWithPolicies: fn(Ref, Ref);
    WKWebsitePoliciesCreate: fn() -> Ref;
    WKWebsitePoliciesSetContentBlockersEnabled: fn(Ref, bool);
    WKFramePolicyListenerDownload: fn(Ref);
    WKFramePolicyListenerIgnore: fn(Ref);
    WKDownloadSetClient: fn(Ref, *const c_void);
    WKDownloadGetWasUserInitiated: fn(Ref) -> bool;
    WKDownloadCopyRedirectChain: fn(Ref) -> Ref;
    WKDownloadCancel: fn(Ref, *const c_void, unsafe extern "C" fn(Ref, *const c_void));
    // Printing (patch 0039) and saving a page (0040).
    WKPageGetMainFrame: fn(Ref) -> Ref;
    WKFrameCopyMIMEType: fn(Ref) -> Ref;
    WKDataGetBytes: fn(Ref) -> *const u8;
    WKDataGetSize: fn(Ref) -> usize;
    // The viewer inside a PDF (patch 0064).
    WKPageGetPDFViewerFrame: fn(Ref, Ref) -> Ref;
    WKPageCallPDFViewer: fn(Ref, Ref, Ref, *const c_void, Option<unsafe extern "C" fn(Ref, Ref, *const c_void)>);
    WKPageLayOutForPaper: fn(Ref, Ref, PrintPaper, unsafe extern "C" fn(*const Rect, usize, f64, PrintPaper, *const c_void), *const c_void);
    WKPageDrawPrintedRect: fn(Ref, Ref, PrintPaper, Rect, u32, u32, unsafe extern "C" fn(*const u8, u32, u32, u32, *const c_void), *const c_void);
    WKPageDrawPaperToPDF: fn(Ref, Ref, PrintPaper, u32, u32, unsafe extern "C" fn(Ref, *const c_void), *const c_void);
    WKPageEndPrinting: fn(Ref);
    WKPageGetContentsAsMHTMLData: fn(Ref, *const c_void, unsafe extern "C" fn(Ref, Ref, *const c_void));
    WKPageGetMainResourceData: fn(Ref, Ref, unsafe extern "C" fn(Ref, *const c_void), *const c_void);
}

/// WKRect.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// WKPrintPaper: a sheet and its margins in points.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PrintPaper {
    pub width: f32,
    pub height: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    pub left: f32,
}

/// Finds the folder holding WebKit2.dll: `CRISP_WEBKIT_BIN`, then next to crisp.exe, then
/// `third_party\WebKit\WebKitBuild\Release\bin` in this repo (walking up from crisp.exe).
pub fn find_bin() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("CRISP_WEBKIT_BIN").map(PathBuf::from) {
        return has_webkit(&dir).then_some(dir);
    }
    let exe = std::env::current_exe().ok()?;
    let mut dir = exe.parent()?;
    if has_webkit(dir) {
        return Some(dir.to_path_buf());
    }
    for _ in 0..6 {
        let candidate = dir.join(r"third_party\WebKit\WebKitBuild\Release\bin");
        if has_webkit(&candidate) {
            return Some(candidate);
        }
        dir = dir.parent()?;
    }
    None
}

fn has_webkit(dir: &Path) -> bool {
    dir.join("WebKit2.dll").is_file()
}

/// Loads WebKit2.dll (and, through the DLL directory, its dependencies) from `bin`.
/// WebKit starts WebKitWebProcess.exe and WebKitNetworkProcess.exe from that same folder.
pub fn load(bin: &Path) -> Result<Api, String> {
    let dir = wide(bin.as_os_str());
    let dll = wide(bin.join("WebKit2.dll").as_os_str());
    // SAFETY: both strings are NUL-terminated UTF-16.
    let module = unsafe {
        SetDllDirectoryW(dir.as_ptr());
        LoadLibraryW(dll.as_ptr())
    };
    if module.is_null() {
        return Err(format!("could not load {}", bin.join("WebKit2.dll").display()));
    }
    Api::load(module)
}

impl Api {
    pub fn string(&self, s: &str) -> Ref {
        let c = nul_terminated(s);
        // SAFETY: c is NUL-terminated UTF-8.
        unsafe { (self.WKStringCreateWithUTF8CString)(c.as_ptr()) }
    }

    pub fn url(&self, s: &str) -> Ref {
        let c = nul_terminated(s);
        // SAFETY: c is NUL-terminated UTF-8.
        unsafe { (self.WKURLCreateWithUTF8CString)(c.as_ptr()) }
    }

    /// Copies a WKString into Rust. Does not release it.
    pub fn read_string(&self, s: Ref) -> String {
        if s.is_null() {
            return String::new();
        }
        // SAFETY: s is a live WKStringRef and the buffer is as large as WebKit asks for.
        unsafe {
            let cap = (self.WKStringGetMaximumUTF8CStringSize)(s);
            let mut buf = vec![0u8; cap.max(1)];
            let n = (self.WKStringGetUTF8CString)(s, buf.as_mut_ptr(), buf.len());
            buf.truncate(n.min(buf.len()));
            if let Some(end) = buf.iter().position(|&b| b == 0) {
                buf.truncate(end);
            }
            String::from_utf8_lossy(&buf).into_owned()
        }
    }

    /// Reads and releases a +1 WKString (from a `Copy` call).
    pub fn take_string(&self, s: Ref) -> String {
        let out = self.read_string(s);
        self.release(s);
        out
    }

    /// Reads and releases a +1 WKURL.
    pub fn take_url(&self, u: Ref) -> String {
        if u.is_null() {
            return String::new();
        }
        // SAFETY: u is a live WKURLRef.
        let s = unsafe { (self.WKURLCopyString)(u) };
        self.release(u);
        self.take_string(s)
    }

    pub fn release(&self, r: Ref) {
        if !r.is_null() {
            // SAFETY: r is a WebKit object this code owns a reference to.
            unsafe { (self.WKRelease)(r) }
        }
    }
}

fn nul_terminated(s: &str) -> Vec<u8> {
    let mut v: Vec<u8> = s.bytes().filter(|&b| b != 0).collect();
    v.push(0);
    v
}

/// WKPageStateClientV0: version, clientInfo, then 21 callbacks (see WKPageStateClient.h).
#[repr(C)]
pub struct StateClientV0 {
    pub version: i32,
    pub client_info: *const c_void,
    pub callbacks: [Option<unsafe extern "C" fn(*const c_void)>; 21],
}

/// Slots in WKPageStateClientV0.callbacks.
pub mod state {
    pub const DID_CHANGE_IS_LOADING: usize = 1;
    pub const DID_CHANGE_TITLE: usize = 3;
    pub const DID_CHANGE_ACTIVE_URL: usize = 5;
    pub const DID_CHANGE_ESTIMATED_PROGRESS: usize = 9;
    pub const DID_CHANGE_CAN_GO_BACK: usize = 11;
    pub const DID_CHANGE_CAN_GO_FORWARD: usize = 13;
}

/// WKPageUIClientV13 is version, clientInfo and 72 pointer fields (callbacks plus `void*`
/// placeholders for removed ones). Only a few are filled in, so it is declared as raw slots.
#[repr(C)]
pub struct UiClientV13 {
    pub version: i32,
    pub client_info: *const c_void,
    pub slots: [*const c_void; 72],
}

/// Slots in WKPageUIClientV13: field order in WKPageUIClient.h after the base, counting the
/// `void* unusedN` placeholders too.
pub mod ui {
    pub const CLOSE: usize = 2;
    pub const TAKE_FOCUS: usize = 3;
    pub const DID_NOT_HANDLE_KEY_EVENT: usize = 12;
    pub const RUN_OPEN_PANEL: usize = 28;
    pub const PRINT_FRAME: usize = 34;
    pub const CREATE_NEW_PAGE: usize = 57;
    pub const RUN_JAVASCRIPT_ALERT: usize = 58;
    pub const RUN_JAVASCRIPT_CONFIRM: usize = 59;
    pub const RUN_JAVASCRIPT_PROMPT: usize = 60;
}

/// WKPageNavigationClientV3: version, clientInfo, then 27 callbacks (see
/// WKPageNavigationClient.h). Unset callbacks keep WebKit's defaults (allow the navigation).
#[repr(C)]
pub struct NavigationClientV3 {
    pub version: i32,
    pub client_info: *const c_void,
    pub slots: [*const c_void; 27],
}

/// Slots in WKPageNavigationClientV3.
pub mod nav {
    pub const DECIDE_POLICY_FOR_ACTION: usize = 0;
    pub const DECIDE_POLICY_FOR_RESPONSE: usize = 1;
    pub const DID_FAIL_PROVISIONAL_NAVIGATION: usize = 5;
    pub const DID_COMMIT_NAVIGATION: usize = 6;
    #[cfg(feature = "automation")]
    pub const AUTHENTICATION_CHALLENGE: usize = 14;
    pub const ACTION_BECAME_DOWNLOAD: usize = 24;
    pub const RESPONSE_BECAME_DOWNLOAD: usize = 25;
    pub const CONTEXT_MENU_CREATED_DOWNLOAD: usize = 26;
}

/// WKDownloadClientV0: version, clientInfo, then 6 callbacks (see WKDownloadClient.h). Without
/// the authentication callback a certificate that cannot be verified ends the download.
#[repr(C)]
pub struct DownloadClientV0 {
    pub version: i32,
    pub client_info: *const c_void,
    pub slots: [*const c_void; 6],
}

/// Slots in WKDownloadClientV0.
pub mod download {
    #[cfg(feature = "automation")]
    pub const AUTHENTICATION_CHALLENGE: usize = 1;
    pub const DECIDE_DESTINATION: usize = 2;
    pub const DID_WRITE_DATA: usize = 3;
    pub const DID_FINISH: usize = 4;
    pub const DID_FAIL: usize = 5;
}

/// WKPageFindClientV0: found (with the number of matches), not found, counted.
#[repr(C)]
pub struct FindClientV0 {
    pub version: i32,
    pub client_info: *const c_void,
    pub slots: [*const c_void; 3],
}

/// WKPageContextMenuClientV2: deprecated, custom item chosen, dismissed, menu wanted.
#[repr(C)]
pub struct ContextMenuClientV2 {
    pub version: i32,
    pub client_info: *const c_void,
    pub slots: [*const c_void; 4],
}

/// WKPageFullScreenClientV0: the page asks, it began, it is over, it began to end (with a listener to answer).
#[repr(C)]
pub struct FullScreenClientV0 {
    pub version: i32,
    pub client_info: *const c_void,
    pub slots: [*const c_void; 4],
}

/// WKFindOptions.
pub mod find {
    pub const CASE_INSENSITIVE: u32 = 1;
    pub const BACKWARDS: u32 = 8;
    pub const WRAP_AROUND: u32 = 16;
    pub const SHOW_HIGHLIGHT: u32 = 128;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn client_layouts_match_webkit_headers() {
        // Base is an int padded to 8 bytes plus a pointer, then one pointer per callback.
        assert_eq!(std::mem::size_of::<StateClientV0>(), 16 + 21 * 8);
        assert_eq!(std::mem::offset_of!(StateClientV0, callbacks), 16);
        assert_eq!(std::mem::offset_of!(UiClientV13, slots), 16);
        assert_eq!(std::mem::size_of::<UiClientV13>(), 16 + 72 * 8);
        const { assert!(ui::RUN_JAVASCRIPT_PROMPT < 72) };
        assert_eq!((std::mem::size_of::<PrintPaper>(), std::mem::size_of::<Rect>()), (24, 32));
        assert_eq!(std::mem::offset_of!(NavigationClientV3, slots), 16);
        assert_eq!(std::mem::size_of::<NavigationClientV3>(), 16 + 27 * 8);
        assert_eq!(std::mem::size_of::<DownloadClientV0>(), 16 + 6 * 8);
        assert_eq!(std::mem::size_of::<FindClientV0>(), 16 + 3 * 8);
        assert_eq!(std::mem::size_of::<ContextMenuClientV2>(), 16 + 4 * 8);
        assert_eq!(std::mem::size_of::<FullScreenClientV0>(), 16 + 4 * 8);
    }

    #[test]
    fn strings_get_one_nul() {
        assert_eq!(nul_terminated("ab"), b"ab\0");
        assert_eq!(nul_terminated("a\0b"), b"ab\0");
    }
}
