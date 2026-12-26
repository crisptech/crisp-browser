//! Windows asks who is there before Crisp shows a saved password. Windows draws the box (password, PIN or
//! whatever this PC has) and Windows checks the answer; Crisp only learns whether it was the user it
//! runs as. This is for someone else at an unlocked PC. It does not stop a program that runs as the user:
//! that one can open the passwords without Crisp.

use crate::win32::*;

#[derive(Debug, PartialEq)]
pub enum Answer {
    Yes,
    /// The user closed the box.
    No,
    /// Nobody could be asked, or nobody gave the right answer; what to say about it.
    Failed(String),
}

/// Test builds never open Windows' box: the file named by CRISP_TEST_VERIFY holds the answer
/// ("yes", "no" or "failed") and gets a line for every question in a file next to it.
#[cfg(feature = "automation")]
pub fn ask(_owner: HWND, why: &str) -> Answer {
    use std::io::Write;
    let Some(file) = std::env::var_os("CRISP_TEST_VERIFY") else { return Answer::Failed("Windows cannot ask in a test build.".to_string()) };
    let mut log = file.clone();
    log.push(".log");
    if let Ok(mut f) = std::fs::File::options().create(true).append(true).open(log) {
        let _ = writeln!(f, "{why}");
    }
    match std::fs::read_to_string(file).unwrap_or_default().trim() {
        "yes" => Answer::Yes,
        "no" => Answer::No,
        _ => Answer::Failed("Windows could not ask who is there.".to_string()),
    }
}

/// Asks, up to three times. `why` ends up in Windows' box.
#[cfg(not(feature = "automation"))]
pub fn ask(owner: HWND, why: &str) -> Answer {
    windows::ask(owner, why)
}

#[cfg_attr(feature = "automation", allow(dead_code))]
mod windows {
    use super::Answer;
    use crate::lowlabel;
    use crate::store::wipe;
    use crate::win32::*;
    use std::ffi::c_void;
    use std::ptr::{null, null_mut};

    /// More wrong answers could lock the account.
    const TRIES: usize = 3;
    const ERROR_CANCELLED: u32 = 1223;
    const ERROR_LOGON_FAILURE: u32 = 1326;
    const STATUS_WRONG_PASSWORD: i32 = 0xC000_006Au32 as i32;
    pub const STATUS_LOGON_FAILURE: i32 = 0xC000_006Du32 as i32;
    /// The name and password are right, but Windows does not sign the user in with them here. That is
    /// the answer for an account without a password.
    const STATUS_ACCOUNT_RESTRICTION: i32 = 0xC000_006Eu32 as i32;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CloseHandle(h: *mut c_void) -> i32;
    }

    /// CREDUI_INFOW
    #[repr(C)]
    struct CredUiInfo {
        size: u32,
        parent: HWND,
        message: *const u16,
        caption: *const u16,
        banner: *mut c_void,
    }

    /// LSA_STRING
    #[repr(C)]
    struct LsaString {
        len: u16,
        max: u16,
        text: *const u8,
    }

    /// TOKEN_SOURCE
    #[repr(C)]
    struct TokenSource {
        name: [u8; 8],
        id: [u32; 2],
    }

    type Prompt = unsafe extern "system" fn(*const CredUiInfo, u32, *mut u32, *const c_void, u32, *mut *mut c_void, *mut u32, *mut i32, u32) -> u32;
    type Unpack = unsafe extern "system" fn(u32, *const c_void, u32, *mut u16, *mut u32, *mut u16, *mut u32, *mut u16, *mut u32) -> i32;
    type LookupName = unsafe extern "system" fn(*const u16, *const u16, *mut c_void, *mut u32, *mut u16, *mut u32, *mut i32) -> i32;
    #[allow(clippy::type_complexity)]
    type Logon = unsafe extern "system" fn(*mut c_void, *const LsaString, i32, u32, *const c_void, u32, *const c_void, *const TokenSource, *mut *mut c_void, *mut u32, *mut [u32; 2], *mut *mut c_void, *mut [u64; 6], *mut i32) -> i32;

    /// What the user typed, as Windows packed it. Wiped and freed when dropped.
    struct Typed {
        data: *mut c_void,
        len: u32,
    }

    impl Drop for Typed {
        fn drop(&mut self) {
            let Some(free) = system_function("ole32.dll", "CoTaskMemFree\0") else { return };
            // SAFETY: Windows allocated the buffer with this length and gave it away; freed once.
            unsafe {
                wipe(std::slice::from_raw_parts_mut(self.data.cast(), self.len as usize));
                let free: unsafe extern "system" fn(*mut c_void) = std::mem::transmute(free);
                free(self.data);
            }
        }
    }

    pub fn ask(owner: HWND, why: &str) -> Answer {
        const CURRENT_USER_ONLY: u32 = 0x200;
        let failed = |what: &str| Answer::Failed(format!("{what} Nothing was shown."));
        let (Some(prompt), Some(me)) = (system_function("credui.dll", "CredUIPromptForWindowsCredentialsW\0"), lowlabel::user_sid()) else {
            return failed("Windows could not ask who is there.");
        };
        // SAFETY: documented signature.
        let prompt: Prompt = unsafe { std::mem::transmute(prompt) };
        let (caption, message) = (wide("Crisp"), wide(why));
        let info = CredUiInfo { size: size_of::<CredUiInfo>() as u32, parent: owner, message: message.as_ptr(), caption: caption.as_ptr(), banner: null_mut() };
        let mut before = 0;
        for _ in 0..TRIES {
            let (mut package, mut typed) = (0, Typed { data: null_mut(), len: 0 });
            // SAFETY: the texts live until the call returns; on success Windows gives away the buffer.
            let r = unsafe { prompt(&info, before, &mut package, null(), 0, &mut typed.data, &mut typed.len, null_mut(), CURRENT_USER_ONLY) };
            if r != 0 || typed.data.is_null() {
                // Nothing to wipe or free.
                std::mem::forget(typed);
                return if r == ERROR_CANCELLED { Answer::No } else { failed(&format!("Windows could not ask who is there (error {r}).")) };
            }
            // SAFETY: the buffer is valid until `typed` is dropped.
            let data = unsafe { std::slice::from_raw_parts(typed.data.cast::<u8>(), typed.len as usize) };
            match logon(package, data) {
                Ok(sid) if sid == me => return Answer::Yes,
                Ok(_) => return failed("This is another account than the one Crisp runs in."),
                Err(STATUS_ACCOUNT_RESTRICTION) if name_sid(data).as_deref() == Some(me.as_str()) => return Answer::Yes,
                Err(STATUS_LOGON_FAILURE | STATUS_WRONG_PASSWORD) => before = ERROR_LOGON_FAILURE,
                Err(status) => return failed(&format!("Windows could not check the answer (status {status:#010X}).")),
            }
        }
        failed("The answer was wrong three times.")
    }

    /// Has Windows sign the user in with what was typed, and ends that session at once. Gives the ID of
    /// the user, or Windows' status.
    pub fn logon(package: u32, typed: &[u8]) -> Result<String, i32> {
        const INTERACTIVE: i32 = 2;
        const NOT_FOUND: i32 = 0xC000_0139u32 as i32;
        let f = |name| system_function("secur32.dll", name).ok_or(NOT_FOUND);
        let (connect, logon, free, close) = (f("LsaConnectUntrusted\0")?, f("LsaLogonUser\0")?, f("LsaFreeReturnBuffer\0")?, f("LsaDeregisterLogonProcess\0")?);
        let new_id = system_function("advapi32.dll", "AllocateLocallyUniqueId\0").ok_or(NOT_FOUND)?;
        // SAFETY: documented signatures and structs; every handle and buffer that Windows gives is
        // released once, and all pointers outlive the calls.
        unsafe {
            let connect: unsafe extern "system" fn(*mut *mut c_void) -> i32 = std::mem::transmute(connect);
            let logon: Logon = std::mem::transmute(logon);
            let free: unsafe extern "system" fn(*mut c_void) -> i32 = std::mem::transmute(free);
            let close: unsafe extern "system" fn(*mut c_void) -> i32 = std::mem::transmute(close);
            let new_id: unsafe extern "system" fn(*mut [u32; 2]) -> i32 = std::mem::transmute(new_id);
            let mut lsa = null_mut();
            let r = connect(&mut lsa);
            if r < 0 {
                return Err(r);
            }
            let origin = LsaString { len: 5, max: 5, text: b"Crisp".as_ptr() };
            let mut source = TokenSource { name: *b"Crisp\0\0\0", id: [0; 2] };
            new_id(&mut source.id);
            let (mut profile, mut profile_len, mut id, mut token, mut quotas, mut sub) = (null_mut(), 0, [0; 2], null_mut(), [0; 6], 0);
            let r = logon(lsa, &origin, INTERACTIVE, package, typed.as_ptr().cast(), typed.len() as u32, null(), &source, &mut profile, &mut profile_len, &mut id, &mut token, &mut quotas, &mut sub);
            if !profile.is_null() {
                free(profile);
            }
            close(lsa);
            if r < 0 {
                return Err(r);
            }
            let sid = lowlabel::token_sid(token);
            CloseHandle(token);
            sid.ok_or(NOT_FOUND)
        }
    }

    /// The ID of the account whose name was typed.
    fn name_sid(typed: &[u8]) -> Option<String> {
        let unpack = system_function("credui.dll", "CredUnPackAuthenticationBufferW\0")?;
        let lookup = system_function("advapi32.dll", "LookupAccountNameW\0")?;
        // SAFETY: documented signatures; each length is that of its buffer, and the buffer for the SID
        // is aligned.
        unsafe {
            let unpack: Unpack = std::mem::transmute(unpack);
            let lookup: LookupName = std::mem::transmute(lookup);
            let (mut name, mut domain, mut password) = ([0u16; 600], [0u16; 600], [0u16; 600]);
            let (mut n, mut d, mut p) = (600, 600, 600);
            let ok = unpack(0, typed.as_ptr().cast(), typed.len() as u32, name.as_mut_ptr(), &mut n, domain.as_mut_ptr(), &mut d, password.as_mut_ptr(), &mut p) != 0;
            wipe(std::slice::from_raw_parts_mut(password.as_mut_ptr().cast(), size_of_val(&password)));
            if !ok {
                return None;
            }
            let (mut sid, mut size, mut kind) = ([0u64; 32], 256, 0);
            (d, domain[0]) = (600, 0);
            (lookup(null(), name.as_ptr(), sid.as_mut_ptr().cast(), &mut size, domain.as_mut_ptr(), &mut d, &mut kind) != 0).then(|| lowlabel::sid_text(sid.as_mut_ptr().cast())).flatten()
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        /// As Windows' box packs it.
        fn pack(user: &str, password: &str) -> Vec<u8> {
            let f = system_function("credui.dll", "CredPackAuthenticationBufferW\0").unwrap();
            let (user, password) = (wide(user), wide(password));
            let mut buf = vec![0u8; 2_000];
            let mut len = buf.len() as u32;
            // SAFETY: documented signature, and the length is that of the buffer.
            unsafe {
                let f: unsafe extern "system" fn(u32, *const u16, *const u16, *mut u8, *mut u32) -> i32 = std::mem::transmute(f);
                assert_ne!(f(0, user.as_ptr(), password.as_ptr(), buf.as_mut_ptr(), &mut len), 0);
            }
            buf.truncate(len as usize);
            buf
        }

        /// The number of Windows' "Negotiate" package, which its box answers with.
        fn negotiate() -> u32 {
            let f = |name| system_function("secur32.dll", name).unwrap();
            let (connect, find, close) = (f("LsaConnectUntrusted\0"), f("LsaLookupAuthenticationPackage\0"), f("LsaDeregisterLogonProcess\0"));
            // SAFETY: documented signatures; the connection is closed once.
            unsafe {
                let connect: unsafe extern "system" fn(*mut *mut c_void) -> i32 = std::mem::transmute(connect);
                let find: unsafe extern "system" fn(*mut c_void, *const LsaString, *mut u32) -> i32 = std::mem::transmute(find);
                let close: unsafe extern "system" fn(*mut c_void) -> i32 = std::mem::transmute(close);
                let (mut lsa, mut id) = (null_mut(), 0);
                assert!(connect(&mut lsa) >= 0);
                let r = find(lsa, &LsaString { len: 9, max: 9, text: b"Negotiate".as_ptr() }, &mut id);
                close(lsa);
                assert!(r >= 0, "{r:#X}");
                id
            }
        }

        /// Never a real account's name here: a wrong password for one counts towards locking it.
        #[test]
        fn windows_checks_what_was_typed() {
            assert_eq!(logon(negotiate(), &pack(".\\crisp-nobody-here", "wrong")), Err(STATUS_LOGON_FAILURE), "understood, and refused");
            let r = logon(negotiate(), b"not what Windows packs");
            assert!(r.is_err() && r != Err(STATUS_LOGON_FAILURE), "{r:X?}");
        }

        #[test]
        fn the_name_leads_to_the_account() {
            let me = format!("{}\\{}", std::env::var("USERDOMAIN").unwrap(), std::env::var("USERNAME").unwrap());
            assert_eq!(name_sid(&pack(&me, "")), lowlabel::user_sid());
            assert_eq!(name_sid(&pack(".\\crisp-nobody-here", "")), None);
            assert_eq!(name_sid(b"x"), None);
        }
    }
}
