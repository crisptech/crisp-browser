//! The names of the fields in which YouTube lists the ads of a video (`crisp-youtube.bin`, made by
//! scripts\youtube-fields.py).
//!
//! WebKit's network process gives these fields another name while YouTube's answer arrives, so the
//! player finds no ads and plays the video only. This module reads the file, hands the names to the
//! network process and tells the dashboard the date; the renaming itself is in WebKit patch 0062, which
//! does it on YouTube only. The file is renewed like the other lists, because YouTube may change the names.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

pub const FILE: &str = "crisp-youtube.bin";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fields {
    /// When the file was made (seconds since 1970).
    pub made: u64,
    pub names: Vec<String>,
}

/// The fields in a file, or None if it is not a complete one: `CRISPYTB`, 1 and the number of names (4 bytes
/// each), the date (8 bytes), then the names, one per line. WebKit takes only such names as well.
pub fn read(path: &Path) -> Option<Fields> {
    let data = std::fs::read(path).ok().filter(|d| d.len() > 24 && d.len() <= 4096)?;
    let u32_at = |i: usize| u32::from_le_bytes([data[i], data[i + 1], data[i + 2], data[i + 3]]);
    if &data[..8] != b"CRISPYTB" || u32_at(8) != 1 {
        return None;
    }
    let names: Vec<String> = std::str::from_utf8(&data[24..]).ok()?.strip_suffix('\n')?.split('\n').map(str::to_string).collect();
    let good = |n: &String| (4..=40).contains(&n.len()) && n.bytes().all(|b| b.is_ascii_alphabetic());
    (names.len() == u32_at(12) as usize && names.len() <= 32 && names.iter().all(good))
        .then(|| Fields { made: u64::from(u32_at(16)) | u64::from(u32_at(20)) << 32, names })
}

static ACTIVE: OnceLock<Option<u64>> = OnceLock::new();

/// Picks the file for this run (`chosen`, or the one next to crisp.exe) and names the fields to the processes
/// WebKit starts, unless ad blocking is off. Called once, before WebKit is loaded.
pub fn use_list(chosen: Option<PathBuf>, block: bool) -> Result<(), String> {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn SetEnvironmentVariableW(name: *const u16, value: *const u16) -> i32;
    }
    let fields = match chosen {
        Some(p) => Some(read(&p).ok_or_else(|| format!("{} is not a list of YouTube's ad fields this Crisp can read.", p.display()))?),
        // As with the other lists, a damaged file of our own does not keep the browser from starting.
        None => std::env::current_exe().ok().and_then(|e| read(&e.parent()?.join(FILE))),
    };
    let _ = ACTIVE.set(fields.as_ref().map(|f| f.made));
    let value = fields.filter(|_| block).map(|f| crate::win32::wide(f.names.join(",")));
    // SAFETY: NUL-terminated strings; a null value removes the variable, so one set outside Crisp is never used.
    unsafe { SetEnvironmentVariableW(crate::win32::wide("CRISP_AD_FIELDS").as_ptr(), value.as_ref().map_or(std::ptr::null(), |v| v.as_ptr())) };
    Ok(())
}

/// When the file this browser uses was made.
pub fn made() -> Option<u64> {
    ACTIVE.get().copied().flatten()
}

/// A valid file, for the tests.
#[cfg(test)]
pub fn test_list(made: u64, names: &[&str]) -> Vec<u8> {
    let mut out = b"CRISPYTB".to_vec();
    out.extend(1u32.to_le_bytes());
    out.extend((names.len() as u32).to_le_bytes());
    out.extend(made.to_le_bytes());
    names.iter().for_each(|n| out.extend(format!("{n}\n").bytes()));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fields_are_read_and_damaged_files_are_refused() {
        let d = std::env::temp_dir().join(format!("crisp-youtube-test-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let p = d.join(FILE);
        let ask = |data: &[u8]| {
            std::fs::write(&p, data).unwrap();
            read(&p)
        };
        let good = test_list(1_798_000_000, &["adSlots", "playerAds"]);
        assert_eq!(ask(&good), Some(Fields { made: 1_798_000_000, names: vec!["adSlots".into(), "playerAds".into()] }));
        assert_eq!(ask(&good[..good.len() - 1]), None, "cut short");
        assert_eq!(ask(&good[..good.len() - 10]), None, "a name is missing");
        assert_eq!(ask(&[good.clone(), b"more\n".to_vec()].concat()), None, "something added");
        let mut other = good;
        other[8] = 2;
        assert_eq!(ask(&other), None, "a later format");
        for bad in ["ads", "ad slots", "ad\",\"x", "ad,slots", "adSlöts", &"a".repeat(41)] {
            assert_eq!(ask(&test_list(1, &["adSlots", bad])), None, "{bad}");
        }
        assert_eq!(ask(&test_list(1, &["adSlots"; 33])), None, "too many");
        assert_eq!(ask(&test_list(1, &[])), None, "no names");
        assert_eq!(read(&d.join("missing")), None);
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn the_file_that_ships_is_good() {
        let p = Path::new(env!("CARGO_MANIFEST_DIR")).join(r"..\..\data").join(FILE);
        let f = read(&p).expect("data\\crisp-youtube.bin: run scripts\\youtube-fields.py");
        assert!(["adPlacements", "adSlots", "playerAds"].iter().all(|n| f.names.iter().any(|m| m == n)));
    }
}
