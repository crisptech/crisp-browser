//! Low integrity label on the profile folder. WebKit's network process runs at Low integrity and
//! keeps the cookie database, cache and site storage in the profile, but Windows lets a Low
//! process write only to files and folders labelled Low. The label is inherited by everything
//! created in the folder, and set on what is already there when it is first applied.

use crate::win32::wide;
use core::ffi::c_void;
use std::path::Path;

const SE_FILE_OBJECT: u32 = 1;
const LABEL_SECURITY_INFORMATION: u32 = 0x10;
const SDDL_REVISION_1: u32 = 1;
/// Low mandatory label, inherited by files and folders, no write up.
const LOW_LABEL: &str = "S:(ML;OICI;NW;;;LW)";

#[link(name = "advapi32")]
unsafe extern "system" {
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
    let name = wide(dir.as_os_str());
    let n = core::ptr::null_mut();
    // SAFETY: valid null-terminated path and out-pointers; both buffers are freed with LocalFree.
    unsafe {
        let mut sd = n;
        if GetNamedSecurityInfoW(name.as_ptr(), SE_FILE_OBJECT, LABEL_SECURITY_INFORMATION, n, n, n, n, &mut sd) != 0 {
            return None;
        }
        let mut s: *mut u16 = core::ptr::null_mut();
        let mut len = 0u32;
        let ok = ConvertSecurityDescriptorToStringSecurityDescriptorW(sd, SDDL_REVISION_1, LABEL_SECURITY_INFORMATION, &mut s, &mut len) != 0;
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
    fn missing_folder_is_an_error() {
        let d = std::env::temp_dir().join(format!("crisp-lowlabel-missing-{}", std::process::id()));
        assert_eq!(label(&d), None);
        assert!(ensure_low(&d).is_err());
    }
}
