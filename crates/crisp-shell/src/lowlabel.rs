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
/// Read, write, run and delete, also in subfolders; not change permissions or take ownership.
const MODIFY: u32 = 0x0013_01ff;
const GRANT_ACCESS: i32 = 1;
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
    fn GetSecurityDescriptorSacl(sd: *mut c_void, present: *mut i32, sacl: *mut *mut c_void, defaulted: *mut i32) -> i32;
    fn GetNamedSecurityInfoW(name: *const u16, kind: u32, info: u32, owner: *mut c_void, group: *mut c_void, dacl: *mut c_void, sacl: *mut c_void, sd: *mut *mut c_void) -> u32;
    fn SetNamedSecurityInfoW(name: *const u16, kind: u32, info: u32, owner: *mut c_void, group: *mut c_void, dacl: *mut c_void, sacl: *mut c_void) -> u32;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn LocalFree(mem: *mut c_void) -> *mut c_void;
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
    if sddl(dir, DACL_SECURITY_INFORMATION).is_some_and(|d| d.contains(NETWORK_SID)) {
        return Ok(false);
    }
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
                permissions: MODIFY,
                mode: GRANT_ACCESS,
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
    fn missing_folder_is_an_error() {
        let d = std::env::temp_dir().join(format!("crisp-lowlabel-missing-{}", std::process::id()));
        assert_eq!(label(&d), None);
        assert!(ensure_low(&d).is_err());
        assert!(ensure_network_access(&d).is_err());
    }
}
