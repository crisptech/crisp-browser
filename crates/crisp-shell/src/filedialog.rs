//! Windows' own Open and Save As windows.

use crate::win32::*;
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::ptr::null_mut;

const OVERWRITEPROMPT: u32 = 0x2;
const HIDEREADONLY: u32 = 0x4;
const NOCHANGEDIR: u32 = 0x8;
const ALLOWMULTISELECT: u32 = 0x200;
const PATHMUSTEXIST: u32 = 0x800;
const FILEMUSTEXIST: u32 = 0x1000;
const EXPLORER: u32 = 0x8_0000;
const DONTADDTORECENT: u32 = 0x200_0000;

/// A line in the list of kinds: what it says and its patterns, such as "*.txt;*.md".
pub type Kind<'a> = (&'a str, &'a str);
pub const ALL_FILES: Kind<'static> = ("All files", "*.*");

/// Starts COM on this thread once; the dialogs and Explorer need it.
pub fn com_ready() {
    const COINIT_APARTMENTTHREADED: u32 = 2;
    thread_local!(static DONE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) });
    if !DONE.replace(true)
        && let Some(f) = system_function("ole32.dll", "CoInitializeEx\0")
    {
        // SAFETY: documented signature. Already initialized on this thread is fine too.
        unsafe { std::mem::transmute::<*const c_void, unsafe extern "system" fn(*mut c_void, u32) -> i32>(f)(null_mut(), COINIT_APARTMENTTHREADED) };
    }
}

/// Asks where to save. Windows asks before an existing file is replaced.
pub fn save(owner: HWND, title: &str, kinds: &[Kind], folder: Option<&Path>, name: &str) -> Option<PathBuf> {
    let flags = OVERWRITEPROMPT | HIDEREADONLY | NOCHANGEDIR | PATHMUSTEXIST | EXPLORER | DONTADDTORECENT;
    let file = show("GetSaveFileNameW\0", owner, title, kinds, folder, name, flags, 32_768, &mut 1, "")?;
    paths(&file).into_iter().next()
}

/// The same, and tells which of the kinds was chosen. `ending` goes to a name typed without one.
pub fn save_as(owner: HWND, title: &str, kinds: &[Kind], folder: Option<&Path>, name: &str, ending: &str) -> Option<(PathBuf, usize)> {
    let flags = OVERWRITEPROMPT | HIDEREADONLY | NOCHANGEDIR | PATHMUSTEXIST | EXPLORER | DONTADDTORECENT;
    let mut kind = 1;
    let file = show("GetSaveFileNameW\0", owner, title, kinds, folder, name, flags, 32_768, &mut kind, ending)?;
    paths(&file).into_iter().next().map(|p| (p, (kind as usize).saturating_sub(1)))
}

/// Asks for one file or several that exist.
pub fn open(owner: HWND, title: &str, kinds: &[Kind], several: bool) -> Vec<PathBuf> {
    let flags = HIDEREADONLY | NOCHANGEDIR | PATHMUSTEXIST | FILEMUSTEXIST | EXPLORER | DONTADDTORECENT;
    // Room for thousands of names; Windows refuses a selection that does not fit.
    let (flags, room) = if several { (flags | ALLOWMULTISELECT, 1 << 20) } else { (flags, 32_768) };
    show("GetOpenFileNameW\0", owner, title, kinds, None, "", flags, room, &mut 1, "").map(|f| paths(&f)).unwrap_or_default()
}

#[allow(clippy::too_many_arguments)]
fn show(function: &'static str, owner: HWND, title: &str, kinds: &[Kind], folder: Option<&Path>, name: &str, flags: u32, room: usize, kind: &mut u32, ending: &str) -> Option<Vec<u16>> {
    com_ready();
    crate::browser::leave_full_screen();
    let f = system_function("comdlg32.dll", function)?;
    let mut file = vec![0u16; room];
    for (to, c) in file.iter_mut().zip(name.encode_utf16()) {
        *to = c;
    }
    let filter = wide(filter_text(kinds));
    let title = wide(title);
    let dir = folder.map(wide);
    let ending = (!ending.is_empty()).then(|| wide(ending));
    // SAFETY: an all-zero OPENFILENAMEW is valid; every pointer set below outlives the call and
    // the file buffer is as long as stated.
    let ok = unsafe {
        let mut o: OPENFILENAMEW = std::mem::zeroed();
        o.lStructSize = size_of::<OPENFILENAMEW>() as u32;
        o.hwndOwner = owner;
        o.lpstrFilter = filter.as_ptr();
        o.nFilterIndex = *kind;
        o.lpstrDefExt = ending.as_ref().map_or(std::ptr::null(), |e| e.as_ptr());
        o.lpstrFile = file.as_mut_ptr();
        o.nMaxFile = file.len() as u32;
        o.lpstrInitialDir = dir.as_ref().map_or(std::ptr::null(), |d| d.as_ptr());
        o.lpstrTitle = title.as_ptr();
        o.Flags = flags;
        let f: unsafe extern "system" fn(*mut OPENFILENAMEW) -> i32 = std::mem::transmute(f);
        let ok = f(&mut o) != 0;
        *kind = o.nFilterIndex;
        ok
    };
    ok.then_some(file)
}

/// Pairs of NUL-terminated strings; `wide` adds the second NUL that ends the list.
fn filter_text(kinds: &[Kind]) -> String {
    kinds.iter().map(|(label, patterns)| format!("{label} ({patterns})\0{patterns}\0")).collect()
}

/// One file is a full path; several are the folder, then each name, all NUL-terminated.
fn paths(file: &[u16]) -> Vec<PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    let parts: Vec<PathBuf> = file.split(|&c| c == 0).take_while(|p| !p.is_empty()).map(|p| PathBuf::from(std::ffi::OsString::from_wide(p))).collect();
    let all = match parts.as_slice() {
        [folder, names @ ..] if !names.is_empty() => names.iter().map(|n| folder.join(n)).collect(),
        _ => parts,
    };
    all.into_iter().filter(|p| p.is_absolute()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chosen_paths() {
        let list = |s: &str| paths(&s.encode_utf16().collect::<Vec<_>>());
        assert_eq!(list("C:\\a\\b.txt\0\0\0"), [PathBuf::from("C:\\a\\b.txt")]);
        assert_eq!(list("C:\\a\0b.txt\0c d.txt\0\0junk\0"), [PathBuf::from("C:\\a\\b.txt"), PathBuf::from("C:\\a\\c d.txt")]);
        assert_eq!(list("C:\\\0b.txt\0c.txt\0\0"), [PathBuf::from("C:\\b.txt"), PathBuf::from("C:\\c.txt")]);
        assert!(list("\0\0").is_empty());
        assert!(list("b.txt\0\0").is_empty(), "only full paths");
    }

    #[test]
    fn kinds_end_with_two_nuls() {
        let w = wide(filter_text(&[("Text", "*.txt;*.md"), ALL_FILES]));
        assert_eq!(String::from_utf16(&w).unwrap(), "Text (*.txt;*.md)\0*.txt;*.md\0All files (*.*)\0*.*\0\0");
    }
}
