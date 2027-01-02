//! Test-only remote control, compiled only with `--features automation` (never in release
//! builds or the zip). The site compatibility run (`trial\run-compat.js crisp`) uses it to load
//! pages and read them, as Playwright does for the other engines.
//!
//! Turned on by `CRISP_AUTOMATION_PORT`: the browser listens on 127.0.0.1 at that port, one
//! connection at a time. A request is `<COMMAND> <length>\n` and `length` bytes of UTF-8; the
//! answer is `OK <length>\n<text>` or `ERR <length>\n<text>`. Commands:
//! - `PING`: `ready` once the filter lists are attached (pages load unblocked before), else `loading`.
//! - `LOAD <url>`: types the address into the address bar and goes, as a user would.
//! - `EVAL <script>`: runs the script in the active tab's page (as a user gesture); its value must
//!   be a string (wrap objects in `JSON.stringify`).
//! - `VIEW <script>`: the body of an async function in the viewer of the PDF in the active tab.
//!
//! `CRISP_TEST_NET=http://127.0.0.1:<port>` sends all traffic through that proxy and accepts any
//! certificate, so that a test can play made-up HTTPS and HTTP sites (`trial\mixed-shell.ps1`).
//! `CRISP_TEST_FREE_SOUND=1` lets pages start Web Audio without a click, which most of the official
//! tests expect (`trial\run-webaudio-tests.js`).
//!
//! Requests are posted to the window procedure (`WM_AUTOMATION`), like every other event.

use crate::webkit::Ref;
use crate::win32::{GetModuleHandleW, GetProcAddress, HWND, PostMessageW, WM_APP, wide};
use std::ffi::c_void;
use std::io::{BufRead, BufReader, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::sync::mpsc::{Sender, channel};
use std::time::Duration;

/// lParam: Box<Request>, owned by the receiver.
pub const WM_AUTOMATION: u32 = WM_APP + 9;

#[derive(Debug, PartialEq)]
pub enum Command {
    Ping,
    Load(String),
    Eval(String),
    View(String),
}

pub struct Request {
    pub command: Command,
    pub reply: Sender<Result<String, String>>,
}

type EvaluateFn = unsafe extern "C" fn(Ref, Ref, *const c_void, unsafe extern "C" fn(Ref, Ref, *const c_void));
type TypeIdFn = unsafe extern "C" fn(Ref) -> usize;
type StringTypeIdFn = unsafe extern "C" fn() -> usize;

struct Functions {
    evaluate: EvaluateFn,
    type_id: TypeIdFn,
    string_type_id: StringTypeIdFn,
}

fn functions() -> Option<Functions> {
    let name = wide("WebKit2.dll");
    // SAFETY: WebKit2.dll is loaded before the window opens; names are NUL-terminated.
    unsafe {
        let module = GetModuleHandleW(name.as_ptr());
        let evaluate = GetProcAddress(module, c"WKPageEvaluateJavaScriptInMainFrame".as_ptr().cast());
        let type_id = GetProcAddress(module, c"WKGetTypeID".as_ptr().cast());
        let string_type_id = GetProcAddress(module, c"WKStringGetTypeID".as_ptr().cast());
        if module.is_null() || evaluate.is_null() || type_id.is_null() || string_type_id.is_null() {
            return None;
        }
        // SAFETY: signatures from WebKit's WKPage.h and WKBase.h.
        Some(Functions {
            evaluate: std::mem::transmute::<*const c_void, EvaluateFn>(evaluate),
            type_id: std::mem::transmute::<*const c_void, TypeIdFn>(type_id),
            string_type_id: std::mem::transmute::<*const c_void, StringTypeIdFn>(string_type_id),
        })
    }
}

/// The proxy of a test that plays its own sites. Only this PC can be named.
fn test_net() -> Option<String> {
    std::env::var("CRISP_TEST_NET").ok().filter(|v| v.starts_with("http://127.0.0.1:"))
}

fn exported<F: Copy>(name: &std::ffi::CStr) -> Option<F> {
    let dll = wide("WebKit2.dll");
    // SAFETY: names are NUL-terminated; F is a function pointer type matching WebKit's header, checked
    // by the callers below.
    unsafe {
        let f = GetProcAddress(GetModuleHandleW(dll.as_ptr()), name.as_ptr().cast());
        assert_eq!(size_of::<F>(), size_of_val(&f));
        (!f.is_null()).then(|| std::mem::transmute_copy(&f))
    }
}

/// Mutes the page when a script drives the browser (`CRISP_AUTOMATION_PORT`) or `test-mute.txt` lies next to
/// crisp.exe: tests visit sites that play videos, and nobody should hear them. The page plays on and is not told.
pub fn mute(page: Ref) {
    let quiet = std::env::var_os("CRISP_AUTOMATION_PORT").is_some()
        || std::env::current_exe().is_ok_and(|exe| exe.with_file_name("test-mute.txt").exists());
    if quiet && let Some(set) = exported::<unsafe extern "C" fn(Ref, u32)>(c"WKPageSetMuted") {
        // SAFETY: a live page; 1 is kWKMediaAudioMuted.
        unsafe { set(page, 1) };
    }
}

/// Sends the data store's traffic through the test's proxy.
pub fn use_test_net(api: &crate::webkit::Api, store: Ref) {
    let Some(proxy) = test_net() else { return };
    let Some(set) = exported::<unsafe extern "C" fn(Ref, Ref, Ref)>(c"WKWebsiteDataStoreEnableCustomNetworkProxySettings") else { return };
    let (url, ignore) = (api.url(&proxy), api.string(""));
    // SAFETY: live objects; WebKit copies the address and the text.
    unsafe { set(store, url, ignore) };
    api.release(url);
    api.release(ignore);
}

/// Web Audio without a click, when a test asks for it.
pub fn free_sound(api: &crate::webkit::Api, preferences: Ref) {
    if std::env::var_os("CRISP_TEST_FREE_SOUND").is_none() {
        return;
    }
    let Some(set) = exported::<unsafe extern "C" fn(Ref, bool, Ref)>(c"WKPreferencesSetBoolValueForKeyForTesting") else { return };
    let key = api.string("WebAudioRequiresUserGesture");
    // SAFETY: live objects; WebKit copies the key.
    unsafe { set(preferences, false, key) };
    api.release(key);
}

/// The navigation client's answer to a certificate that cannot be verified: null (refused, as in every
/// release) unless a test plays its own sites.
pub fn challenge_callback() -> *const c_void {
    if test_net().is_some() { accept as *const c_void } else { std::ptr::null() }
}

unsafe extern "C" fn accept(_page: Ref, challenge: Ref, _info: *const c_void) {
    let api = crate::browser::wk();
    let (Some(listener), Some(credential), Some(answer)) = (
        exported::<unsafe extern "C" fn(Ref) -> Ref>(c"WKAuthenticationChallengeGetDecisionListener"),
        exported::<unsafe extern "C" fn(Ref, Ref, u32) -> Ref>(c"WKCredentialCreate"),
        exported::<unsafe extern "C" fn(Ref, Ref)>(c"WKAuthenticationDecisionListenerUseCredential"),
    ) else { return };
    let text = api.string("test");
    // SAFETY: the challenge is live for this callback; what is created here is released.
    unsafe {
        let c = credential(text, text, 0);
        answer(listener(challenge), c);
        api.release(c);
    }
    api.release(text);
}

/// Starts listening when `CRISP_AUTOMATION_PORT` is set.
pub fn start(main: HWND) {
    let Some(port) = std::env::var("CRISP_AUTOMATION_PORT").ok().and_then(|p| p.parse::<u16>().ok()) else { return };
    let Ok(listener) = TcpListener::bind((Ipv4Addr::LOCALHOST, port)) else { return };
    let main = main as usize;
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            // A script in a page that is just being replaced never answers; the next connection must not wait for it.
            std::thread::spawn(move || serve(stream, main as HWND));
        }
    });
}

/// Largest request body accepted (a script or a URL).
const MAX_BODY: usize = 16 << 20;

/// Reads one request: `<CMD> <len>\n` and `len` bytes of UTF-8. `None` when the connection ended
/// or broke off mid-request; `Some(Err)` for a request that was read but cannot be run.
fn read_request(reader: &mut impl BufRead) -> Option<Result<Command, String>> {
    let mut head = String::new();
    if reader.read_line(&mut head).unwrap_or(0) == 0 {
        return None;
    }
    let mut parts = head.trim_end().splitn(2, ' ');
    let name = parts.next().unwrap_or("").to_string();
    let len: usize = parts.next().and_then(|n| n.parse().ok()).unwrap_or(0);
    if len > MAX_BODY {
        return None;
    }
    let mut body = vec![0u8; len];
    reader.read_exact(&mut body).ok()?;
    let text = String::from_utf8_lossy(&body).into_owned();
    Some(match name.as_str() {
        "PING" => Ok(Command::Ping),
        "LOAD" => Ok(Command::Load(text)),
        "EVAL" => Ok(Command::Eval(text)),
        "VIEW" => Ok(Command::View(text)),
        _ => Err(format!("unknown command {name}")),
    })
}

/// `OK <len>\n<text>` or `ERR <len>\n<text>`, the length in bytes.
fn encode_answer(answer: &Result<String, String>) -> Vec<u8> {
    let (status, text) = match answer {
        Ok(t) => ("OK", t),
        Err(t) => ("ERR", t),
    };
    format!("{status} {}\n{text}", text.len()).into_bytes()
}

fn serve(stream: TcpStream, main: HWND) {
    let Ok(writer) = stream.try_clone() else { return };
    let mut reader = BufReader::new(stream);
    let mut writer = writer;
    while let Some(request) = read_request(&mut reader) {
        let answer = match request {
            Err(e) => Err(e),
            Ok(command) => {
                let (tx, rx) = channel();
                let request = Box::into_raw(Box::new(Request { command, reply: tx }));
                // SAFETY: the window procedure takes ownership of the box.
                if unsafe { PostMessageW(main, WM_AUTOMATION, 0, request as isize) } == 0 {
                    // SAFETY: not posted, so still ours.
                    drop(unsafe { Box::from_raw(request) });
                    Err("the window is gone".to_string())
                } else {
                    rx.recv_timeout(Duration::from_secs(45)).unwrap_or_else(|_| Err("no answer in 45 s".to_string()))
                }
            }
        };
        if writer.write_all(&encode_answer(&answer)).is_err() {
            return;
        }
    }
}

/// Runs `script` in `page`'s main frame and answers through `reply` when WebKit calls back.
pub fn evaluate(api: &'static crate::webkit::Api, page: Ref, script: &str, reply: Sender<Result<String, String>>) {
    let Some(f) = functions() else {
        let _ = reply.send(Err("WebKit2.dll has no WKPageEvaluateJavaScriptInMainFrame".to_string()));
        return;
    };
    let s = api.string(script);
    let context = Box::into_raw(Box::new((reply, api))) as *const c_void;
    // SAFETY: page is live; the script string is released after the call (WebKit copies it);
    // on_result takes back the context box exactly once.
    unsafe { (f.evaluate)(page, s, context, on_result) };
    api.release(s);
}

/// The same in the viewer of the PDF the page shows; `script` is the body of an async function.
pub fn evaluate_viewer(api: &'static crate::webkit::Api, page: Ref, script: &str, reply: Sender<Result<String, String>>) {
    let Some(viewer) = crate::pdf::viewer(page, std::ptr::null()) else {
        let _ = reply.send(Err("no PDF".to_string()));
        return;
    };
    let s = api.string(script);
    let context = Box::into_raw(Box::new((reply, api))) as *const c_void;
    // SAFETY: as in evaluate.
    unsafe { (api.WKPageCallPDFViewer)(page, viewer, s, context, Some(on_result)) };
    api.release(s);
}

unsafe extern "C" fn on_result(result: Ref, _error: Ref, context: *const c_void) {
    // SAFETY: evaluate() made this box and WebKit calls back once.
    let (reply, api) = *unsafe { Box::from_raw(context as *mut (Sender<Result<String, String>>, &'static crate::webkit::Api)) };
    let answer = match functions() {
        _ if result.is_null() => Err("the script failed or returned undefined".to_string()),
        // SAFETY: result is a live WKTypeRef for the duration of this callback (not retained).
        Some(f) if unsafe { (f.type_id)(result) == (f.string_type_id)() } => Ok(api.read_string(result)),
        _ => Err("the script's value is not a string".to_string()),
    };
    let _ = reply.send(answer);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(bytes: &[u8]) -> Option<Result<Command, String>> {
        read_request(&mut BufReader::new(bytes))
    }

    #[test]
    fn reads_each_command() {
        assert_eq!(read(b"PING 0\n"), Some(Ok(Command::Ping)));
        assert_eq!(read(b"LOAD 19\nhttps://example.org"), Some(Ok(Command::Load("https://example.org".into()))));
        assert_eq!(read("EVAL 14\nreturn 'caf\u{e9}'".as_bytes()), Some(Ok(Command::Eval("return 'caf\u{e9}'".into()))));
    }

    #[test]
    fn lengths_count_bytes_and_requests_follow_each_other() {
        let mut reader = BufReader::new("EVAL 2\n\u{e9}PING 0\n".as_bytes());
        assert_eq!(read_request(&mut reader), Some(Ok(Command::Eval("\u{e9}".into()))));
        assert_eq!(read_request(&mut reader), Some(Ok(Command::Ping)));
        assert_eq!(read_request(&mut reader), None);
    }

    #[test]
    fn refuses_unknown_short_and_oversized_requests() {
        assert_eq!(read(b"QUIT 0\n"), Some(Err("unknown command QUIT".into())));
        assert_eq!(read(b"LOAD 50\nhttps://"), None);
        assert_eq!(read(format!("EVAL {}\n", MAX_BODY + 1).as_bytes()), None);
        assert_eq!(read(b""), None);
    }

    #[test]
    fn answers_carry_their_byte_length() {
        assert_eq!(encode_answer(&Ok("caf\u{e9}".into())), "OK 5\ncaf\u{e9}".as_bytes());
        assert_eq!(encode_answer(&Err("no tab".into())), b"ERR 6\nno tab");
    }
}
