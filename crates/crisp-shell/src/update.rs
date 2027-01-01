//! Updates, only when the user asks for them.
//!
//! Crisp never checks by itself (that would be a connection the user did not start). The
//! dashboard's "Check for updates" button fetches two small files from the latest GitHub
//! release: `crisp-update.txt`, which names the version, the zip's address, its size and its
//! SHA-256, and `crisp-update.sig`, an ECDSA P-256 signature over that file. The public key is
//! built into crisp.exe (`update-key.pub`), so a changed file, a different server or a replaced
//! zip is refused. Requests go through Windows' WinHTTP with TLS 1.2 or newer and no cookies.
//!
//! When Crisp itself is the newest version, the same button asks for `crisp-revoked.txt`,
//! `crisp-dangerous.txt` and `crisp-youtube.txt` and their `.sig`, signed with the same key: they name the
//! newest lists of revoked certificates (`crisp-revoked.bin`, see revoked.rs), of dangerous sites
//! (`crisp-dangerous.bin`, see sites.rs) and of YouTube's ad fields (`crisp-youtube.bin`, see
//! youtube.rs), which are published more often than Crisp. Only a list made
//! later than the installed one is offered, and only one that matches the signed SHA-256 goes in.
//!
//! Installing happens in place: the zip is downloaded into `<app>\.update`, checked against the
//! size and hash, its entry names read from the zip's own directory (every one must sit inside
//! the expected folder: no `..`, no backslashes), unpacked
//! with Windows' own tar.exe, and then the old files are moved to `<app>\.old` and the new ones
//! into the app folder. Running programs and DLLs can be renamed on Windows, so this works while
//! Crisp runs; if any move fails, every move is undone. The new crisp.exe removes `.old` once
//! the old processes have exited. Files the user added to `filters\` stay.

use std::ffi::{OsString, c_void};
use std::fs;
use std::io::Write;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};

use crate::downloads::megabytes;

pub const MANIFEST_URL: &str = "https://github.com/crisptech/crisp-browser/releases/latest/download/crisp-update.txt";
pub const SIGNATURE_URL: &str = "https://github.com/crisptech/crisp-browser/releases/latest/download/crisp-update.sig";
/// The lists have releases of their own (marked as pre-releases, so they are never "latest"), because they
/// are renewed between Crisp versions.
const LISTS_URL: &str = "https://github.com/crisptech/crisp-browser/releases/download";
/// After this many days the status bar suggests checking for updates (worked out locally).
pub const REMIND_AFTER_DAYS: u64 = 30;
/// Largest zip accepted, as a guard against a runaway download.
const MAX_ZIP: u64 = 1 << 30;
/// Largest list accepted.
const MAX_LIST: u64 = 256 << 20;
const MAX_SMALL: u64 = 64 * 1024;

/// The public key that signs updates: 64 bytes (X and Y) as hex, or "none" in builds made
/// before a key was created.
const EMBEDDED_KEY: &str = include_str!("../update-key.pub");

pub fn current_version() -> &'static str {
    option_env!("CRISP_VERSION_OVERRIDE").unwrap_or(env!("CARGO_PKG_VERSION"))
}

/// When this crisp.exe was built (seconds since 1970), set by build.rs.
pub fn built_unix() -> u64 {
    env!("CRISP_BUILD_UNIX").parse().unwrap_or(0)
}

pub fn age_days(built: u64, now: u64) -> u64 {
    now.saturating_sub(built) / 86_400
}

/// Days since 1970 to a calendar date (proleptic Gregorian), for "built 2026-12-16".
pub fn date(unix: u64) -> String {
    let z = (unix / 86_400) as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

pub fn now_unix() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// "1.2.3" (an optional "-suffix" is ignored) to numbers that compare in version order.
pub fn parse_version(s: &str) -> Option<(u32, u32, u32)> {
    let core = s.trim().split(['-', '+']).next()?;
    let mut it = core.split('.').map(|p| p.parse::<u32>().ok());
    let v = (it.next()??, it.next()??, it.next()??);
    it.next().is_none().then_some(v)
}

#[derive(Debug, Clone, PartialEq)]
pub struct Manifest {
    pub version: String,
    pub url: String,
    pub size: u64,
    pub sha256: [u8; 32],
    /// The single top folder inside the zip, such as `crisp-0.9.0-win64`.
    pub folder: String,
    /// When the file was signed (from 0.23.4 on).
    pub signed: Option<u64>,
}

#[cfg(test)]
pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn from_hex<const N: usize>(s: &str) -> Option<[u8; N]> {
    let s = s.trim();
    if s.len() != N * 2 || !s.is_ascii() {
        return None;
    }
    let mut out = [0u8; N];
    for (i, o) in out.iter_mut().enumerate() {
        *o = u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).ok()?;
    }
    Some(out)
}

/// Reads `crisp-update.txt`: a first line `crisp-update 1`, then `key value` lines.
pub fn parse_manifest(text: &str) -> Result<Manifest, String> {
    let mut lines = text.lines();
    if lines.next().map(str::trim) != Some("crisp-update 1") {
        return Err("not a Crisp update file (format 1)".into());
    }
    let (mut version, mut url, mut size, mut sha, mut folder, mut signed) = (None, None, None, None, None, None);
    for line in lines {
        let Some((k, v)) = line.trim().split_once(' ') else { continue };
        let v = v.trim();
        match k {
            "version" => version = Some(v.to_string()),
            "url" => url = Some(v.to_string()),
            "size" => size = v.parse::<u64>().ok(),
            "sha256" => sha = from_hex::<32>(v),
            "folder" => folder = Some(v.to_string()),
            "signed" => signed = Some(v.parse::<u64>().map_err(|_| "the update file has a bad date")?),
            _ => {}
        }
    }
    let m = Manifest {
        version: version.ok_or("the update file has no version")?,
        url: url.ok_or("the update file has no address")?,
        size: size.ok_or("the update file has no size")?,
        sha256: sha.ok_or("the update file has no SHA-256")?,
        folder: folder.ok_or("the update file names no folder")?,
        signed,
    };
    if parse_version(&m.version).is_none() {
        return Err(format!("bad version {}", m.version));
    }
    if parse_url(&m.url).is_none() {
        return Err("the update's address is not https".into());
    }
    if m.size == 0 || m.size > MAX_ZIP {
        return Err(format!("bad size {}", m.size));
    }
    if !valid_folder(&m.folder) {
        return Err(format!("bad folder name {}", m.folder));
    }
    Ok(m)
}

/// The lists that come with Crisp and are renewed between its versions.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum List {
    Revoked,
    Dangerous,
    YouTube,
}

impl List {
    const ALL: [List; 3] = [List::Revoked, List::Dangerous, List::YouTube];

    /// Its signed file on github.com, without the ending. Also the first word in that file.
    fn name(self) -> &'static str {
        match self {
            List::Revoked => "crisp-revoked",
            List::Dangerous => "crisp-dangerous",
            List::YouTube => "crisp-youtube",
        }
    }

    fn release(self) -> &'static str {
        match self {
            List::Revoked => "revoked-list",
            List::Dangerous => "dangerous-sites",
            List::YouTube => "youtube-ads",
        }
    }

    fn file(self) -> &'static str {
        match self {
            List::Revoked => crate::revoked::FILE,
            List::Dangerous => crate::sites::DANGEROUS_FILE,
            List::YouTube => crate::youtube::FILE,
        }
    }

    fn what(self) -> &'static str {
        match self {
            List::Revoked => "revoked certificates",
            List::Dangerous => "dangerous sites",
            List::YouTube => "YouTube ads",
        }
    }

    /// When the list in a file was made; None if that is not a complete list of this kind.
    fn made(self, path: &Path) -> Option<u64> {
        match self {
            List::Revoked => crate::revoked::info(path).map(|i| i.made),
            List::Dangerous => crate::sites::made(path),
            List::YouTube => crate::youtube::read(path).map(|f| f.made),
        }
    }

    /// The same for the list the running browser uses.
    fn in_use(self) -> Option<u64> {
        match self {
            List::Revoked => crate::revoked::active().map(|i| i.made),
            List::Dangerous => crate::sites::dangerous_made(),
            List::YouTube => crate::youtube::made(),
        }
    }

    fn installed(self) -> Option<u64> {
        app_dir().and_then(|d| self.made(&d.join(self.file()))).or_else(|| self.in_use())
    }
}

pub fn lists_in_use() -> [(List, Option<u64>); 3] {
    List::ALL.map(|l| (l, l.in_use()))
}

/// The status bar's reminder when a list is old (None while they are new, or without them).
pub fn old_list_note(now: u64) -> Option<String> {
    lists_in_use().into_iter().find_map(|(l, made)| list_age_note(l, made?, now))
}

fn list_age_note(list: List, made: u64, now: u64) -> Option<String> {
    let days = age_days(made, now);
    // The names of YouTube's ad fields stay good until YouTube changes them.
    (list != List::YouTube && days >= REMIND_AFTER_DAYS).then(|| format!("The list of {} is {days} days old: check for updates in the Privacy window", list.what()))
}

/// What a list's signed file says about the newest one.
#[derive(Debug, Clone, PartialEq)]
pub struct ListManifest {
    pub list: List,
    pub made: u64,
    pub url: String,
    pub size: u64,
    pub sha256: [u8; 32],
}

/// Reads a list's signed file: a first line such as `crisp-revoked 1`, then `key value` lines. The first
/// lines differ, so no signed file can stand in for another.
pub fn parse_list_manifest(list: List, text: &str) -> Result<ListManifest, String> {
    let mut lines = text.lines();
    if lines.next().and_then(|l| l.trim().strip_suffix(" 1")) != Some(list.name()) {
        return Err("not a Crisp list file (format 1)".into());
    }
    let (mut made, mut url, mut size, mut sha) = (None, None, None, None);
    for line in lines {
        let Some((k, v)) = line.trim().split_once(' ') else { continue };
        let v = v.trim();
        match k {
            "made" => made = v.parse::<u64>().ok(),
            "url" => url = Some(v.to_string()).filter(|u| parse_url(u).is_some()),
            "size" => size = v.parse::<u64>().ok().filter(|s| (1..=MAX_LIST).contains(s)),
            "sha256" => sha = from_hex::<32>(v),
            _ => {}
        }
    }
    Ok(ListManifest {
        list,
        made: made.ok_or("the list file has no date")?,
        url: url.ok_or("the list file has no https address")?,
        size: size.ok_or("the list file has no valid size")?,
        sha256: sha.ok_or("the list file has no SHA-256")?,
    })
}

/// A release folder name: one plain path component.
fn valid_folder(name: &str) -> bool {
    !name.is_empty() && !name.contains(['/', '\\', ':']) && !name.starts_with('.')
}

#[derive(Debug, PartialEq)]
pub struct Url {
    pub secure: bool,
    pub host: String,
    pub port: u16,
    pub path: String,
}

/// Accepts https:// anywhere, and http:// only to 127.0.0.1 (the test server).
pub fn parse_url(url: &str) -> Option<Url> {
    let (secure, rest) = if let Some(r) = url.strip_prefix("https://") {
        (true, r)
    } else {
        (false, url.strip_prefix("http://127.0.0.1")?)
    };
    let (authority, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, "/"),
    };
    let (host, port) = if secure {
        match authority.rsplit_once(':') {
            Some((h, p)) => (h.to_string(), p.parse().ok()?),
            None => (authority.to_string(), 443),
        }
    } else {
        // authority is ":port" or empty after "127.0.0.1".
        ("127.0.0.1".to_string(), if authority.is_empty() { 80 } else { authority.strip_prefix(':')?.parse().ok()? })
    };
    let host_ok = !host.is_empty() && host.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-');
    (host_ok && !path.contains(char::is_whitespace)).then_some(Url { secure, host, port, path: path.to_string() })
}

/// A zip entry may only be the expected top folder or something inside it, with plain names.
pub fn safe_entry(name: &str, folder: &str) -> bool {
    let name = name.trim_end_matches('/');
    if name == folder {
        return true;
    }
    let Some(inner) = name.strip_prefix(folder).and_then(|r| r.strip_prefix('/')) else { return false };
    !inner.is_empty() && !inner.contains(['\\', ':']) && inner.split('/').all(|part| !part.is_empty() && part != "." && part != "..")
}

/// The key that checks updates: the built-in one, or for the test script a key given in
/// CRISP_TEST_UPDATE_KEY together with a 127.0.0.1 address in CRISP_TEST_UPDATE_URL (both are
/// ignored otherwise).
pub struct Source {
    pub manifest: String,
    pub signature: String,
    pub key: [u8; 64],
}

impl Source {
    /// Where a list's signed file is. The test server has it next to the update file.
    fn list_file(&self, list: List) -> String {
        if self.manifest == MANIFEST_URL { format!("{LISTS_URL}/{}/{}.txt", list.release(), list.name()) } else { self.manifest.replace("crisp-update", list.name()) }
    }
}

pub fn source() -> Option<Source> {
    if let (Ok(url), Ok(key)) = (std::env::var("CRISP_TEST_UPDATE_URL"), std::env::var("CRISP_TEST_UPDATE_KEY"))
        && url.starts_with("http://127.0.0.1:")
        && let Some(key) = from_hex::<64>(&key)
    {
        return Some(Source {
            signature: url.replace(".txt", ".sig"),
            manifest: url,
            key,
        });
    }
    let key = EMBEDDED_KEY.lines().map(str::trim).find(|l| !l.is_empty() && !l.starts_with('#')).and_then(from_hex::<64>)?;
    Some(Source {
        manifest: MANIFEST_URL.into(),
        signature: SIGNATURE_URL.into(),
        key,
    })
}

#[derive(Debug, PartialEq)]
pub enum Checked {
    UpToDate,
    Available(Manifest),
}

/// Fetches a small text file and its signature; the text only if the signature is valid.
fn fetch_signed(manifest: &str, signature: &str, key: &[u8; 64], what: &str) -> Result<String, String> {
    let text = fetch(manifest, MAX_SMALL)?;
    let sig_text = fetch(signature, MAX_SMALL)?;
    let sig = from_hex::<64>(&String::from_utf8_lossy(&sig_text)).ok_or("the signature file is not a P-256 signature")?;
    if !crypto::verify(key, &text, &sig)? {
        return Err(format!("the {what} file's signature is not valid: refused"));
    }
    Ok(String::from_utf8_lossy(&text).into_owned())
}

/// The newest dates this copy has seen on signed files: the update file's, then each list's. Kept in the settings,
/// because a signature alone does not say that a file is the newest one: somebody could show an old one again.
pub type Seen = [u64; 4];
static SEEN: std::sync::Mutex<Seen> = std::sync::Mutex::new([0; 4]);

/// Gives the updater the dates from the settings, once at the start.
pub fn remember(seen: Seen) {
    if let Ok(mut s) = SEEN.lock() {
        *s = seen;
    }
}

pub fn seen() -> Seen {
    SEEN.lock().map(|s| *s).unwrap_or_default()
}

/// What the date on a signed file says: an error if it is older than one seen before, otherwise the newest date to
/// remember and, if the file may be an old one, why. `built` is when this Crisp was built (0 for a list).
fn freshness(what: &str, dated: Option<u64>, seen: u64, built: u64, now: u64) -> Result<(u64, Option<String>), String> {
    let Some(dated) = dated else {
        if seen > 0 {
            return Err(format!("the {what} file has no date, and one from {} had: this is an old one, refused", date(seen)));
        }
        return Ok((0, Some(format!("the {what} file on offer has no date, so it may be an old one"))));
    };
    if dated < seen {
        return Err(format!("the {what} file is from {}, and Crisp has already seen one from {}: this is an old one, refused", date(dated), date(seen)));
    }
    // A clock that is a little slow is no reason to worry. A date in the future is never remembered: it would lock out all later files.
    if dated > now + 86_400 {
        return Ok((seen, Some(format!("the {what} file on offer is dated {}, in the future: is this computer's clock right?", date(dated)))));
    }
    let days = age_days(dated, now);
    let note = if days >= REMIND_AFTER_DAYS {
        Some(format!("the {what} file on offer is {days} days old, so there may be a newer one"))
    } else if dated < built {
        Some(format!("the {what} file on offer is older than this Crisp, so there may be a newer one"))
    } else {
        None
    };
    Ok((dated, note))
}

fn check_date(what: &str, slot: usize, dated: Option<u64>, built: u64) -> Result<Option<String>, String> {
    let mut all = SEEN.lock().map_err(|_| "the dates seen before cannot be read")?;
    let (newest, note) = freshness(what, dated, all[slot], built, now_unix())?;
    all[slot] = newest;
    Ok(note)
}

/// Fetches and verifies a list's signed file: the newest list if it was made later than `installed`, and a doubt
/// about its date.
pub fn check_list(src: &Source, list: List, installed: Option<u64>) -> Result<(Option<ListManifest>, Option<String>), String> {
    let file = src.list_file(list);
    let m = parse_list_manifest(list, &fetch_signed(&file, &file.replace(".txt", ".sig"), &src.key, "list")?)?;
    let doubt = check_date("list", 1 + list as usize, Some(m.made), 0)?;
    // Old is normal for this one, see list_age_note.
    let doubt = doubt.filter(|_| list != List::YouTube || m.made > now_unix());
    Ok(((m.made > installed.unwrap_or(0)).then_some(m), doubt))
}

/// Fetches and verifies the update file; the text is a doubt about its date. Runs on a worker thread.
pub fn check(src: &Source) -> Result<(Checked, Option<String>), String> {
    let m = parse_manifest(&fetch_signed(&src.manifest, &src.signature, &src.key, "update")?)?;
    let doubt = check_date("update", 0, m.signed, built_unix())?;
    let newer = parse_version(&m.version) > parse_version(current_version());
    Ok((if newer { Checked::Available(m) } else { Checked::UpToDate }, doubt))
}

/// The folder an update installs into: crisp.exe's own, if it holds the unpacked zip
/// (WebKit2.dll next to crisp.exe). A developer build running from target\ has none.
pub fn app_dir() -> Option<PathBuf> {
    let dir = std::env::current_exe().ok()?.parent()?.to_path_buf();
    dir.join("WebKit2.dll").is_file().then_some(dir)
}

/// Downloads, checks and unpacks an update into `<app>\.update`, ready for [`apply_staged`].
/// The running browser's files are not touched: WebKit starts its page processes from the
/// folder WebKit2.dll was loaded from, so swapping files now would give the old browser new
/// page processes. `progress` gets bytes so far.
pub fn stage(app: &Path, m: &Manifest, mut progress: impl FnMut(u64)) -> Result<(), String> {
    let work = app.join(".update");
    let _ = fs::remove_dir_all(&work);
    fs::create_dir_all(&work).map_err(|e| format!("cannot write in the Crisp folder: {e}"))?;
    let zip = work.join(format!("{}.zip", m.folder));
    let (size, sha) = download(&m.url, &zip, m.size, &mut progress)?;
    if size != m.size || sha != m.sha256 {
        let _ = fs::remove_dir_all(&work);
        return Err("the download does not match the signed size and SHA-256: refused".into());
    }
    let entries = zip_names(&zip)?;
    if entries.is_empty() || !entries.iter().all(|e| safe_entry(e, &m.folder)) {
        let _ = fs::remove_dir_all(&work);
        return Err("the zip holds files outside its folder: refused".into());
    }
    let unpacked = work.join("new");
    fs::create_dir_all(&unpacked).map_err(|e| e.to_string())?;
    let tar = PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into())).join(r"System32\tar.exe");
    let args = [OsString::from("-xf"), zip.clone().into(), "-C".into(), unpacked.clone().into()];
    let code = run(&tar, &args, true)?;
    if code != 0 {
        let _ = fs::remove_dir_all(&work);
        return Err(format!("tar.exe could not unpack the zip (exit code {code})"));
    }
    let root = unpacked.join(&m.folder);
    if !root.join("crisp.exe").is_file() || !root.join("WebKit2.dll").is_file() {
        let _ = fs::remove_dir_all(&work);
        return Err("the zip has no crisp.exe and WebKit2.dll".into());
    }
    fs::write(work.join("ready"), &m.folder).map_err(|e| e.to_string())?;
    Ok(())
}

/// Downloads and checks a list and puts it in place of the installed one. The old file can be in use:
/// Windows lets it be moved to `.old` all the same, and the next start removes it. Crisp reads the new
/// one from the next start on.
pub fn install_list(app: &Path, m: &ListManifest, mut progress: impl FnMut(u64)) -> Result<(), String> {
    let work = app.join(".update");
    fs::create_dir_all(&work).map_err(|e| format!("cannot write in the Crisp folder: {e}"))?;
    let file = m.list.file();
    let new = work.join(file);
    let result = download(&m.url, &new, m.size, &mut progress).and_then(|(size, sha)| {
        if size != m.size || sha != m.sha256 {
            return Err("the download does not match the signed size and SHA-256: refused".into());
        }
        if m.list.made(&new) != Some(m.made) {
            return Err("the download is not a list this Crisp can read".into());
        }
        let current = app.join(file);
        let old = app.join(".old");
        let aside = old.join(format!("{file}.{}", m.made));
        let had_one = current.is_file();
        if had_one {
            fs::create_dir_all(&old).and_then(|_| fs::rename(&current, &aside)).map_err(|e| format!("could not move the old list away ({e})"))?;
        }
        fs::rename(&new, &current).map_err(|e| {
            if had_one {
                let _ = fs::rename(&aside, &current);
            }
            format!("could not put the new list in place ({e})")
        })
    });
    let _ = fs::remove_file(&new);
    let _ = fs::remove_dir(&work);
    result
}

/// A list renewed after the incoming version was packed stays: the older one in the zip is
/// replaced by it before the files are swapped.
fn keep_newer_lists(app: &Path, new_root: &Path) {
    for list in List::ALL {
        let (mine, theirs) = (app.join(list.file()), new_root.join(list.file()));
        if let (Some(a), Some(b)) = (list.made(&mine), list.made(&theirs))
            && a > b
        {
            let _ = fs::copy(&mine, &theirs);
        }
    }
}

/// [`apply_staged`] on this crisp.exe's folder when an update is waiting. Called as the
/// browser ends; Ok(true) when the files were swapped.
pub fn apply_now() -> Result<bool, String> {
    match (state(), app_dir()) {
        (State::Installed(_), Some(app)) => apply_staged(&app),
        _ => Ok(false),
    }
}

/// Swaps in an update [`stage`] left ready, if there is one. Called by the old browser just
/// before it ends (Restart now, or closing Crisp). Afterwards `.update` holds only leftovers,
/// which the new browser removes with `.old`.
pub fn apply_staged(app: &Path) -> Result<bool, String> {
    let work = app.join(".update");
    let Ok(folder) = fs::read_to_string(work.join("ready")) else { return Ok(false) };
    let folder = folder.trim();
    if !valid_folder(folder) {
        return Err("the prepared update is damaged".into());
    }
    let root = work.join("new").join(folder);
    let _ = fs::remove_file(work.join("ready"));
    keep_newer_lists(app, &root);
    swap(app, &root)?;
    Ok(true)
}

/// Every file below `dir`, as paths relative to it.
fn files_below(dir: &Path) -> std::io::Result<Vec<PathBuf>> {
    let mut out = Vec::new();
    let mut todo = vec![PathBuf::new()];
    while let Some(rel) = todo.pop() {
        for e in fs::read_dir(dir.join(&rel))? {
            let e = e?;
            let r = rel.join(e.file_name());
            if e.file_type()?.is_dir() {
                todo.push(r);
            } else {
                out.push(r);
            }
        }
    }
    Ok(out)
}

/// Which of the app folder's files move out: all of them except our own work folders and
/// files the user added to filters\ (a list the new version also ships is replaced).
pub fn moves_out(current: &[PathBuf], incoming: &[PathBuf]) -> Vec<PathBuf> {
    current
        .iter()
        .filter(|p| {
            let first = p.components().next().map(|c| c.as_os_str().to_string_lossy().to_lowercase()).unwrap_or_default();
            if first == ".update" || first == ".old" {
                return false;
            }
            first != "filters" || incoming.contains(p)
        })
        .cloned()
        .collect()
}

/// Moves the old files to `.old` and the new ones in; undoes every move if one fails.
pub fn swap(app: &Path, new_root: &Path) -> Result<(), String> {
    let old = app.join(".old");
    if old.exists() && fs::remove_dir_all(&old).is_err() {
        return Err("the previous update is still finishing: restart Crisp, then try again".into());
    }
    let incoming = files_below(new_root).map_err(|e| e.to_string())?;
    let current = files_below(app).map_err(|e| e.to_string())?;
    let out = moves_out(&current, &incoming);
    let mut done: Vec<(PathBuf, PathBuf)> = Vec::new();
    let go = |from: PathBuf, to: PathBuf, done: &mut Vec<(PathBuf, PathBuf)>| -> std::io::Result<()> {
        if let Some(parent) = to.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::rename(&from, &to)?;
        done.push((from, to));
        Ok(())
    };
    let result = out
        .iter()
        .try_for_each(|rel| go(app.join(rel), old.join(rel), &mut done))
        .and_then(|_| incoming.iter().try_for_each(|rel| go(new_root.join(rel), app.join(rel), &mut done)));
    if let Err(e) = result {
        for (from, to) in done.iter().rev() {
            let _ = fs::rename(to, from);
        }
        return Err(format!("could not replace the files ({e}); the old version is back in place"));
    }
    Ok(())
}

/// Removes what an update left behind, once the old processes let go of their files. Runs on
/// a worker thread at start-up; tries for up to a minute.
pub fn clean_up(app: &Path) {
    for dir in [app.join(".old"), app.join(".update")] {
        for _ in 0..30 {
            if !dir.exists() || fs::remove_dir_all(&dir).is_ok() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_secs(2));
        }
    }
}

/// The entry names in a zip's central directory (what an unzip tool would create). Zip64 is
/// refused: a Crisp release is far below 4 GB and 65,535 files.
pub fn zip_names(path: &Path) -> Result<Vec<String>, String> {
    use std::io::{Read, Seek, SeekFrom};
    let bad = || "the zip is damaged".to_string();
    let mut f = fs::File::open(path).map_err(|e| e.to_string())?;
    let len = f.metadata().map_err(|e| e.to_string())?.len();
    let tail_len = len.min(65_557) as usize;
    let mut tail = vec![0u8; tail_len];
    f.seek(SeekFrom::Start(len - tail_len as u64)).and_then(|_| f.read_exact(&mut tail)).map_err(|e| e.to_string())?;
    let eocd = (0..tail_len.saturating_sub(21)).rev().find(|&i| tail[i..i + 4] == [0x50, 0x4b, 0x05, 0x06]).ok_or_else(bad)?;
    let u16_at = |b: &[u8], i: usize| u16::from_le_bytes([b[i], b[i + 1]]) as usize;
    let u32_at = |b: &[u8], i: usize| u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]) as u64;
    let (count, size, offset) = (u16_at(&tail, eocd + 10), u32_at(&tail, eocd + 12), u32_at(&tail, eocd + 16));
    if count == 0xFFFF || size == 0xFFFF_FFFF || offset == 0xFFFF_FFFF || offset + size > len || size > 64 << 20 {
        return Err(bad());
    }
    let mut cd = vec![0u8; size as usize];
    f.seek(SeekFrom::Start(offset)).and_then(|_| f.read_exact(&mut cd)).map_err(|e| e.to_string())?;
    let mut names = Vec::with_capacity(count);
    let mut at = 0;
    for _ in 0..count {
        if at + 46 > cd.len() || cd[at..at + 4] != [0x50, 0x4b, 0x01, 0x02] {
            return Err(bad());
        }
        let (n, e, c) = (u16_at(&cd, at + 28), u16_at(&cd, at + 30), u16_at(&cd, at + 32));
        let name = cd.get(at + 46..at + 46 + n).ok_or_else(bad)?;
        names.push(String::from_utf8_lossy(name).into_owned());
        at += 46 + n + e + c;
    }
    Ok(names)
}

/// One argument quoted the way CommandLineToArgvW reads it back.
pub fn quote_arg(arg: &str) -> String {
    if !arg.is_empty() && !arg.contains([' ', '\t', '"']) {
        return arg.to_string();
    }
    let mut out = String::from('"');
    let mut slashes = 0;
    for ch in arg.chars() {
        match ch {
            '\\' => slashes += 1,
            '"' => {
                out.extend(std::iter::repeat_n('\\', slashes * 2 + 1));
                out.push('"');
                slashes = 0;
            }
            _ => {
                out.extend(std::iter::repeat_n('\\', slashes));
                out.push(ch);
                slashes = 0;
            }
        }
    }
    out.extend(std::iter::repeat_n('\\', slashes * 2));
    out.push('"');
    out
}

/// Starts a program through CreateProcessW (std::process would add about 100 KB to crisp.exe).
/// `wait`: run it without a window and return its exit code.
fn run(exe: &Path, args: &[OsString], wait: bool) -> Result<u32, String> {
    #[repr(C)]
    struct StartupInfo {
        cb: u32,
        reserved: *mut u16,
        desktop: *mut u16,
        title: *mut u16,
        pos_size_counts: [u32; 7],
        flags: u32,
        show: u16,
        reserved2: u16,
        reserved3: *mut u8,
        handles: [*mut c_void; 3],
    }
    #[repr(C)]
    struct ProcessInfo {
        process: *mut c_void,
        thread: *mut c_void,
        pid: u32,
        tid: u32,
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CreateProcessW(
            app: *const u16,
            cmd: *mut u16,
            pa: *const c_void,
            ta: *const c_void,
            inherit: i32,
            flags: u32,
            env: *const c_void,
            dir: *const u16,
            si: *const StartupInfo,
            pi: *mut ProcessInfo,
        ) -> i32;
        fn WaitForSingleObject(h: *mut c_void, ms: u32) -> u32;
        fn GetExitCodeProcess(h: *mut c_void, code: *mut u32) -> i32;
        fn CloseHandle(h: *mut c_void) -> i32;
    }
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let mut line = quote_arg(&exe.to_string_lossy());
    for a in args {
        line.push(' ');
        line.push_str(&quote_arg(&a.to_string_lossy()));
    }
    let mut cmd: Vec<u16> = line.encode_utf16().chain(std::iter::once(0)).collect();
    let app: Vec<u16> = exe.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
    // SAFETY: a zeroed STARTUPINFOW with its size set means "no options"; both strings are
    // NUL-terminated and cmd is writable, as CreateProcessW requires.
    unsafe {
        let mut si: StartupInfo = std::mem::zeroed();
        si.cb = size_of::<StartupInfo>() as u32;
        let mut pi: ProcessInfo = std::mem::zeroed();
        let flags = if wait { CREATE_NO_WINDOW } else { 0 };
        if CreateProcessW(app.as_ptr(), cmd.as_mut_ptr(), null(), null(), 0, flags, null(), null(), &si, &mut pi) == 0 {
            return Err(format!("could not start {}: {}", exe.display(), std::io::Error::last_os_error()));
        }
        let mut code = 0;
        if wait {
            WaitForSingleObject(pi.process, 10 * 60 * 1000);
            GetExitCodeProcess(pi.process, &mut code);
        }
        CloseHandle(pi.thread);
        CloseHandle(pi.process);
        Ok(code)
    }
}

fn fetch(url: &str, max: u64) -> Result<Vec<u8>, String> {
    let mut body = Vec::new();
    http_get(url, max, |chunk| {
        body.extend_from_slice(chunk);
        Ok(())
    })?;
    Ok(body)
}

fn download(url: &str, to: &Path, expected: u64, progress: &mut impl FnMut(u64)) -> Result<(u64, [u8; 32]), String> {
    let mut file = fs::File::create(to).map_err(|e| e.to_string())?;
    let mut hash = crypto::Sha256::new()?;
    let mut got = 0u64;
    http_get(url, expected, |chunk| {
        file.write_all(chunk).map_err(|e| e.to_string())?;
        hash.update(chunk)?;
        got += chunk.len() as u64;
        progress(got);
        Ok(())
    })?;
    file.flush().map_err(|e| e.to_string())?;
    Ok((got, hash.finish()?))
}

/// GET through WinHTTP, passing the body to `sink` in pieces. Refuses more than `max` bytes.
fn http_get(url: &str, max: u64, mut sink: impl FnMut(&[u8]) -> Result<(), String>) -> Result<(), String> {
    use winhttp::*;
    let u = parse_url(url).ok_or_else(|| format!("refused address {url}"))?;
    let w = |s: &str| s.encode_utf16().chain(std::iter::once(0)).collect::<Vec<u16>>();
    // SAFETY: WinHTTP calls with NUL-terminated strings and buffers of the sizes given; every
    // handle is closed by Handle's Drop.
    unsafe {
        let agent = w("Crisp-Update");
        let session = Handle(WinHttpOpen(agent.as_ptr(), WINHTTP_ACCESS_TYPE_DEFAULT_PROXY, null(), null(), 0));
        if session.0.is_null() {
            return Err(last("WinHttpOpen"));
        }
        let tls13 = WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_2 | WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_3;
        if WinHttpSetOption(session.0, WINHTTP_OPTION_SECURE_PROTOCOLS, &tls13 as *const u32 as *const c_void, 4) == 0 {
            let tls12 = WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_2;
            WinHttpSetOption(session.0, WINHTTP_OPTION_SECURE_PROTOCOLS, &tls12 as *const u32 as *const c_void, 4);
        }
        WinHttpSetTimeouts(session.0, 15_000, 15_000, 30_000, 30_000);
        let host = w(&u.host);
        let conn = Handle(WinHttpConnect(session.0, host.as_ptr(), u.port, 0));
        if conn.0.is_null() {
            return Err(last("WinHttpConnect"));
        }
        let (verb, path) = (w("GET"), w(&u.path));
        let flags = if u.secure { WINHTTP_FLAG_SECURE } else { 0 };
        let req = Handle(WinHttpOpenRequest(conn.0, verb.as_ptr(), path.as_ptr(), null(), null(), null(), flags));
        if req.0.is_null() {
            return Err(last("WinHttpOpenRequest"));
        }
        let no_cookies = WINHTTP_DISABLE_COOKIES;
        WinHttpSetOption(req.0, WINHTTP_OPTION_DISABLE_FEATURE, &no_cookies as *const u32 as *const c_void, 4);
        if WinHttpSendRequest(req.0, null(), 0, null(), 0, 0, 0) == 0 || WinHttpReceiveResponse(req.0, null_mut()) == 0 {
            return Err(last("the request"));
        }
        let (mut status, mut len) = (0u32, 4u32);
        WinHttpQueryHeaders(req.0, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, null(), &mut status as *mut u32 as *mut c_void, &mut len, null_mut());
        if status != 200 {
            return Err(format!("the server answered {status}"));
        }
        let mut total = 0u64;
        let mut buf = vec![0u8; 64 * 1024];
        loop {
            let mut read = 0u32;
            if WinHttpReadData(req.0, buf.as_mut_ptr() as *mut c_void, buf.len() as u32, &mut read) == 0 {
                return Err(last("reading the download"));
            }
            if read == 0 {
                return Ok(());
            }
            total += read as u64;
            if total > max {
                return Err("the download is larger than announced: refused".into());
            }
            sink(&buf[..read as usize])?;
        }
    }
}

fn last(what: &str) -> String {
    let code = std::io::Error::last_os_error().raw_os_error().unwrap_or(0);
    let why = match code {
        12002 => "timed out",
        12007 => "name not found",
        12029 => "could not connect",
        12175 | 12045 | 12169 => "the server's certificate was refused",
        _ => "failed",
    };
    format!("{what} {why} (WinHTTP error {code})")
}

#[allow(non_snake_case, clippy::upper_case_acronyms)]
mod winhttp {
    use std::ffi::c_void;
    pub type HINTERNET = *mut c_void;
    pub const WINHTTP_ACCESS_TYPE_DEFAULT_PROXY: u32 = 0;
    pub const WINHTTP_FLAG_SECURE: u32 = 0x0080_0000;
    pub const WINHTTP_OPTION_SECURE_PROTOCOLS: u32 = 84;
    pub const WINHTTP_OPTION_DISABLE_FEATURE: u32 = 63;
    pub const WINHTTP_DISABLE_COOKIES: u32 = 0x1;
    pub const WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_2: u32 = 0x0800;
    pub const WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_3: u32 = 0x2000;
    pub const WINHTTP_QUERY_STATUS_CODE: u32 = 19;
    pub const WINHTTP_QUERY_FLAG_NUMBER: u32 = 0x2000_0000;

    pub struct Handle(pub HINTERNET);
    impl Drop for Handle {
        fn drop(&mut self) {
            if !self.0.is_null() {
                // SAFETY: a handle WinHTTP gave us, closed once.
                unsafe { WinHttpCloseHandle(self.0) };
            }
        }
    }

    #[link(name = "winhttp")]
    unsafe extern "system" {
        pub fn WinHttpOpen(agent: *const u16, access: u32, proxy: *const u16, bypass: *const u16, flags: u32) -> HINTERNET;
        pub fn WinHttpConnect(session: HINTERNET, server: *const u16, port: u16, reserved: u32) -> HINTERNET;
        pub fn WinHttpOpenRequest(
            connect: HINTERNET,
            verb: *const u16,
            object: *const u16,
            version: *const u16,
            referrer: *const u16,
            accept: *const *const u16,
            flags: u32,
        ) -> HINTERNET;
        pub fn WinHttpSetOption(h: HINTERNET, option: u32, buf: *const c_void, len: u32) -> i32;
        pub fn WinHttpSetTimeouts(h: HINTERNET, resolve: i32, connect: i32, send: i32, receive: i32) -> i32;
        pub fn WinHttpSendRequest(h: HINTERNET, headers: *const u16, headers_len: u32, optional: *const c_void, optional_len: u32, total: u32, context: usize) -> i32;
        pub fn WinHttpReceiveResponse(h: HINTERNET, reserved: *mut c_void) -> i32;
        pub fn WinHttpQueryHeaders(h: HINTERNET, info: u32, name: *const u16, buf: *mut c_void, len: *mut u32, index: *mut u32) -> i32;
        pub fn WinHttpReadData(h: HINTERNET, buf: *mut c_void, to_read: u32, read: *mut u32) -> i32;
        pub fn WinHttpCloseHandle(h: HINTERNET) -> i32;
    }
}

/// SHA-256 and ECDSA P-256 through Windows' CNG (bcrypt.dll).
pub mod crypto {
    use std::ffi::c_void;
    use std::ptr::{null, null_mut};

    type Handle = *mut c_void;

    #[link(name = "bcrypt")]
    unsafe extern "system" {
        fn BCryptOpenAlgorithmProvider(alg: *mut Handle, id: *const u16, implementation: *const u16, flags: u32) -> i32;
        fn BCryptCloseAlgorithmProvider(alg: Handle, flags: u32) -> i32;
        fn BCryptCreateHash(alg: Handle, hash: *mut Handle, object: *mut u8, object_len: u32, secret: *const u8, secret_len: u32, flags: u32) -> i32;
        fn BCryptHashData(hash: Handle, input: *const u8, len: u32, flags: u32) -> i32;
        fn BCryptFinishHash(hash: Handle, out: *mut u8, len: u32, flags: u32) -> i32;
        fn BCryptDestroyHash(hash: Handle) -> i32;
        fn BCryptImportKeyPair(alg: Handle, import_key: Handle, blob_type: *const u16, key: *mut Handle, input: *const u8, len: u32, flags: u32) -> i32;
        fn BCryptVerifySignature(key: Handle, padding: *const c_void, hash: *const u8, hash_len: u32, sig: *const u8, sig_len: u32, flags: u32) -> i32;
        fn BCryptDestroyKey(key: Handle) -> i32;
        #[cfg(test)]
        fn BCryptGenerateKeyPair(alg: Handle, key: *mut Handle, length: u32, flags: u32) -> i32;
        #[cfg(test)]
        fn BCryptFinalizeKeyPair(key: Handle, flags: u32) -> i32;
        #[cfg(test)]
        fn BCryptExportKey(key: Handle, export_key: Handle, blob_type: *const u16, out: *mut u8, len: u32, got: *mut u32, flags: u32) -> i32;
        #[cfg(test)]
        fn BCryptSignHash(key: Handle, padding: *const c_void, hash: *const u8, hash_len: u32, sig: *mut u8, sig_len: u32, got: *mut u32, flags: u32) -> i32;
    }

    /// "ECS1": BCRYPT_ECDSA_PUBLIC_P256_MAGIC.
    const P256_PUBLIC_MAGIC: u32 = 0x3153_4345;

    fn w(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    struct Alg(Handle);
    impl Alg {
        fn open(id: &str) -> Result<Alg, String> {
            let mut h = null_mut();
            let id = w(id);
            // SAFETY: out-pointer to a handle; NUL-terminated algorithm name.
            let st = unsafe { BCryptOpenAlgorithmProvider(&mut h, id.as_ptr(), null(), 0) };
            if st != 0 { Err(format!("CNG could not open {} (0x{st:08x})", String::from_utf16_lossy(&id[..id.len() - 1]))) } else { Ok(Alg(h)) }
        }
    }
    impl Drop for Alg {
        fn drop(&mut self) {
            // SAFETY: provider opened by us, closed once.
            unsafe { BCryptCloseAlgorithmProvider(self.0, 0) };
        }
    }

    pub struct Sha256 {
        _alg: Alg,
        hash: Handle,
    }

    impl Sha256 {
        pub fn new() -> Result<Sha256, String> {
            let alg = Alg::open("SHA256")?;
            let mut hash = null_mut();
            // SAFETY: CNG allocates the hash object itself when none is given.
            let st = unsafe { BCryptCreateHash(alg.0, &mut hash, null_mut(), 0, null(), 0, 0) };
            if st != 0 {
                return Err(format!("CNG could not start a hash (0x{st:08x})"));
            }
            Ok(Sha256 { _alg: alg, hash })
        }

        pub fn update(&mut self, data: &[u8]) -> Result<(), String> {
            for part in data.chunks(u32::MAX as usize) {
                // SAFETY: part is a live slice of the length given.
                let st = unsafe { BCryptHashData(self.hash, part.as_ptr(), part.len() as u32, 0) };
                if st != 0 {
                    return Err(format!("hashing failed (0x{st:08x})"));
                }
            }
            Ok(())
        }

        pub fn finish(self) -> Result<[u8; 32], String> {
            let mut out = [0u8; 32];
            // SAFETY: 32-byte buffer for SHA-256.
            let st = unsafe { BCryptFinishHash(self.hash, out.as_mut_ptr(), 32, 0) };
            if st != 0 { Err(format!("hashing failed (0x{st:08x})")) } else { Ok(out) }
        }
    }

    impl Drop for Sha256 {
        fn drop(&mut self) {
            // SAFETY: hash object created by us, destroyed once.
            unsafe { BCryptDestroyHash(self.hash) };
        }
    }

    pub fn sha256(data: &[u8]) -> Result<[u8; 32], String> {
        let mut h = Sha256::new()?;
        h.update(data)?;
        h.finish()
    }

    /// Checks an ECDSA P-256 signature (r and s, 32 bytes each) over SHA-256 of `data`, with a
    /// public key given as X and Y (32 bytes each).
    pub fn verify(key: &[u8; 64], data: &[u8], sig: &[u8; 64]) -> Result<bool, String> {
        let alg = Alg::open("ECDSA_P256")?;
        let mut blob = Vec::with_capacity(72);
        blob.extend_from_slice(&P256_PUBLIC_MAGIC.to_le_bytes());
        blob.extend_from_slice(&32u32.to_le_bytes());
        blob.extend_from_slice(key);
        let kind = w("ECCPUBLICBLOB");
        let mut k = null_mut();
        // SAFETY: blob is a BCRYPT_ECCKEY_BLOB header followed by X and Y.
        let st = unsafe { BCryptImportKeyPair(alg.0, null_mut(), kind.as_ptr(), &mut k, blob.as_ptr(), blob.len() as u32, 0) };
        if st != 0 {
            return Ok(false); // not a point on the curve: no valid signature can exist
        }
        let digest = sha256(data)?;
        // SAFETY: k is a live key; digest and sig have the lengths given.
        let st = unsafe { BCryptVerifySignature(k, null(), digest.as_ptr(), 32, sig.as_ptr(), 64, 0) };
        // SAFETY: key imported above, destroyed once.
        unsafe { BCryptDestroyKey(k) };
        Ok(st == 0)
    }

    /// A throwaway key pair for the tests: (public X||Y, signer).
    #[cfg(test)]
    pub fn test_key() -> ([u8; 64], impl Fn(&[u8]) -> [u8; 64]) {
        let alg = Alg::open("ECDSA_P256").unwrap();
        let mut k = null_mut();
        let kind = w("ECCPUBLICBLOB");
        let mut blob = [0u8; 72];
        let mut got = 0u32;
        // SAFETY: test-only CNG calls with buffers of the sizes given.
        unsafe {
            assert_eq!(BCryptGenerateKeyPair(alg.0, &mut k, 256, 0), 0);
            assert_eq!(BCryptFinalizeKeyPair(k, 0), 0);
            assert_eq!(BCryptExportKey(k, null_mut(), kind.as_ptr(), blob.as_mut_ptr(), 72, &mut got, 0), 0);
        }
        let mut public = [0u8; 64];
        public.copy_from_slice(&blob[8..72]);
        let key = k as usize;
        let sign = move |data: &[u8]| {
            let _alg = &alg;
            let digest = sha256(data).unwrap();
            let mut sig = [0u8; 64];
            let mut got = 0u32;
            // SAFETY: the key lives as long as the closure (it is never destroyed in tests).
            let st = unsafe { BCryptSignHash(key as Handle, null(), digest.as_ptr(), 32, sig.as_mut_ptr(), 64, &mut got, 0) };
            assert_eq!(st, 0);
            sig
        };
        (public, sign)
    }
}

// What the dashboard shows, kept here so a download goes on while the dashboard is closed.

#[derive(Debug, Clone, PartialEq)]
pub enum State {
    Idle,
    Checking,
    /// The newest Crisp; the text says how its lists stand. The second text here and below is a doubt about the
    /// update file's date.
    UpToDate(String, Option<String>),
    Available(Manifest, Option<String>),
    /// The newest Crisp, with newer lists to fetch.
    ListsAvailable(Vec<ListManifest>, Option<String>),
    Downloading { got: u64, total: u64, what: String },
    Installed(String),
    /// The lists that were just put in place, and when they were made.
    ListsInstalled(Vec<(List, u64)>),
    Failed(String),
}

static STATE: std::sync::Mutex<State> = std::sync::Mutex::new(State::Idle);
/// Posted to the main window when the state changes.
pub const WM_UPDATE: u32 = crate::win32::WM_APP + 7;
/// Posted by the dashboard's Restart button to the main window.
pub const WM_RESTART: u32 = crate::win32::WM_APP + 8;

pub fn state() -> State {
    STATE.lock().map(|s| s.clone()).unwrap_or(State::Idle)
}

fn set(s: State, notify: usize) {
    if let Ok(mut g) = STATE.lock() {
        *g = s;
    }
    // SAFETY: posting to the main window, which lives until the process ends.
    unsafe { crate::win32::PostMessageW(notify as crate::win32::HWND, WM_UPDATE, 0, 0) };
}

/// The dashboard's update line and button label (None: no button) for a state.
/// `lists` says when the lists in use were made.
pub fn describe(s: &State, has_key: bool, installable: bool, lists: &[(List, Option<u64>)]) -> (String, Option<&'static str>) {
    let each: Vec<_> = lists.iter().map(|(l, made)| made.map_or(format!("no list of {}", l.what()), |m| format!("{} as of {}", l.what(), date(m)))).collect();
    let me = format!("Crisp {}, built {}. {}.", current_version(), date(built_unix()), capital(&each.join(", ")));
    if !has_key {
        return (format!("{me} This build has no update key, so it cannot check for updates."), None);
    }
    let newest = |doubt: &Option<String>| match doubt {
        None => format!("Crisp {} is the newest version.", current_version()),
        Some(d) => format!("Nothing newer than Crisp {} found, but {d}{}", current_version(), if d.ends_with('?') { "" } else { "." }),
    };
    match s {
        State::Idle => (format!("{me} Crisp checks only when you press the button (it asks github.com)."), Some("Check for updates")),
        State::Checking => (format!("{me} Asking github.com for the newest version..."), None),
        State::UpToDate(lists, doubt) => (format!("{} {lists}", newest(doubt)), Some("Check again")),
        State::ListsAvailable(m, doubt) => {
            let which = names(m.iter().map(|m| (m.list, format!("{}, {}", date(m.made), megabytes(m.size)))));
            let text = format!("{} Newer: {which}, signature checked.", newest(doubt));
            if installable { (text, Some("Download and install")) } else { (format!("{text} This copy runs from a build folder: use the scripts there instead."), Some("Check again")) }
        }
        State::Available(m, doubt) if installable => {
            let doubt = doubt.as_ref().map_or(String::new(), |d| format!(" But {d}{}", if d.ends_with('?') { "" } else { "." }));
            (format!("Crisp {} is available ({}, signature checked). You have {}.{doubt}", m.version, megabytes(m.size), current_version()), Some("Download and install"))
        }
        State::Available(m, _) => (format!("Crisp {} is available. This copy runs from a build folder: unpack the new zip instead.", m.version), Some("Check again")),
        State::Downloading { got, total, what } => (
            format!("Downloading {what}: {} of {}...", megabytes(*got), megabytes(*total)),
            None,
        ),
        State::Installed(v) => (format!("Crisp {v} is downloaded and checked. It goes in when you restart or close Crisp."), Some("Restart now")),
        State::ListsInstalled(l) => (format!("In place: {}. Crisp uses it after a restart.", names(l.iter().map(|&(l, made)| (l, date(made))))), Some("Restart now")),
        State::Failed(e) => (format!("Update failed: {e}"), Some("Try again")),
    }
}

/// "the list of revoked certificates (2026-12-20), the list of dangerous sites (2026-12-23) and the list of YouTube ads (2026-12-31)"
fn names(lists: impl Iterator<Item = (List, String)>) -> String {
    let all: Vec<_> = lists.map(|(l, note)| format!("the list of {} ({note})", l.what())).collect();
    match all.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
        _ => all.concat(),
    }
}

fn capital(s: &str) -> String {
    s.get(..1).map_or(String::new(), |c| c.to_uppercase() + &s[1..])
}

/// What the dashboard's button does in the current state.
pub fn press(notify: usize) {
    match state() {
        State::Available(m, _) => match app_dir() {
            Some(app) => {
                let (total, version) = (m.size, m.version.clone());
                let what = format!("Crisp {version}");
                set(State::Downloading { got: 0, total, what: what.clone() }, notify);
                std::thread::spawn(move || {
                    let mut last = 0u64;
                    let r = stage(&app, &m, |got| {
                        if got - last >= 1 << 20 || got == total {
                            last = got;
                            set(State::Downloading { got, total, what: what.clone() }, notify);
                        }
                    });
                    set(r.map_or_else(State::Failed, |_| State::Installed(version)), notify);
                });
            }
            None => start_check(notify),
        },
        State::ListsAvailable(lists, _) => match app_dir() {
            Some(app) => {
                let downloading = |m: &ListManifest, got| State::Downloading { got, total: m.size, what: format!("the list of {}", m.list.what()) };
                set(lists.first().map_or(State::Idle, |m| downloading(m, 0)), notify);
                std::thread::spawn(move || {
                    let r = lists.iter().try_for_each(|m| {
                        let mut last = 0u64;
                        install_list(&app, m, |got| {
                            if got - last >= 1 << 20 || got == m.size {
                                last = got;
                                set(downloading(m, got), notify);
                            }
                        })
                    });
                    set(r.map_or_else(State::Failed, |_| State::ListsInstalled(lists.iter().map(|m| (m.list, m.made)).collect())), notify);
                });
            }
            None => start_check(notify),
        },
        State::Installed(_) | State::ListsInstalled(_) => {
            // SAFETY: posting to the main window.
            unsafe { crate::win32::PostMessageW(notify as crate::win32::HWND, WM_RESTART, 0, 0) };
        }
        State::Checking | State::Downloading { .. } => {}
        State::Idle | State::UpToDate(..) | State::Failed(_) => start_check(notify),
    }
}

fn start_check(notify: usize) {
    let Some(src) = source() else { return };
    set(State::Checking, notify);
    std::thread::spawn(move || {
        let s = match check(&src) {
            Ok((Checked::UpToDate, doubt)) => {
                let (mut newer, mut same, mut said) = (Vec::new(), Vec::new(), String::new());
                for list in List::ALL {
                    let installed = list.installed();
                    match check_list(&src, list, installed) {
                        Ok((Some(m), _)) => newer.push(m),
                        Ok((None, doubt)) => {
                            same.push((list, date(installed.unwrap_or(0))));
                            said += &doubt.map_or(String::new(), |d| format!(" About the list of {}: {d}.", list.what()));
                        }
                        Err(e) => said += &format!(" The list of {} could not be checked: {e}.", list.what()),
                    }
                }
                if newer.is_empty() {
                    let up = if same.is_empty() { String::new() } else { format!("Nothing newer than {}.", names(same.into_iter())) };
                    State::UpToDate(format!("{up}{said}").trim_start().to_string(), doubt)
                } else {
                    State::ListsAvailable(newer, doubt)
                }
            }
            Ok((Checked::Available(m), doubt)) => State::Available(m, doubt),
            Err(e) => State::Failed(e),
        };
        set(s, notify);
    });
}

/// Starts the updated crisp.exe, which waits for this process to end before it opens the
/// profile.
pub fn restart(page: Option<&str>) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let old: Vec<String> = std::env::args().skip(1).collect();
    let mut args = restart_args(&old, page);
    args.splice(0..0, ["--after-pid".to_string(), std::process::id().to_string()]);
    let args: Vec<OsString> = args.into_iter().map(OsString::from).collect();
    run(&exe, &args, false).map(|_| ()).map_err(|e| format!("could not start the new version ({e})"))
}

/// Waits (up to 20 s) for the Crisp that started this one to end, so two browsers never share
/// the profile.
pub fn wait_for(pid: u32) {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> *mut c_void;
        fn WaitForSingleObject(h: *mut c_void, ms: u32) -> u32;
        fn CloseHandle(h: *mut c_void) -> i32;
    }
    const SYNCHRONIZE: u32 = 0x0010_0000;
    // SAFETY: plain handle calls; the handle is closed once.
    unsafe {
        let h = OpenProcess(SYNCHRONIZE, 0, pid);
        if !h.is_null() {
            WaitForSingleObject(h, 20_000);
            CloseHandle(h);
        }
    }
}

/// The status bar's reminder when this build is old (None while it is new).
pub fn age_note(built: u64, now: u64) -> Option<String> {
    let days = age_days(built, now);
    (built > 0 && days >= REMIND_AFTER_DAYS).then(|| format!("This Crisp is {days} days old: check for updates in the Privacy window"))
}

/// Arguments for the restarted browser: the same options, and the shown page instead of any
/// page given before.
pub fn restart_args(old: &[String], page: Option<&str>) -> Vec<String> {
    let mut out = Vec::new();
    let mut it = old.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--after-pid" => {
                it.next();
            }
            "--profile" | "--filters" | "--ram-cap" | "--revoked-list" | "--dangerous-sites" | "--known-sites" => {
                out.push(a.clone());
                if let Some(v) = it.next() {
                    out.push(v.clone());
                }
            }
            s if s.starts_with("--") => out.push(a.clone()),
            _ => {}
        }
    }
    if let Some(p) = page.filter(|p| !p.is_empty()) {
        out.push(p.to_string());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restart_keeps_options_and_reopens_the_page() {
        let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        assert_eq!(
            restart_args(&s(&["old.example", "--after-pid", "12", "--profile", r"C:\p", "--no-block", "--revoked-list", "r.bin", "--ram-cap", "600"]), Some("https://now.example/")),
            s(&["--profile", r"C:\p", "--no-block", "--revoked-list", "r.bin", "--ram-cap", "600", "https://now.example/"])
        );
        assert_eq!(restart_args(&s(&["x.example"]), None), Vec::<String>::new());
        assert_eq!(restart_args(&[], Some("")), Vec::<String>::new());
    }

    #[test]
    fn age_reminder() {
        let day = 86_400;
        assert_eq!(age_note(1_000 * day, 1_029 * day), None);
        assert_eq!(age_note(1_000 * day, 1_030 * day).unwrap(), "This Crisp is 30 days old: check for updates in the Privacy window");
        assert_eq!(age_note(0, 1_030 * day), None, "no build time recorded");
        assert_eq!(list_age_note(List::Dangerous, 1_000 * day, 1_029 * day), None);
        assert_eq!(list_age_note(List::YouTube, 1_000 * day, 1_400 * day), None);
        assert!(list_age_note(List::Revoked, 1_000 * day, 1_030 * day).unwrap().starts_with("The list of revoked certificates is 30 days old"));
    }

    #[test]
    fn dashboard_lines() {
        let m = parse_manifest(&manifest_text("99.0.0", "https://x.test/a.zip")).unwrap();
        assert!(describe(&State::Idle, false, true, &[]).0.ends_with("cannot check for updates."));
        assert_eq!(describe(&State::Idle, false, true, &[]).1, None);
        assert_eq!(describe(&State::Idle, true, true, &[]).1, Some("Check for updates"));
        assert_eq!(describe(&State::Available(m.clone(), None), true, true, &[]).1, Some("Download and install"));
        assert!(describe(&State::Available(m.clone(), None), true, false, &[]).0.contains("unpack the new zip"));
        let d = describe(&State::Downloading { got: 3_000_000, total: 25_508_596, what: "Crisp 99.0.0".into() }, true, true, &[]);
        assert_eq!((d.0.as_str(), d.1), ("Downloading Crisp 99.0.0: 3.0 MB of 25.5 MB...", None));
        assert_eq!(describe(&State::Installed("99.0.0".into()), true, true, &[]).1, Some("Restart now"));
        assert_eq!(describe(&State::Failed("x".into()), true, true, &[]).0, "Update failed: x");
        let me = current_version();
        assert_eq!(describe(&State::UpToDate("Lists.".into(), None), true, true, &[]).0, format!("Crisp {me} is the newest version. Lists."));
        let doubt = Some("the update file on offer has no date, so it may be an old one".to_string());
        assert_eq!(describe(&State::UpToDate("Lists.".into(), doubt.clone()), true, true, &[]).0, format!("Nothing newer than Crisp {me} found, but the update file on offer has no date, so it may be an old one. Lists."));
        assert!(describe(&State::Available(m, doubt), true, true, &[]).0.ends_with(" But the update file on offer has no date, so it may be an old one."));
        assert!(describe(&State::Idle, true, true, &[(List::Revoked, None), (List::Dangerous, None)]).0.contains("No list of revoked certificates, no list of dangerous sites."));
        let lists = [(List::Revoked, Some(1_797_379_200)), (List::Dangerous, Some(1_797_465_600))];
        assert!(describe(&State::Idle, true, true, &lists).0.contains("Revoked certificates as of 2026-12-16, dangerous sites as of 2026-12-17."));
        let l: Vec<_> = List::ALL.iter().map(|&l| parse_list_manifest(l, &list_text(l, 1_797_379_200)).unwrap()).collect();
        let d = describe(&State::ListsAvailable(l.clone(), None), true, true, &[]);
        assert!(d.0.ends_with("Newer: the list of revoked certificates (2026-12-16, 1.2 KB), the list of dangerous sites (2026-12-16, 1.2 KB) and the list of YouTube ads (2026-12-16, 1.2 KB), signature checked."), "{}", d.0);
        assert_eq!(d.1, Some("Download and install"));
        assert_eq!(describe(&State::ListsAvailable(l, None), true, false, &[]).1, Some("Check again"));
        let d = describe(&State::ListsInstalled(vec![(List::Dangerous, 1_797_379_200)]), true, true, &[]);
        assert_eq!((d.0.as_str(), d.1), ("In place: the list of dangerous sites (2026-12-16). Crisp uses it after a restart.", Some("Restart now")));
    }

    fn list_text(list: List, made: u64) -> String {
        format!("{} 1\nmade {made}\nurl https://x.test/list.bin\nsize 1234\nsha256 {}\n", list.name(), "ab".repeat(32))
    }

    #[test]
    fn list_file_reads_and_refuses() {
        let good = list_text(List::Revoked, 1_797_379_200);
        let m = parse_list_manifest(List::Revoked, &good).unwrap();
        assert!(parse_list_manifest(List::Dangerous, &good).is_err(), "one list does not stand in for another");
        assert_eq!((m.made, m.size, m.sha256), (1_797_379_200, 1234, [0xab; 32]));
        assert!(parse_list_manifest(List::Revoked, &manifest_text("9.0.0", "https://x.test/a.zip")).is_err(), "an update file is not a list file");
        assert!(parse_manifest(&good).is_err(), "nor the other way round");
        assert!(parse_list_manifest(List::Revoked, &good.replace("https://x.test", "http://x.test")).is_err());
        assert!(parse_list_manifest(List::Revoked, &good.replace("size 1234", "size 999999999999")).is_err());
        assert!(parse_list_manifest(List::Revoked, &good.replace("size 1234", "size 0")).is_err());
        assert!(parse_list_manifest(List::Revoked, &good.replace("made 1797379200", "made soon")).is_err());
        assert!(parse_list_manifest(List::Revoked, &good.replace("sha256 ab", "sha256 x")).is_err());
    }

    #[test]
    fn an_update_never_brings_an_older_list() {
        let d = temp("lists");
        let (app, new) = (d.join("app"), d.join("new"));
        fs::create_dir_all(&app).unwrap();
        fs::create_dir_all(&new).unwrap();
        for list in List::ALL {
            let made = |dir: &Path| list.made(&dir.join(list.file())).unwrap();
            let put = |dir: &Path, at| {
                let data = match list {
                    List::Revoked => crate::revoked::empty_list(at, 1),
                    List::Dangerous => crate::sites::test_list(true, &["evil.test"], at),
                    List::YouTube => crate::youtube::test_list(at, &["adSlots"]),
                };
                fs::write(dir.join(list.file()), data).unwrap();
            };
            put(&app, 200);
            put(&new, 100);
            keep_newer_lists(&app, &new);
            assert_eq!(made(&new), 200, "the renewed list replaces the zip's older one");
            put(&new, 300);
            keep_newer_lists(&app, &new);
            assert_eq!(made(&new), 300, "a newer list in the zip stays");
        }
        fs::remove_dir_all(&d).unwrap();
    }

    fn manifest_text(version: &str, url: &str) -> String {
        format!("crisp-update 1\nversion {version}\nurl {url}\nsize 1234\nsha256 {}\nfolder crisp-{version}-win64\n", "ab".repeat(32))
    }

    #[test]
    fn versions_compare_in_order() {
        assert!(parse_version("0.10.0") > parse_version("0.9.9"));
        assert!(parse_version("1.0.0") > parse_version("0.99.99"));
        assert_eq!(parse_version("0.8.0-beta"), Some((0, 8, 0)));
        assert_eq!(parse_version("0.8"), None);
        assert_eq!(parse_version("0.8.0.1"), None);
        assert_eq!(parse_version("a.b.c"), None);
        assert!(parse_version(current_version()).is_some());
    }

    #[test]
    fn dates_and_age() {
        assert_eq!(date(0), "1970-01-01");
        assert_eq!(date(1_797_379_200), "2026-12-16");
        assert_eq!(date(951_782_400), "2000-02-29");
        assert_eq!(age_days(1_000_000, 1_000_000 + 31 * 86_400 + 5), 31);
        assert_eq!(age_days(10, 5), 0);
        assert!(built_unix() > 1_700_000_000, "build.rs sets the build time");
    }

    #[test]
    fn old_signed_files_are_noticed() {
        let day = 86_400;
        let (seen, now) = (1_000 * day, 1_010 * day);
        let f = |dated, seen, built, now| freshness("update", dated, seen, built, now);
        assert_eq!(f(Some(1_005 * day), seen, 900 * day, now), Ok((1_005 * day, None)), "newer than the last one");
        assert_eq!(f(Some(seen), seen, 0, now), Ok((seen, None)), "the same one again");
        assert!(f(Some(seen - 1), seen, 0, now).unwrap_err().contains("already seen one from"), "one second older is refused");
        assert!(f(None, seen, 0, now).unwrap_err().contains("has no date"), "no date, after one that had one");
        let (keep, note) = f(None, 0, 0, now).unwrap();
        assert!(keep == 0 && note.unwrap().contains("has no date"));
        assert_eq!(f(Some(981 * day), 0, 0, now).unwrap().1, None, "29 days");
        assert!(f(Some(980 * day), 0, 0, now).unwrap().1.unwrap().contains("30 days old"));
        assert!(f(Some(1_001 * day), 0, 1_002 * day, now).unwrap().1.unwrap().contains("older than this Crisp"));
        let (keep, note) = f(Some(1_012 * day), seen, 0, now).unwrap();
        assert!(keep == seen && note.unwrap().contains("in the future"), "never remembered, or no later file would be taken");
        assert_eq!(f(Some(now + day), seen, 0, now), Ok((now + day, None)), "a clock may be a little off");
    }

    #[test]
    fn manifest_reads_and_refuses() {
        let m = parse_manifest(&manifest_text("0.9.0", "https://github.com/crisptech/crisp-browser/releases/download/v0.9.0/crisp-0.9.0-win64.zip")).unwrap();
        assert_eq!((m.version.as_str(), m.size, m.folder.as_str()), ("0.9.0", 1234, "crisp-0.9.0-win64"));
        assert_eq!(m.sha256, [0xab; 32]);
        assert_eq!(m.signed, None, "the files before 0.23.4 have no date");
        let dated = manifest_text("0.9.0", "https://x.test/a.zip") + "signed 1797379200\n";
        assert_eq!(parse_manifest(&dated).unwrap().signed, Some(1_797_379_200));
        assert!(parse_manifest(&dated.replace("signed 17", "signed x")).is_err());
        assert!(parse_manifest("hello\nversion 1.0.0").is_err());
        assert!(parse_manifest(&manifest_text("0.9.0", "http://example.com/x.zip")).is_err(), "plain http to the internet");
        assert!(parse_manifest(&manifest_text("nine", "https://x.test/a.zip")).is_err());
        assert!(parse_manifest(&manifest_text("0.9.0", "https://x.test/a.zip").replace("folder crisp-0.9.0-win64", "folder ../evil")).is_err());
        assert!(parse_manifest(&manifest_text("0.9.0", "https://x.test/a.zip").replace("size 1234", "size 0")).is_err());
        assert!(parse_manifest(&manifest_text("0.9.0", "https://x.test/a.zip").replace(&"ab".repeat(32), "abc")).is_err());
    }

    #[test]
    fn urls() {
        assert_eq!(parse_url("https://github.com/a/b"), Some(Url { secure: true, host: "github.com".into(), port: 443, path: "/a/b".into() }));
        assert_eq!(parse_url("https://h.test:8443/x").unwrap().port, 8443);
        assert_eq!(parse_url("http://127.0.0.1:5000/u.txt"), Some(Url { secure: false, host: "127.0.0.1".into(), port: 5000, path: "/u.txt".into() }));
        assert_eq!(parse_url("http://example.com/u.txt"), None);
        assert_eq!(parse_url("http://127.0.0.1.evil.test/u.txt"), None);
        assert_eq!(parse_url("https://user@host/x"), None);
        assert_eq!(parse_url("ftp://host/x"), None);
        assert_eq!(parse_url("https://host/a b"), None);
    }

    #[test]
    fn zip_entries_must_stay_in_their_folder() {
        let f = "crisp-0.9.0-win64";
        for ok in ["crisp-0.9.0-win64/", "crisp-0.9.0-win64/crisp.exe", "crisp-0.9.0-win64/WebKit.resources/icons/a.png"] {
            assert!(safe_entry(ok, f), "{ok}");
        }
        for bad in ["crisp.exe", "other/crisp.exe", "crisp-0.9.0-win64/../x", "crisp-0.9.0-win64/a/../../x", "crisp-0.9.0-win64\\x", "crisp-0.9.0-win64/C:/x", "crisp-0.9.0-win64x/a", "/crisp-0.9.0-win64/a", "crisp-0.9.0-win64//a"] {
            assert!(!safe_entry(bad, f), "{bad}");
        }
    }

    #[test]
    fn arguments_are_quoted_for_windows() {
        assert_eq!(quote_arg("plain"), "plain");
        assert_eq!(quote_arg(""), r#""""#);
        assert_eq!(quote_arg(r"C:\Program Files\Crisp\"), r#""C:\Program Files\Crisp\\""#);
        assert_eq!(quote_arg(r#"say "hi""#), r#""say \"hi\"""#);
        assert_eq!(quote_arg(r"a\b c"), r#""a\b c""#);
        assert_eq!(quote_arg(r"C:\no\spaces"), r"C:\no\spaces");
    }

    /// Talks to github.com, so it only runs when asked: `cargo test -p crisp-shell -- --ignored`.
    #[test]
    #[ignore]
    fn github_over_https() {
        // The published release's update file, checked with the key built into this exe (from
        // 0.9.0 on): up to date, or a newer signed version.
        let key = EMBEDDED_KEY.lines().map(str::trim).find(|l| !l.is_empty() && !l.starts_with('#')).and_then(from_hex::<64>);
        if let Some(key) = key {
            let src = Source { manifest: MANIFEST_URL.into(), signature: SIGNATURE_URL.into(), key };
            match check(&src).unwrap().0 {
                Checked::UpToDate => {}
                Checked::Available(m) => assert!(parse_version(&m.version) > parse_version(current_version()), "{}", m.version),
            }
            // Another key refuses the same files.
            let other = Source { key: crypto::test_key().0, ..src };
            assert!(check(&other).is_err());
        }
        // The tag's source archive redirects to codeload.github.com; more than 64 KB arrives.
        let e = fetch("https://github.com/crisptech/crisp-browser/archive/refs/tags/v0.8.0.zip", MAX_SMALL).unwrap_err();
        assert!(e.contains("larger than announced"), "{e}");
    }

    #[test]
    fn programs_run_with_their_arguments() {
        let cmd = Path::new(r"C:\Windows\System32\cmd.exe");
        assert_eq!(run(cmd, &["/c".into(), "exit 7".into()], true).unwrap(), 7);
        // tar.exe (what the updater runs) with paths that need quoting: pack and unpack.
        let tar = Path::new(r"C:\Windows\System32\tar.exe");
        let d = temp("run");
        let (src, out) = (d.join("from here"), d.join(r"to there\"));
        fs::create_dir_all(&src).unwrap();
        fs::create_dir_all(&out).unwrap();
        fs::write(src.join("a b.txt"), "hi").unwrap();
        let archive = d.join("x y.zip");
        assert_eq!(run(tar, &["-acf".into(), archive.clone().into(), "-C".into(), src.into(), "a b.txt".into()], true).unwrap(), 0);
        assert_eq!(run(tar, &["-xf".into(), archive.into(), "-C".into(), out.clone().into()], true).unwrap(), 0);
        assert_eq!(fs::read_to_string(out.join("a b.txt")).unwrap(), "hi");
        assert!(run(&d.join("missing.exe"), &[], true).is_err());
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn zip_directory_is_read() {
        let d = temp("zipnames");
        let z = d.join("t.zip");
        // Two stored entries written by hand: local headers, central directory, end record.
        let names = ["crisp-1.0.0-win64/crisp.exe", "crisp-1.0.0-win64/../x"];
        let (mut body, mut cd) = (Vec::new(), Vec::new());
        for n in names {
            let off = body.len() as u32;
            body.extend_from_slice(&[0x50, 0x4b, 0x03, 0x04]);
            body.extend_from_slice(&[0; 22]);
            body.extend_from_slice(&(n.len() as u16).to_le_bytes());
            body.extend_from_slice(&[0, 0]);
            body.extend_from_slice(n.as_bytes());
            cd.extend_from_slice(&[0x50, 0x4b, 0x01, 0x02]);
            cd.extend_from_slice(&[0; 24]);
            cd.extend_from_slice(&(n.len() as u16).to_le_bytes());
            cd.extend_from_slice(&[0; 12]);
            cd.extend_from_slice(&off.to_le_bytes());
            cd.extend_from_slice(n.as_bytes());
        }
        let cd_off = body.len() as u32;
        body.extend_from_slice(&cd);
        body.extend_from_slice(&[0x50, 0x4b, 0x05, 0x06, 0, 0, 0, 0, 2, 0, 2, 0]);
        body.extend_from_slice(&(cd.len() as u32).to_le_bytes());
        body.extend_from_slice(&cd_off.to_le_bytes());
        body.extend_from_slice(&[0, 0]);
        fs::write(&z, &body).unwrap();
        assert_eq!(zip_names(&z).unwrap(), names);
        fs::write(&z, &body[..body.len() - 10]).unwrap();
        assert!(zip_names(&z).is_err(), "cut short");
        fs::write(&z, b"not a zip").unwrap();
        assert!(zip_names(&z).is_err());
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn real_zip_names_match_tar() {
        // The release zip in dist\, when there is one: our reader and Windows' tar.exe agree.
        let dist = Path::new(env!("CARGO_MANIFEST_DIR")).join(r"..\..\dist");
        let Some(zip) = fs::read_dir(&dist).ok().and_then(|r| r.flatten().map(|e| e.path()).find(|p| p.extension().is_some_and(|x| x == "zip"))) else {
            return;
        };
        let ours = zip_names(&zip).unwrap();
        let tar = std::process::Command::new(r"C:\Windows\System32\tar.exe").arg("-tf").arg(&zip).output().unwrap();
        let theirs: Vec<String> = String::from_utf8_lossy(&tar.stdout).lines().map(str::to_string).collect();
        assert_eq!(ours, theirs);
        assert!(ours.len() > 100);
    }

    #[test]
    fn user_filter_lists_stay() {
        let p = |s: &str| PathBuf::from(s);
        let current = [p("crisp.exe"), p(r"filters\easylist.txt"), p(r"filters\mine.txt"), p(r".old\x.dll"), p(r".update\z.zip"), p(r"WebKit.resources\q.js")];
        let incoming = [p("crisp.exe"), p(r"filters\easylist.txt")];
        assert_eq!(moves_out(&current, &incoming), [p("crisp.exe"), p(r"filters\easylist.txt"), p(r"WebKit.resources\q.js")]);
    }

    #[test]
    fn signatures_are_checked() {
        let (public, sign) = crypto::test_key();
        let text = manifest_text("9.0.0", "https://x.test/a.zip");
        let sig = sign(text.as_bytes());
        assert!(crypto::verify(&public, text.as_bytes(), &sig).unwrap());
        let mut changed = text.clone().into_bytes();
        changed[20] ^= 1;
        assert!(!crypto::verify(&public, &changed, &sig).unwrap(), "changed file");
        let mut bad_sig = sig;
        bad_sig[5] ^= 1;
        assert!(!crypto::verify(&public, text.as_bytes(), &bad_sig).unwrap(), "changed signature");
        let (other, _) = crypto::test_key();
        assert!(!crypto::verify(&other, text.as_bytes(), &sig).unwrap(), "another key");
        assert!(!crypto::verify(&[7u8; 64], text.as_bytes(), &sig).unwrap(), "not a curve point");
    }

    #[test]
    fn sha256_known_answer() {
        assert_eq!(hex(&crypto::sha256(b"abc").unwrap()), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        let mut h = crypto::Sha256::new().unwrap();
        h.update(b"a").unwrap();
        h.update(b"bc").unwrap();
        assert_eq!(h.finish().unwrap(), crypto::sha256(b"abc").unwrap());
    }

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("crisp-update-test-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn swap_moves_old_out_and_new_in() {
        let d = temp("swap");
        let (app, new) = (d.join("app"), d.join("new"));
        for (dir, files) in [(&app, &["crisp.exe", "old-only.dll", r"filters\easylist.txt", r"filters\mine.txt"][..]), (&new, &["crisp.exe", "new-only.dll", r"filters\easylist.txt"][..])] {
            for f in files {
                let p = dir.join(f);
                fs::create_dir_all(p.parent().unwrap()).unwrap();
                fs::write(&p, format!("{} {f}", dir.file_name().unwrap().to_string_lossy())).unwrap();
            }
        }
        swap(&app, &new).unwrap();
        assert_eq!(fs::read_to_string(app.join("crisp.exe")).unwrap(), "new crisp.exe");
        assert_eq!(fs::read_to_string(app.join(r"filters\easylist.txt")).unwrap(), r"new filters\easylist.txt");
        assert_eq!(fs::read_to_string(app.join(r"filters\mine.txt")).unwrap(), r"app filters\mine.txt", "user list kept");
        assert!(app.join("new-only.dll").is_file() && !app.join("old-only.dll").exists());
        assert_eq!(fs::read_to_string(app.join(r".old\crisp.exe")).unwrap(), "app crisp.exe");
        clean_up(&app);
        assert!(!app.join(".old").exists());
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn a_prepared_update_goes_in_once() {
        let d = temp("staged");
        let app = d.join("app");
        let new = app.join(r".update\new\crisp-9.0.0-win64");
        fs::create_dir_all(&new).unwrap();
        fs::write(app.join("crisp.exe"), "old").unwrap();
        fs::write(new.join("crisp.exe"), "new").unwrap();
        assert_eq!(apply_staged(&app), Ok(false), "nothing ready yet");
        assert_eq!(fs::read_to_string(app.join("crisp.exe")).unwrap(), "old");
        fs::write(app.join(r".update\ready"), "crisp-9.0.0-win64").unwrap();
        assert_eq!(apply_staged(&app), Ok(true));
        assert_eq!(fs::read_to_string(app.join("crisp.exe")).unwrap(), "new");
        assert_eq!(apply_staged(&app), Ok(false), "only once");
        fs::write(app.join(r".update\ready"), r"..\..\elsewhere").unwrap();
        assert!(apply_staged(&app).is_err(), "a damaged marker is refused");
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn swap_undoes_everything_when_a_move_fails() {
        let d = temp("rollback");
        let (app, new) = (d.join("app"), d.join("new"));
        fs::create_dir_all(&app).unwrap();
        fs::create_dir_all(new.join("sub")).unwrap();
        fs::write(app.join("crisp.exe"), "old").unwrap();
        fs::write(app.join("a.dll"), "old a").unwrap();
        fs::write(new.join("crisp.exe"), "new").unwrap();
        fs::write(new.join(r"sub\b.dll"), "new b").unwrap();
        // A new file held open without delete sharing cannot be moved, so the last move fails.
        let held = {
            use std::os::windows::fs::OpenOptionsExt;
            fs::OpenOptions::new().read(true).share_mode(0).open(new.join(r"sub\b.dll")).unwrap()
        };
        let e = swap(&app, &new).unwrap_err();
        drop(held);
        assert!(e.contains("old version is back"), "{e}");
        assert_eq!(fs::read_to_string(app.join("crisp.exe")).unwrap(), "old");
        assert_eq!(fs::read_to_string(app.join("a.dll")).unwrap(), "old a");
        assert_eq!(fs::read_to_string(new.join("crisp.exe")).unwrap(), "new");
        fs::remove_dir_all(&d).unwrap();
    }
}
