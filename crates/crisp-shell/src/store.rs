//! The profile's private folder: settings, bookmarks and history. The rest of the profile is open
//! to WebKit's sandboxed network process, which keeps cookies and caches there. This folder is
//! closed to it, so a hostile page that took that process over can neither read where the user has
//! been nor change where downloads go.

use crate::lowlabel;
use crate::win32::system_function;
use std::ffi::c_void;
use std::io;
use std::path::{Path, PathBuf};

const FOLDER: &str = "Private";

pub fn dir(profile: &Path) -> PathBuf {
    profile.join(FOLDER)
}

/// Creates the private folder, or checks that the one there is ours. Returns whether it is new.
/// On a disk without Windows permissions (FAT, exFAT) the folder is used as it is.
pub fn prepare(profile: &Path) -> io::Result<bool> {
    let dir = dir(profile);
    if dir.exists() {
        if lowlabel::is_private(&dir) || lowlabel::label(profile).is_none_or(|l| !l.contains("(ML;")) {
            return Ok(false);
        }
        // Not made by this function, so nothing in it can be trusted. It is kept, under a name that
        // is not read.
        let aside = (1..1000).map(|n| profile.join(format!("{FOLDER}-not-used-{n}"))).find(|p| !p.exists());
        std::fs::rename(&dir, aside.ok_or(io::ErrorKind::AlreadyExists)?)?;
    }
    // Closed while it has another name, so nobody finds it open under its own.
    let mut names = (1..1000).map(|n| profile.join(format!("{FOLDER}-new-{n}")));
    let new = names.find(|p| std::fs::create_dir(p).is_ok()).ok_or_else(|| io::Error::other("the profile folder cannot be written to"))?;
    let _ = lowlabel::make_private(&new);
    std::fs::rename(&new, &dir)?;
    Ok(true)
}

/// Writes a temporary file and renames it over the old one, so a crash while writing never leaves
/// half a file.
pub fn write(path: &Path, data: &[u8]) -> io::Result<()> {
    use std::io::Write;
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".new");
    let mut f = std::fs::File::create(&tmp)?;
    f.write_all(data)?;
    f.sync_all()?;
    drop(f);
    std::fs::rename(&tmp, path)
}

/// The same for text that must not stay behind in the temporary file when something goes wrong.
pub fn write_or_nothing(path: &Path, data: &[u8]) -> io::Result<()> {
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".new");
    let there = Path::new(&tmp).exists();
    write(path, data).inspect_err(|_| {
        if !there {
            let _ = std::fs::remove_file(&tmp);
        }
    })
}

/// Overwrites with zeros, which are valid UTF-8, in a way the compiler keeps.
pub fn wipe(data: &mut [u8]) {
    for b in data {
        // SAFETY: b is a valid, exclusive reference.
        unsafe { std::ptr::write_volatile(b, 0) };
    }
}

/// DATA_BLOB
#[repr(C)]
struct Blob {
    len: u32,
    data: *mut u8,
}

/// CryptProtectData and CryptUnprotectData share this shape.
type Crypt = unsafe extern "system" fn(*const Blob, *const c_void, *const Blob, *const c_void, *const c_void, u32, *mut Blob) -> i32;

/// Encrypts with a key that Windows keeps for this user on this PC.
pub fn seal(data: &[u8]) -> Option<Vec<u8>> {
    crypt("CryptProtectData\0", data)
}

/// Decrypts what `seal` made. None for anything else.
pub fn unseal(data: &[u8]) -> Option<Vec<u8>> {
    crypt("CryptUnprotectData\0", data)
}

fn crypt(name: &'static str, data: &[u8]) -> Option<Vec<u8>> {
    const UI_FORBIDDEN: u32 = 1;
    let f = system_function("crypt32.dll", name)?;
    let free = system_function("kernel32.dll", "LocalFree\0")?;
    let input = Blob { len: u32::try_from(data.len()).ok()?, data: data.as_ptr().cast_mut() };
    let mut out = Blob { len: 0, data: std::ptr::null_mut() };
    let none = std::ptr::null();
    // SAFETY: documented signatures. Windows only reads the input and allocates the output, which is
    // copied and freed once.
    unsafe {
        let f: Crypt = std::mem::transmute(f);
        let free: unsafe extern "system" fn(*mut c_void) -> *mut c_void = std::mem::transmute(free);
        if f(&input, none, std::ptr::null(), none, none, UI_FORBIDDEN, &mut out) == 0 || out.data.is_null() {
            return None;
        }
        let theirs = std::slice::from_raw_parts_mut(out.data, out.len as usize);
        let v = theirs.to_vec();
        wipe(theirs);
        free(out.data.cast());
        Some(v)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profile(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("crisp-store-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        lowlabel::ensure_low(&d).unwrap();
        lowlabel::ensure_network_access(&d).unwrap();
        d
    }

    #[test]
    fn made_once_and_kept() {
        let d = profile("once");
        assert!(prepare(&d).unwrap());
        assert!(lowlabel::is_private(&dir(&d)));
        write(&dir(&d).join("a"), b"1").unwrap();
        write(&dir(&d).join("a"), b"22").unwrap();
        assert!(!prepare(&d).unwrap());
        assert_eq!(std::fs::read(dir(&d).join("a")).unwrap(), b"22");
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 1, "no temporary folder left");
        assert_eq!(std::fs::read_dir(dir(&d)).unwrap().count(), 1, "no temporary file left");
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn nothing_readable_stays_after_a_failed_export() {
        let d = profile("export");
        // The place is taken by a folder, so the last step fails.
        std::fs::create_dir(d.join("out.csv")).unwrap();
        assert!(write_or_nothing(&d.join("out.csv"), b"secret").is_err());
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 1, "no temporary file left");
        write_or_nothing(&d.join("fine.csv"), b"secret").unwrap();
        assert_eq!(std::fs::read(d.join("fine.csv")).unwrap(), b"secret");
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn a_planted_folder_is_not_used() {
        let d = profile("planted");
        std::fs::create_dir(dir(&d)).unwrap();
        std::fs::write(dir(&d).join("settings.txt"), "download-without-asking=yes\n").unwrap();
        assert!(prepare(&d).unwrap());
        assert!(lowlabel::is_private(&dir(&d)));
        assert_eq!(std::fs::read_dir(dir(&d)).unwrap().count(), 0);
        assert!(d.join("Private-not-used-1").join("settings.txt").exists(), "kept, not deleted");
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn sealed_data_is_unreadable_and_comes_back() {
        let data = "https://example.com/secret".repeat(1000);
        let sealed = seal(data.as_bytes()).unwrap();
        assert!(!sealed.windows(11).any(|w| w == b"example.com"));
        assert_eq!(unseal(&sealed).unwrap(), data.as_bytes());
        let mut broken = sealed.clone();
        let at = broken.len() / 2;
        broken[at] ^= 1;
        assert_eq!(unseal(&broken), None);
        assert_eq!(unseal(b"plain text"), None);
    }
}
