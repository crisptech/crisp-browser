//! Opens the profile folder to WebKit's network process, which keeps the cookie database, cache and
//! site storage in it. That process runs at Low integrity with a restricted token: Windows lets it
//! write only to files and folders labelled Low, and open only what its own ID (or every account
//! on the PC) may open. Both the label and the access entry are inherited by everything created in
//! the folder, and set on what is already there when they are first applied.

use crate::win32::wide;
use core::ffi::c_void;
use std::path::Path;

const SE_FILE_OBJECT: u32 = 1;
const DACL_SECURITY_INFORMATION: u32 = 0x4;
const LABEL_SECURITY_INFORMATION: u32 = 0x10;
const SDDL_REVISION_1: u32 = 1;
/// Low mandatory label, inherited by files and folders, no write up.
const LOW_LABEL: &str = "S:(ML;OICI;NW;;;LW)";

/// The network process's own ID, also in networkProcessToken (WebKit's ProcessLauncherWin.cpp).
const NETWORK_SID: &str = "S-1-5-21-1129466195-1885696101-1953719668-1";
/// Read, write, run and delete, also in subfolders; not change permissions or take ownership. The
/// right to delete whatever a folder holds (0x40) is left out: what is created here can be deleted
/// through its own inherited entry, and the private folder (store.rs) must not be.
const MODIFY: u32 = 0x0013_01bf;
const SET_ACCESS: i32 = 2;
const SUB_CONTAINERS_AND_OBJECTS_INHERIT: u32 = 3;
const TRUSTEE_IS_SID: i32 = 0;

#[repr(C)]
struct Trustee {
    multiple: *mut c_void,
    operation: i32,
    form: i32,
    kind: i32,
    name: *mut c_void,
}

/// EXPLICIT_ACCESS_W
#[repr(C)]
struct ExplicitAccess {
    permissions: u32,
    mode: i32,
    inheritance: u32,
    trustee: Trustee,
}

#[link(name = "advapi32")]
unsafe extern "system" {
    fn ConvertStringSidToSidW(s: *const u16, sid: *mut *mut c_void) -> i32;
    fn SetEntriesInAclW(count: u32, entries: *const ExplicitAccess, old: *mut c_void, new: *mut *mut c_void) -> u32;
    fn ConvertStringSecurityDescriptorToSecurityDescriptorW(s: *const u16, revision: u32, sd: *mut *mut c_void, size: *mut u32) -> i32;
    fn ConvertSecurityDescriptorToStringSecurityDescriptorW(sd: *mut c_void, revision: u32, info: u32, s: *mut *mut u16, len: *mut u32) -> i32;
    fn GetSecurityDescriptorDacl(sd: *mut c_void, present: *mut i32, dacl: *mut *mut c_void, defaulted: *mut i32) -> i32;
    fn OpenProcessToken(process: *mut c_void, access: u32, token: *mut *mut c_void) -> i32;
    fn GetTokenInformation(token: *mut c_void, class: i32, info: *mut c_void, len: u32, needed: *mut u32) -> i32;
    fn ConvertSidToStringSidW(sid: *mut c_void, s: *mut *mut u16) -> i32;
    fn GetSecurityDescriptorSacl(sd: *mut c_void, present: *mut i32, sacl: *mut *mut c_void, defaulted: *mut i32) -> i32;
    fn GetNamedSecurityInfoW(name: *const u16, kind: u32, info: u32, owner: *mut c_void, group: *mut c_void, dacl: *mut c_void, sacl: *mut c_void, sd: *mut *mut c_void) -> u32;
    fn SetNamedSecurityInfoW(name: *const u16, kind: u32, info: u32, owner: *mut c_void, group: *mut c_void, dacl: *mut c_void, sacl: *mut c_void) -> u32;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn LocalFree(mem: *mut c_void) -> *mut c_void;
    fn GetCurrentProcess() -> *mut c_void;
    fn CloseHandle(h: *mut c_void) -> i32;
}

fn last_error() -> u32 {
    std::io::Error::last_os_error().raw_os_error().unwrap_or(0) as u32
}

/// The folder's label in SDDL form (for example "S:(ML;OICI;NW;;;LW)"), or None if it cannot be read.
pub fn label(dir: &Path) -> Option<String> {
    sddl(dir, LABEL_SECURITY_INFORMATION)
}

fn sddl(dir: &Path, info: u32) -> Option<String> {
    let name = wide(dir.as_os_str());
    let n = core::ptr::null_mut();
    // SAFETY: valid null-terminated path and out-pointers; both buffers are freed with LocalFree.
    unsafe {
        let mut sd = n;
        if GetNamedSecurityInfoW(name.as_ptr(), SE_FILE_OBJECT, info, n, n, n, n, &mut sd) != 0 {
            return None;
        }
        let mut s: *mut u16 = core::ptr::null_mut();
        let mut len = 0u32;
        let ok = ConvertSecurityDescriptorToStringSecurityDescriptorW(sd, SDDL_REVISION_1, info, &mut s, &mut len) != 0;
        LocalFree(sd);
        if !ok {
            return None;
        }
        let text = String::from_utf16_lossy(core::slice::from_raw_parts(s, (0..).take_while(|&i| *s.add(i) != 0).count()));
        LocalFree(s as *mut c_void);
        Some(text)
    }
}

/// Labels `dir` Low (inherited) unless it already is. Returns whether it changed anything, or
/// the Windows error code.
pub fn ensure_low(dir: &Path) -> Result<bool, u32> {
    if label(dir).is_some_and(|l| l.contains("(ML;OICI;NW;;;LW)")) {
        return Ok(false);
    }
    let sddl = wide(LOW_LABEL);
    let name = wide(dir.as_os_str());
    let n = core::ptr::null_mut();
    // SAFETY: valid null-terminated strings and out-pointers; the SACL points into `sd`, which
    // lives until LocalFree after the call that uses it.
    unsafe {
        let mut sd = n;
        if ConvertStringSecurityDescriptorToSecurityDescriptorW(sddl.as_ptr(), SDDL_REVISION_1, &mut sd, core::ptr::null_mut()) == 0 {
            return Err(last_error());
        }
        let (mut present, mut defaulted, mut sacl) = (0, 0, n);
        let result = if GetSecurityDescriptorSacl(sd, &mut present, &mut sacl, &mut defaulted) == 0 || present == 0 {
            Err(last_error())
        } else {
            match SetNamedSecurityInfoW(name.as_ptr(), SE_FILE_OBJECT, LABEL_SECURITY_INFORMATION, n, n, n, sacl) {
                0 => Ok(true),
                e => Err(e),
            }
        };
        LocalFree(sd);
        result
    }
}

/// Lets the network process's ID use `dir` and everything in it, unless it already may. Returns
/// whether it changed anything, or the Windows error code.
pub fn ensure_network_access(dir: &Path) -> Result<bool, u32> {
    // A profile from before 0.17.0 has an entry with more rights, which is replaced.
    if sddl(dir, DACL_SECURITY_INFORMATION).is_some_and(|d| d.contains(&format!("{MODIFY:#x};;;{NETWORK_SID}"))) {
        return Ok(false);
    }
    grant_network(dir, MODIFY)
}

fn grant_network(dir: &Path, permissions: u32) -> Result<bool, u32> {
    let name = wide(dir.as_os_str());
    let sid_text = wide(NETWORK_SID);
    let n = core::ptr::null_mut();
    // SAFETY: valid null-terminated strings and out-pointers; `old` points into `sd`, which like
    // the SID and the new list is freed with LocalFree after its last use.
    unsafe {
        let (mut sd, mut old, mut new, mut sid) = (n, n, n, n);
        if ConvertStringSidToSidW(sid_text.as_ptr(), &mut sid) == 0 {
            return Err(last_error());
        }
        let mut e = GetNamedSecurityInfoW(name.as_ptr(), SE_FILE_OBJECT, DACL_SECURITY_INFORMATION, n, n, (&raw mut old).cast(), n, &mut sd);
        // No list at all (for example on FAT32) means everyone may already do everything.
        let changed = e == 0 && !old.is_null();
        if changed {
            let entry = ExplicitAccess {
                permissions,
                mode: SET_ACCESS,
                inheritance: SUB_CONTAINERS_AND_OBJECTS_INHERIT,
                trustee: Trustee { multiple: n, operation: 0, form: TRUSTEE_IS_SID, kind: 0, name: sid },
            };
            e = SetEntriesInAclW(1, &entry, old, &mut new);
            if e == 0 {
                e = SetNamedSecurityInfoW(name.as_ptr(), SE_FILE_OBJECT, DACL_SECURITY_INFORMATION, n, n, new, n);
            }
        }
        for p in [sd, new, sid] {
            if !p.is_null() {
                LocalFree(p);
            }
        }
        if e == 0 { Ok(changed) } else { Err(e) }
    }
}

/// The private folder's label: programs below Medium integrity can neither write nor read.
const PRIVATE_LABEL: &str = "(ML;OICI;NWNR;;;ME)";

/// Closes `dir` to everyone but the user and Windows itself, whatever the folder around it allows:
/// nothing is inherited from there. What is created in it later is closed the same way.
pub fn make_private(dir: &Path) -> Result<(), u32> {
    const PROTECTED_DACL_SECURITY_INFORMATION: u32 = 0x8000_0000;
    let user = user_sid().ok_or_else(last_error)?;
    let sddl = wide(format!("D:P(A;OICI;FA;;;{user})(A;OICI;FA;;;SY)S:{PRIVATE_LABEL}"));
    let name = wide(dir.as_os_str());
    let n = core::ptr::null_mut();
    // SAFETY: valid null-terminated strings and out-pointers; both lists point into `sd`, which
    // lives until LocalFree after the call that uses them.
    unsafe {
        let mut sd = n;
        if ConvertStringSecurityDescriptorToSecurityDescriptorW(sddl.as_ptr(), SDDL_REVISION_1, &mut sd, core::ptr::null_mut()) == 0 {
            return Err(last_error());
        }
        let (mut present, mut defaulted, mut dacl, mut sacl) = (0, 0, n, n);
        let read = GetSecurityDescriptorDacl(sd, &mut present, &mut dacl, &mut defaulted) != 0 && GetSecurityDescriptorSacl(sd, &mut present, &mut sacl, &mut defaulted) != 0;
        let e = if read && !dacl.is_null() && !sacl.is_null() {
            SetNamedSecurityInfoW(name.as_ptr(), SE_FILE_OBJECT, DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION | LABEL_SECURITY_INFORMATION, n, n, dacl, sacl)
        } else {
            last_error()
        };
        LocalFree(sd);
        if e == 0 { Ok(()) } else { Err(e) }
    }
}

/// Whether `dir` carries the private folder's own label, which a sandboxed process cannot give.
pub fn is_private(dir: &Path) -> bool {
    label(dir).is_some_and(|l| l.contains(PRIVATE_LABEL))
}

/// The user's ID as text ("S-1-5-21-...").
pub fn user_sid() -> Option<String> {
    const TOKEN_QUERY: u32 = 8;
    let mut token = core::ptr::null_mut();
    // SAFETY: the token is closed once, after its last use.
    unsafe {
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return None;
        }
        let sid = token_sid(token);
        CloseHandle(token);
        sid
    }
}

/// The ID of the user a token belongs to.
///
/// # Safety
/// `token` must be an open token handle with the right to query it.
pub unsafe fn token_sid(token: *mut c_void) -> Option<String> {
    const TOKEN_USER: i32 = 1;
    // SAFETY: the buffer is aligned for TOKEN_USER, whose first field points at the SID inside it.
    unsafe {
        let mut buf = [0u64; 32];
        let mut len = 0;
        let ok = GetTokenInformation(token, TOKEN_USER, buf.as_mut_ptr().cast(), size_of_val(&buf) as u32, &mut len) != 0;
        if ok { sid_text(buf[0] as usize as *mut c_void) } else { None }
    }
}

/// An ID as text.
///
/// # Safety
/// `sid` must point at a valid SID.
pub unsafe fn sid_text(sid: *mut c_void) -> Option<String> {
    // SAFETY: the text is NUL-terminated and freed once.
    unsafe {
        let mut s: *mut u16 = core::ptr::null_mut();
        if ConvertSidToStringSidW(sid, &mut s) == 0 {
            return None;
        }
        let text = String::from_utf16_lossy(core::slice::from_raw_parts(s, (0..).take_while(|&i| *s.add(i) != 0).count()));
        LocalFree(s as *mut c_void);
        Some(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("crisp-lowlabel-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("existing")).unwrap();
        std::fs::write(d.join("existing").join("old.txt"), b"x").unwrap();
        d
    }

    #[test]
    fn labels_once_and_children_inherit() {
        let d = temp_dir("once");
        assert!(!label(&d).unwrap_or_default().contains(";LW)"), "a new folder starts unlabelled");
        assert_eq!(ensure_low(&d), Ok(true));
        assert!(label(&d).unwrap().contains("(ML;OICI;NW;;;LW)"));
        // Already there: nothing to do the second time.
        assert_eq!(ensure_low(&d), Ok(false));
        // What was already in the folder and what is created afterwards both carry it.
        assert!(label(&d.join("existing").join("old.txt")).unwrap().contains(";LW)"));
        std::fs::write(d.join("new.txt"), b"y").unwrap();
        assert!(label(&d.join("new.txt")).unwrap().contains(";LW)"));
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn opens_to_the_network_process_once_and_children_inherit() {
        let d = temp_dir("access");
        let may = |p: &Path| sddl(p, DACL_SECURITY_INFORMATION).unwrap().contains(NETWORK_SID);
        let before = sddl(&d, DACL_SECURITY_INFORMATION).unwrap();
        assert!(!may(&d));
        assert_eq!(ensure_network_access(&d), Ok(true));
        assert_eq!(ensure_network_access(&d), Ok(false));
        assert!(may(&d) && may(&d.join("existing").join("old.txt")));
        std::fs::write(d.join("new.txt"), b"y").unwrap();
        assert!(may(&d.join("new.txt")));
        // Everyone who had access keeps it: only one entry was added.
        let after = sddl(&d, DACL_SECURITY_INFORMATION).unwrap();
        assert_eq!(after.matches("(A;").count(), before.matches("(A;").count() + 1, "{before} -> {after}");
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn an_older_entry_is_replaced() {
        let d = temp_dir("replace");
        assert_eq!(grant_network(&d, 0x0013_01ff), Ok(true));
        let list = |p: &Path| sddl(p, DACL_SECURITY_INFORMATION).unwrap();
        assert!(list(&d).contains(&format!("0x1301ff;;;{NETWORK_SID}")), "{}", list(&d));
        assert_eq!(ensure_network_access(&d), Ok(true));
        assert_eq!(ensure_network_access(&d), Ok(false));
        for p in [d.clone(), d.join("existing").join("old.txt")] {
            assert_eq!(list(&p).matches(NETWORK_SID).count(), 1, "{}", list(&p));
            assert!(list(&p).contains(&format!("0x1301bf;;;{NETWORK_SID}")));
        }
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn a_private_folder_inherits_nothing() {
        let d = temp_dir("private");
        ensure_low(&d).unwrap();
        ensure_network_access(&d).unwrap();
        let p = d.join("Private");
        std::fs::create_dir(&p).unwrap();
        assert!(!is_private(&p), "a folder made by a sandboxed process looks like this");
        assert_eq!(make_private(&p), Ok(()));
        std::fs::write(p.join("a.txt"), b"x").unwrap();
        for f in [p.clone(), p.join("a.txt")] {
            let acl = sddl(&f, DACL_SECURITY_INFORMATION).unwrap();
            assert!(!acl.contains(NETWORK_SID) && !acl.contains(";;;WD)") && !acl.contains(";;;BU)"), "{acl}");
            assert_eq!(acl.matches("(A;").count(), 2, "{acl}");
            let l = label(&f).unwrap();
            assert!(l.contains("NWNR;;;ME)") && !l.contains(";LW)"), "{l}");
        }
        assert!(is_private(&p));
        // Applying the profile's own access again changes nothing inside.
        ensure_network_access(&d).unwrap();
        assert!(!sddl(&p.join("a.txt"), DACL_SECURITY_INFORMATION).unwrap().contains(NETWORK_SID));
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn missing_folder_is_an_error() {
        let d = std::env::temp_dir().join(format!("crisp-lowlabel-missing-{}", std::process::id()));
        assert_eq!(label(&d), None);
        assert!(ensure_low(&d).is_err());
        assert!(ensure_network_access(&d).is_err());
    }
}
