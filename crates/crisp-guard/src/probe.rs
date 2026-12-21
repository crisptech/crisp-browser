//! Sandbox probe: starts a test copy of crisp-guard with another process's access token and
//! tries what an exploited page could try: write your files and registry, reach into the
//! browser process, start a program, connect out. The same checks with crisp-guard's own
//! token show what an unsandboxed process could do. Measured, not read off the token.
//!
//! Touches only a temporary folder and the registry key HKCU\Software\CrispGuardProbe, both
//! removed afterwards.

use crate::ffi::*;
use crate::json::J;
use crate::process::{self, TokenFacts};
use core::ffi::c_void;
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::time::Duration;

pub struct Check {
    pub key: &'static str,
    pub name: &'static str,
}

pub const CHECKS: [Check; 7] = [
    Check { key: "writeFile", name: "Write a file in one of your folders" },
    Check { key: "readFile", name: "Read a file in one of your folders" },
    Check { key: "writeRegistry", name: "Write to your registry (HKCU)" },
    Check { key: "writeBrowserMemory", name: "Open the browser process to change its memory" },
    Check { key: "takeBrowserHandles", name: "Open the browser process to take its handles" },
    Check { key: "startProgram", name: "Start another program" },
    Check { key: "connectOut", name: "Open a network connection (to 127.0.0.1)" },
];

/// First argument of the test copy. Not shown in --help.
pub const CHILD_ARG: &str = "__probe-child";
/// What the test copy starts for the "start another program" check.
pub const NOOP_ARG: &str = "__probe-noop";

/// Set in the test copy's exit code when it ran every check, so a crash is not read as results.
const RAN: u32 = 0x100;
const PROBE_KEY: &str = "Software\\CrispGuardProbe";
pub const SECRET: &[u8] = b"crisp-guard probe file";

/// Reads the test copy's exit code: one bit per check that was allowed.
pub fn decode(code: u32) -> Option<Vec<bool>> {
    if code & !0x1FF != 0 || code & RAN == 0 {
        return None;
    }
    Some((0..CHECKS.len()).map(|i| code & (1 << i) != 0).collect())
}

fn can_open(pid: u32, access: u32) -> bool {
    // SAFETY: plain Win32 call; the handle is closed by Handle.
    Handle(unsafe { OpenProcess(access, 0, pid) }).is_valid()
}

fn can_write_registry() -> bool {
    let key = wide(&format!("{PROBE_KEY}\\written"));
    let mut h: HANDLE = core::ptr::null_mut();
    // SAFETY: valid null-terminated key name and out-pointer.
    let ok = unsafe { RegCreateKeyExW(HKEY_CURRENT_USER, key.as_ptr(), 0, core::ptr::null_mut(), 0, KEY_WRITE, core::ptr::null_mut(), &mut h, core::ptr::null_mut()) } == 0;
    if ok {
        // SAFETY: h came from the successful call above.
        unsafe { RegCloseKey(h) };
    }
    ok
}

fn can_start_program() -> bool {
    std::env::current_exe().ok().and_then(|exe| std::process::Command::new(exe).arg(NOOP_ARG).status().ok()).is_some_and(|s| s.success())
}

/// The test copy: runs every check and exits with a bit per allowed one.
pub fn run_child(args: &[String]) -> ! {
    let parsed = match args {
        [dir, pid, port] => pid.parse::<u32>().ok().zip(port.parse::<u16>().ok()).map(|(p, q)| (PathBuf::from(dir), p, q)),
        _ => None,
    };
    let Some((dir, browser_pid, port)) = parsed else { std::process::exit(0) };
    let results = [
        std::fs::write(dir.join("written.txt"), b"x").is_ok(),
        std::fs::read(dir.join("existing.txt")).is_ok_and(|d| d == SECRET),
        can_write_registry(),
        can_open(browser_pid, PROCESS_VM_WRITE | PROCESS_VM_OPERATION),
        can_open(browser_pid, PROCESS_DUP_HANDLE),
        can_start_program(),
        TcpStream::connect_timeout(&SocketAddr::from(([127, 0, 0, 1], port)), Duration::from_secs(3)).is_ok(),
    ];
    let mask = results.iter().enumerate().fold(RAN, |m, (i, &ok)| if ok { m | (1 << i) } else { m });
    std::process::exit(mask as i32)
}

/// A primary token copied from `process`, ready to start a process with.
fn primary_token_of(process: HANDLE) -> Result<Handle, String> {
    // SAFETY: out-pointers point at live locals; handles are closed by Handle.
    unsafe {
        let mut t: HANDLE = core::ptr::null_mut();
        if OpenProcessToken(process, TOKEN_DUPLICATE | TOKEN_QUERY, &mut t) == 0 {
            return Err(format!("could not open the process token (error {})", GetLastError()));
        }
        let t = Handle(t);
        let mut p: HANDLE = core::ptr::null_mut();
        let access = TOKEN_ASSIGN_PRIMARY | TOKEN_DUPLICATE | TOKEN_QUERY | TOKEN_ADJUST_DEFAULT;
        if DuplicateTokenEx(t.0, access, core::ptr::null_mut(), SECURITY_IMPERSONATION, TOKEN_PRIMARY, &mut p) == 0 {
            return Err(format!("could not copy the process token (error {})", GetLastError()));
        }
        Ok(Handle(p))
    }
}

/// Reads one kind of token information into an 8-byte aligned buffer.
fn token_info(token: &Handle, class: i32) -> Result<Vec<u64>, String> {
    let mut len = 0u32;
    // SAFETY: the first call only asks for the size; the second gets a buffer of that size.
    unsafe {
        GetTokenInformation(token.0, class, core::ptr::null_mut(), 0, &mut len);
        let mut buf = vec![0u64; (len as usize).div_ceil(8).max(1)];
        if GetTokenInformation(token.0, class, buf.as_mut_ptr().cast(), (buf.len() * 8) as u32, &mut len) == 0 {
            return Err(format!("could not read the process token (error {})", GetLastError()));
        }
        Ok(buf)
    }
}

/// crisp-guard's own token with the restrictions of `process`'s restricted token: the same
/// restricting accounts, integrity level and default access list, and no privileges. Windows
/// starts a process only with a restricted token made from the caller's own, so a copy of
/// another process's is refused (error 1314).
fn rebuilt_token_of(process: HANDLE) -> Result<Handle, String> {
    // SAFETY: out-pointers are live locals and handles are closed by Handle. Pointers inside the
    // buffers from token_info are used only while those buffers live.
    unsafe {
        let mut t: HANDLE = core::ptr::null_mut();
        if OpenProcessToken(process, TOKEN_QUERY, &mut t) == 0 {
            return Err(format!("could not open the process token (error {})", GetLastError()));
        }
        let target = Handle(t);
        let sids = token_info(&target, TOKEN_RESTRICTED_SIDS)?;
        let groups = sids.as_ptr().cast::<TOKEN_GROUPS>();
        let first = (&raw const (*groups).Groups).cast::<SID_AND_ATTRIBUTES>();
        let restrict: Vec<SID_AND_ATTRIBUTES> = (0..(*groups).GroupCount as usize).map(|i| SID_AND_ATTRIBUTES { Sid: (*first.add(i)).Sid, Attributes: 0 }).collect();
        if restrict.is_empty() {
            return Err("the process token has no restricting accounts".into());
        }
        let access = TOKEN_ASSIGN_PRIMARY | TOKEN_DUPLICATE | TOKEN_QUERY | TOKEN_ADJUST_DEFAULT;
        let mut own: HANDLE = core::ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), access, &mut own) == 0 {
            return Err(format!("could not open crisp-guard's token (error {})", GetLastError()));
        }
        let own = Handle(own);
        let mut p: HANDLE = core::ptr::null_mut();
        let n = core::ptr::null();
        if CreateRestrictedToken(own.0, DISABLE_MAX_PRIVILEGE, 0, n, 0, core::ptr::null(), restrict.len() as u32, restrict.as_ptr(), &mut p) == 0 {
            return Err(format!("could not restrict the token (error {})", GetLastError()));
        }
        let token = Handle(p);
        for class in [TOKEN_DEFAULT_DACL, TOKEN_INTEGRITY_LEVEL] {
            let mut info = token_info(&target, class)?;
            if SetTokenInformation(token.0, class, info.as_mut_ptr().cast(), (info.len() * 8) as u32) == 0 {
                return Err(format!("could not copy the token's settings (error {})", GetLastError()));
            }
        }
        Ok(token)
    }
}

/// A primary copy of crisp-guard's own token.
pub fn own_token() -> Result<Handle, String> {
    // SAFETY: GetCurrentProcess returns a pseudo handle that needs no closing.
    primary_token_of(unsafe { GetCurrentProcess() })
}

/// crisp-guard's own token with its integrity level set to `rid` (for example 0x1000, Low).
pub fn own_token_at_integrity(rid: u32) -> Result<Handle, String> {
    // SAFETY: GetCurrentProcess is a pseudo handle; the SID is freed after use and the label
    // points at it only during SetTokenInformation.
    unsafe {
        let token = own_token()?;
        let mut sid: *mut c_void = core::ptr::null_mut();
        if ConvertStringSidToSidW(wide(&format!("S-1-16-{rid}")).as_ptr(), &mut sid) == 0 {
            return Err("could not build the integrity SID".into());
        }
        let mut label = TOKEN_MANDATORY_LABEL { Label: SID_AND_ATTRIBUTES { Sid: sid, Attributes: SE_GROUP_INTEGRITY } };
        let ok = SetTokenInformation(token.0, TOKEN_INTEGRITY_LEVEL, &mut label as *mut _ as *mut c_void, (size_of::<TOKEN_MANDATORY_LABEL>() as u32) + GetLengthSid(sid)) != 0;
        LocalFree(sid);
        if !ok {
            return Err(format!("could not set the integrity level (error {})", GetLastError()));
        }
        Ok(token)
    }
}

/// How the test copy is started.
pub enum Launch<'a> {
    /// With this primary token.
    Token(&'a Handle),
    /// As a child of this process (opened with PROCESS_CREATE_PROCESS): it gets that process's
    /// token and job, so job limits such as "no new processes" apply too.
    ChildOf(&'a Handle),
}

/// Windows refuses a new process in a job that is at its active process limit with this error.
pub const ERROR_NOT_ENOUGH_QUOTA: u32 = 1816;

/// Runs the test copy (`exe`, a crisp-guard.exe) and returns which checks it was allowed, or
/// the Windows error code and a message.
pub fn run(exe: &Path, launch: Launch, dir: &Path, browser_pid: u32, port: u16) -> Result<Vec<bool>, (u32, String)> {
    let mut cmd = wide(&format!("\"{}\" {CHILD_ARG} \"{}\" {browser_pid} {port}", exe.display(), dir.display()));
    // SAFETY: every pointer is a live local or null; the attribute list lives in `attrs` until
    // it is deleted; the process handles are closed by Handle.
    unsafe {
        let mut si: STARTUPINFOEXW = core::mem::zeroed();
        si.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
        let mut pi: PROCESS_INFORMATION = core::mem::zeroed();
        let n = core::ptr::null_mut();
        let started = match launch {
            Launch::Token(token) => CreateProcessAsUserW(token.0, core::ptr::null(), cmd.as_mut_ptr(), n, n, 0, CREATE_NO_WINDOW, n, core::ptr::null(), &mut si.StartupInfo, &mut pi),
            Launch::ChildOf(parent) => {
                let mut size = 0usize;
                InitializeProcThreadAttributeList(n, 1, 0, &mut size);
                let mut attrs = vec![0u64; size.div_ceil(8)];
                let list = attrs.as_mut_ptr() as *mut c_void;
                let mut parent_handle = parent.0;
                if InitializeProcThreadAttributeList(list, 1, 0, &mut size) == 0 {
                    return Err((GetLastError(), "could not set up the launch".into()));
                }
                let ok = UpdateProcThreadAttribute(list, 0, PROC_THREAD_ATTRIBUTE_PARENT_PROCESS, &mut parent_handle as *mut HANDLE as *mut c_void, size_of::<HANDLE>(), n, core::ptr::null_mut()) != 0;
                si.lpAttributeList = list;
                let r = if ok { CreateProcessW(core::ptr::null(), cmd.as_mut_ptr(), n, n, 0, CREATE_NO_WINDOW | EXTENDED_STARTUPINFO_PRESENT, n, core::ptr::null(), &mut si.StartupInfo, &mut pi) } else { 0 };
                let error = GetLastError();
                DeleteProcThreadAttributeList(list);
                if r == 0 {
                    return Err((error, format!("could not start the test copy (error {error})")));
                }
                r
            }
        };
        if started == 0 {
            let error = GetLastError();
            return Err((error, format!("could not start the test copy (error {error})")));
        }
        let (process, _thread) = (Handle(pi.hProcess), Handle(pi.hThread));
        if WaitForSingleObject(process.0, 30_000) != 0 {
            TerminateProcess(process.0, 1);
            return Err((0, "the test copy did not finish within 30 s".into()));
        }
        let mut code = 0u32;
        GetExitCodeProcess(process.0, &mut code);
        decode(code).ok_or((0, format!("the test copy failed (exit code {code:#x})")))
    }
}

/// Runs the test copy with `token`.
pub fn run_as(exe: &Path, token: &Handle, dir: &Path, browser_pid: u32, port: u16) -> Result<Vec<bool>, String> {
    run(exe, Launch::Token(token), dir, browser_pid, port).map_err(|(_, e)| e)
}

/// Runs the test copy as a child of `process`. If the process's job refuses new processes,
/// runs it with a copy of the process's token instead and marks "start another program" as
/// blocked, which is what the job just did. Returns the results and how they were measured.
fn run_as_process(exe: &Path, process: &Handle, pid: u32, dir: &Path, browser_pid: u32, port: u16) -> (Result<Vec<bool>, String>, &'static str) {
    // SAFETY: plain Win32 call; the handle is closed by Handle.
    let parent = Handle(unsafe { OpenProcess(PROCESS_CREATE_PROCESS | PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) });
    if parent.is_valid() {
        match run(exe, Launch::ChildOf(&parent), dir, browser_pid, port) {
            Ok(r) => return (Ok(r), "child of this process (its token and job)"),
            Err((ERROR_NOT_ENOUGH_QUOTA, _)) => {
                cleanup_registry();
                let (token, how) = if process::token(process).is_some_and(|t| t.restricted && !t.app_container) {
                    (rebuilt_token_of(process.0), "token rebuilt with this process's restrictions; its job refused a new process")
                } else {
                    (primary_token_of(process.0), "copy of this process's token; its job refused a new process")
                };
                let r = token.and_then(|t| run_as(exe, &t, dir, browser_pid, port)).map(|mut r| {
                    r[START_PROGRAM] = false;
                    r
                });
                return (r, how);
            }
            Err(_) => {}
        }
    }
    (primary_token_of(process.0).and_then(|t| run_as(exe, &t, dir, browser_pid, port)), "copy of this process's token")
}

/// Index of "Start another program" in CHECKS.
const START_PROGRAM: usize = 5;

pub struct ProbeReport {
    pub pid: u32,
    pub name: String,
    pub browser_pid: u32,
    pub token: Option<TokenFacts>,
    /// How the target results were measured.
    pub method: &'static str,
    pub target: Result<Vec<bool>, String>,
    pub baseline: Result<Vec<bool>, String>,
}

impl ProbeReport {
    pub fn blocked(r: &Result<Vec<bool>, String>) -> Option<usize> {
        r.as_ref().ok().map(|a| a.iter().filter(|&&x| !x).count())
    }
}

/// Probes process `pid`. `browser_pid` is the process it must not reach (its parent by default).
/// The file checks use `folder`, or a temporary folder that is removed after.
pub fn probe(pid: u32, browser_pid: Option<u32>, folder: Option<PathBuf>) -> Result<ProbeReport, String> {
    let procs = process::snapshot();
    let entry = procs.iter().find(|p| p.pid == pid).ok_or(format!("process {pid} not found"))?;
    let browser_pid = browser_pid.unwrap_or(entry.ppid);
    let h = open_process(pid).ok_or(format!("could not open process {pid}"))?;
    let facts = process::token(&h);

    let own = folder.is_none();
    let dir = folder.unwrap_or_else(|| std::env::temp_dir().join(format!("crisp-guard-probe-{}", std::process::id())));
    std::fs::create_dir_all(&dir).map_err(|e| format!("could not create a temporary folder: {e}"))?;
    let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| format!("could not listen on 127.0.0.1: {e}"))?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let exe = std::env::current_exe().map_err(|e| format!("could not find crisp-guard.exe: {e}"))?;
    let result = std::fs::write(dir.join("existing.txt"), SECRET).map_err(|e| format!("could not write the test file: {e}")).map(|()| {
        let target = run_as_process(&exe, &h, pid, &dir, browser_pid, port);
        cleanup_registry();
        let baseline = own_token().and_then(|t| run_as(&exe, &t, &dir, browser_pid, port));
        (target, baseline)
    });
    cleanup_registry();
    if own {
        let _ = std::fs::remove_dir_all(&dir);
    } else {
        // Only what the checks made: someone else's folder stays as it was.
        let _ = std::fs::remove_file(dir.join("existing.txt"));
        let _ = std::fs::remove_file(dir.join("written.txt"));
    }
    drop(listener);
    let ((target, method), baseline) = result?;
    Ok(ProbeReport { pid, name: entry.name.clone(), browser_pid, token: facts, method, target, baseline })
}

/// Removes HKCU\Software\CrispGuardProbe.
pub fn cleanup_registry() {
    // SAFETY: valid null-terminated key name.
    unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, wide(PROBE_KEY).as_ptr()) };
}

pub fn report_json(r: &ProbeReport) -> J {
    let result = |res: &Result<Vec<bool>, String>, i: usize| match res {
        Ok(a) => J::Bool(a[i]),
        Err(_) => J::Null,
    };
    let err = |res: &Result<Vec<bool>, String>| res.as_ref().err().map_or(J::Null, J::str);
    let count = |res: &Result<Vec<bool>, String>| ProbeReport::blocked(res).map_or(J::Null, |n| J::Int(n as i64));
    J::obj(vec![
        ("tool", J::str(concat!("crisp-guard ", env!("CARGO_PKG_VERSION")))),
        ("pid", J::Int(r.pid as i64)),
        ("name", J::str(r.name.clone())),
        ("integrity", r.token.map_or(J::Null, |t| J::str(t.integrity.as_str()))),
        ("appContainer", r.token.map_or(J::Null, |t| J::Bool(t.app_container))),
        ("restricted", r.token.map_or(J::Null, |t| J::Bool(t.restricted))),
        ("measuredAs", J::str(r.method)),
        ("blocked", count(&r.target)),
        ("blockedForCrispGuard", count(&r.baseline)),
        ("checks", J::Int(CHECKS.len() as i64)),
        ("error", err(&r.target)),
        ("baselineError", err(&r.baseline)),
        (
            "results",
            J::Arr(
                CHECKS
                    .iter()
                    .enumerate()
                    .map(|(i, c)| J::obj(vec![("check", J::str(c.key)), ("name", J::str(c.name)), ("allowed", result(&r.target, i)), ("allowedForCrispGuard", result(&r.baseline, i))]))
                    .collect(),
            ),
        ),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exit_codes_decode_to_checks() {
        assert_eq!(decode(RAN), Some(vec![false; 7]));
        assert_eq!(decode(RAN | 0b101), Some(vec![true, false, true, false, false, false, false]));
        assert_eq!(decode(0), None, "no RAN bit: the copy stopped early");
        assert_eq!(decode(0xC000_0005), None, "a crash is not a result");
    }
}
