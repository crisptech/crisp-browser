//! The list of revoked certificates (`crisp-revoked.bin`, made by scripts\revoked-list.py).
//!
//! WebKit's network process looks every site's certificate up in it, on this PC, so nobody is told
//! which sites are visited. This module finds the file, hands its path to the network process and
//! reads its date for the dashboard; the lookup itself is in WebKit patch 0027.

use std::fs;
use std::io::Read;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

pub const FILE: &str = "crisp-revoked.bin";
/// After this many days the status bar suggests checking for updates (worked out locally).
pub const REMIND_AFTER_DAYS: u64 = 30;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Info {
    /// When the certificate companies' lists were fetched (seconds since 1970).
    pub made: u64,
    pub count: u64,
}

/// Reads the date and size from the file's header, or None if it is not a complete list.
pub fn info(path: &Path) -> Option<Info> {
    let mut f = fs::File::open(path).ok()?;
    let mut head = [0u8; 48];
    f.read_exact(&mut head).ok()?;
    let u32_at = |i: usize| u32::from_le_bytes([head[i], head[i + 1], head[i + 2], head[i + 3]]);
    let u64_at = |i: usize| u64::from(u32_at(i)) | u64::from(u32_at(i + 4)) << 32;
    let buckets = u32_at(36);
    if &head[..8] != b"CRISPREV" || u32_at(8) != 1 || buckets > 16 {
        return None;
    }
    let size = 48 + 4 * ((1u64 << buckets) + 1) + 8 * u64::from(u32_at(32)) + u64::from(u32_at(44));
    (f.metadata().ok()?.len() == size).then(|| Info { made: u64_at(16), count: u64_at(24) })
}

static ACTIVE: OnceLock<Option<Info>> = OnceLock::new();

/// Picks the list for this run (`chosen`, or the one next to crisp.exe) and names it to the
/// processes WebKit starts. Called once, before WebKit is loaded.
pub fn use_list(chosen: Option<PathBuf>) -> Result<(), String> {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn SetEnvironmentVariableW(name: *const u16, value: *const u16) -> i32;
    }
    let path = match chosen {
        Some(p) if info(&p).is_none() => return Err(format!("{} is not a list of revoked certificates this Crisp can read.", p.display())),
        Some(p) => Some(std::path::absolute(&p).map_err(|e| format!("{}: {e}", p.display()))?),
        // A damaged file of our own must not keep the browser from starting; the dashboard says
        // that there is no list, and "Check for updates" fetches a new one.
        None => std::env::current_exe().ok().and_then(|e| Some(e.parent()?.join(FILE))).filter(|p| info(p).is_some()),
    };
    let found = path.as_deref().and_then(info);
    let name: Vec<u16> = "CRISP_REVOKED_LIST\0".encode_utf16().collect();
    let value: Option<Vec<u16>> = path.map(|p| p.as_os_str().encode_wide().chain(std::iter::once(0)).collect());
    // SAFETY: NUL-terminated strings; a null value removes the variable, so one set outside
    // Crisp is never used.
    unsafe { SetEnvironmentVariableW(name.as_ptr(), value.as_ref().map_or(std::ptr::null(), |v| v.as_ptr())) };
    let _ = ACTIVE.set(found);
    Ok(())
}

/// The list the running browser checks against.
pub fn active() -> Option<Info> {
    ACTIVE.get().copied().flatten()
}

/// The status bar's reminder when the list is old (None while it is new, or without one).
pub fn age_note(made: Option<u64>, now: u64) -> Option<String> {
    let days = crate::update::age_days(made?, now);
    (days >= REMIND_AFTER_DAYS).then(|| format!("The list of revoked certificates is {days} days old: check for updates in the Privacy window"))
}

/// The header and an empty body of a valid list, for the tests.
#[cfg(test)]
pub fn empty_list(made: u64, count: u64) -> Vec<u8> {
    let mut out = b"CRISPREV".to_vec();
    out.extend(1u32.to_le_bytes());
    out.extend(47u32.to_le_bytes());
    out.extend(made.to_le_bytes());
    out.extend(count.to_le_bytes());
    for v in [0u32, 0, 1, 0, 0, 0] {
        out.extend(v.to_le_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn header_is_read_and_damaged_files_are_refused() {
        let d = std::env::temp_dir().join(format!("crisp-revoked-test-{}", std::process::id()));
        fs::create_dir_all(&d).unwrap();
        let p = d.join(FILE);
        let good = empty_list(1_797_732_993, 5_000_000_000);
        fs::write(&p, &good).unwrap();
        assert_eq!(info(&p), Some(Info { made: 1_797_732_993, count: 5_000_000_000 }));
        fs::write(&p, &good[..good.len() - 1]).unwrap();
        assert_eq!(info(&p), None, "cut short");
        let mut longer = good.clone();
        longer.push(0);
        fs::write(&p, &longer).unwrap();
        assert_eq!(info(&p), None, "something added");
        let mut other = good;
        other[8] = 2;
        fs::write(&p, &other).unwrap();
        assert_eq!(info(&p), None, "a later format");
        assert_eq!(info(&d.join("missing")), None);
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn old_list_reminder() {
        let day = 86_400;
        assert_eq!(age_note(Some(1_000 * day), 1_029 * day), None);
        assert!(age_note(Some(1_000 * day), 1_030 * day).unwrap().starts_with("The list of revoked certificates is 30 days old"));
        assert_eq!(age_note(None, 1_030 * day), None);
    }
}
