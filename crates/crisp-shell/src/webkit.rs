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
    WKPreferencesCreate: fn() -> Ref;
    WKPreferencesSetAcceleratedCompositingEnabled: fn(Ref, bool);
    WKPageConfigurationCreate: fn() -> Ref;
    WKPageConfigurationSetContext: fn(Ref, Ref);
    WKPageConfigurationSetPreferences: fn(Ref, Ref);
    WKPageConfigurationSetWebsiteDataStore: fn(Ref, Ref);
    WKPageConfigurationSetUserContentController: fn(Ref, Ref);
    WKUserContentControllerCreate: fn() -> Ref;
    WKUserContentControllerAddUserContentFilter: fn(Ref, Ref);
    WKUserContentExtensionStoreCreate: fn(Ref) -> Ref;
    WKUserContentExtensionStoreCompile: fn(Ref, Ref, Ref, *const c_void, RuleListFunction);
    WKUserContentExtensionStoreLookup: fn(Ref, Ref, *const c_void, RuleListFunction);
    WKViewCreate: fn(RECT, Ref, HWND) -> Ref;
    WKViewGetWindow: fn(Ref) -> HWND;
    WKViewGetPage: fn(Ref) -> Ref;
    WKViewSetIsInWindow: fn(Ref, bool);
    WKPageLoadURL: fn(Ref, Ref);
    WKPageReload: fn(Ref);
    WKPageStopLoading: fn(Ref);
    WKPageGoBack: fn(Ref);
    WKPageGoForward: fn(Ref);
    WKPageCanGoBack: fn(Ref) -> bool;
    WKPageCanGoForward: fn(Ref) -> bool;
    WKPageCopyTitle: fn(Ref) -> Ref;
    WKPageCopyActiveURL: fn(Ref) -> Ref;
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
    // Tab sleeping. An odd context makes WKPageCopySessionState return a session object instead
    // of encoded data; a null filter keeps every history item.
    WKPageCopySessionState: fn(Ref, *const c_void, *const c_void) -> Ref;
    WKPageRestoreFromSessionState: fn(Ref, Ref);
    WKPageGetProcessIdentifier: fn(Ref) -> i32;
    WKPageIsPlayingAudio: fn(Ref) -> bool;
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
    pub const CREATE_NEW_PAGE: usize = 57;
    pub const RUN_JAVASCRIPT_ALERT: usize = 58;
    pub const RUN_JAVASCRIPT_CONFIRM: usize = 59;
    pub const RUN_JAVASCRIPT_PROMPT: usize = 60;
}

/// WKPageNavigationClientV0: version, clientInfo, then 21 callbacks (see
/// WKPageNavigationClient.h). Unset callbacks keep WebKit's defaults (allow the navigation).
#[repr(C)]
pub struct NavigationClientV0 {
    pub version: i32,
    pub client_info: *const c_void,
    pub slots: [*const c_void; 21],
}

/// Slots in WKPageNavigationClientV0.
pub mod nav {
    pub const DID_FAIL_PROVISIONAL_NAVIGATION: usize = 5;
    pub const DID_COMMIT_NAVIGATION: usize = 6;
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
        assert_eq!(std::mem::offset_of!(NavigationClientV0, slots), 16);
        assert_eq!(std::mem::size_of::<NavigationClientV0>(), 16 + 21 * 8);
    }

    #[test]
    fn strings_get_one_nul() {
        assert_eq!(nul_terminated("ab"), b"ab\0");
        assert_eq!(nul_terminated("a\0b"), b"ab\0");
    }
}
