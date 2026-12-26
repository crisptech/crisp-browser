//! Saved passwords. One file in the profile's private folder, encrypted by Windows for this user, so
//! it is useless on another PC or account. Inside it every password is encrypted once more on its
//! own and only opened when it is filled in or shown, so listing the logins does not put all
//! passwords into memory. Neither stops a program that runs as the user: it can ask Windows too.
//! Before Crisp shows one, Windows asks who is there (verify.rs).

use crate::csv::Entry;
use crate::store::{self, wipe};
use crate::win32::system_function;
use std::collections::HashMap;
use std::fs::File;
use std::io;
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const FILE: &str = "passwords.bin";
const LOCK: &str = "passwords.lock";
const HEADER: &str = "crisp passwords 1";
/// In bytes. More than any site takes; a page must not be able to fill the disk.
const MAX_USER: usize = 500;
const MAX_PASSWORD: usize = 2_000;
const MAX_LOGINS: usize = 10_000;

/// Text that is wiped when it is dropped, as far as this process can: Windows and WebKit keep
/// copies of their own while they handle it.
pub struct Secret(String);

impl Secret {
    pub fn new(s: String) -> Self {
        Secret(s)
    }

    pub fn text(&self) -> &str {
        &self.0
    }

    /// Adds text. Leaves no copy behind as long as the room it was made with is enough.
    pub fn push(&mut self, s: &str) {
        debug_assert!(self.0.capacity() - self.0.len() >= s.len());
        self.0.push_str(s);
    }
}

impl Drop for Secret {
    fn drop(&mut self) {
        wipe(unsafe { self.0.as_mut_vec() });
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Login {
    /// As `site` gives it.
    pub site: String,
    pub user: String,
    /// Encrypted by Windows, never plain.
    sealed: Vec<u8>,
    /// When the password was saved last, in seconds since 1970.
    pub changed: u64,
}

impl Login {
    /// The password, or None when Windows will not open it for this user.
    pub fn password(&self) -> Option<Secret> {
        let mut plain = store::unseal(&self.sealed)?;
        let text = std::str::from_utf8(&plain).ok().map(|t| Secret(t.to_string()));
        wipe(&mut plain);
        text
    }

    /// More than the password has.
    pub fn sealed_len(&self) -> usize {
        self.sealed.len()
    }
}

/// The site a password belongs to: scheme, host and port of an address, exactly. None for pages that
/// get no passwords, which is everything not encrypted on its way, except servers on this PC.
pub fn site(url: &str) -> Option<String> {
    let (scheme, rest) = url.split_once("://")?;
    let scheme = scheme.to_ascii_lowercase();
    // A backslash ends the host for WebKit but not here: no such address is trusted.
    if rest.contains('\\') {
        return None;
    }
    let host = rest.split(['/', '?', '#']).next()?.rsplit('@').next()?.to_ascii_lowercase();
    let port = host.rsplit_once(':').filter(|(h, p)| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()) && (!h.contains(':') || h.ends_with(']')));
    let (name, port) = port.map_or((host.as_str(), None), |(h, p)| (h, Some(p)));
    let here = matches!(name, "localhost" | "127.0.0.1" | "[::1]");
    if name.is_empty() || name.contains(|c: char| c.is_whitespace() || c.is_control()) || !(scheme == "https" || scheme == "http" && here) {
        return None;
    }
    let port = port.filter(|&p| p != if scheme == "https" { "443" } else { "80" });
    Some(match port {
        Some(p) => format!("{scheme}://{name}:{p}"),
        None => format!("{scheme}://{name}"),
    })
}

/// The site as people read it.
pub fn shown(site: &str) -> &str {
    site.strip_prefix("https://").unwrap_or(site)
}

pub fn fits(user: &str, password: &str) -> bool {
    let plain = |s: &str| !s.contains(char::is_control);
    user.len() <= MAX_USER && plain(user) && !password.is_empty() && password.len() <= MAX_PASSWORD && plain(password)
}

#[derive(Default, Debug, Clone, PartialEq)]
struct Content {
    logins: Vec<Login>,
    /// Sites the user never wants to be asked about.
    never: Vec<String>,
}

/// How the logins of a file compare with the saved ones, or what an import did with them.
#[derive(Default, Debug, Clone, Copy, PartialEq)]
pub struct Compared {
    pub new: usize,
    /// Saved already, with the same password.
    pub same: usize,
    /// Saved already, with another password.
    pub different: usize,
}

impl Content {
    /// Where each site and user name is.
    fn places(&self) -> HashMap<(&str, &str), usize> {
        self.logins.iter().enumerate().map(|(i, l)| ((l.site.as_str(), l.user.as_str()), i)).collect()
    }

    /// For each entry, the login it belongs to and whether the passwords are the same.
    fn compare(&self, entries: &[Entry]) -> Vec<Option<(usize, bool)>> {
        let places = self.places();
        let same = |i: usize, e: &Entry| self.logins[i].password().is_some_and(|p| p.text() == e.password.text());
        entries.iter().map(|e| places.get(&(e.site.as_str(), e.user.as_str())).map(|&i| (i, same(i, e)))).collect()
    }
}

fn count(found: &[Option<(usize, bool)>]) -> Compared {
    let n = |what: fn(&Option<(usize, bool)>) -> bool| found.iter().filter(|f| what(f)).count();
    Compared { new: n(|f| f.is_none()), same: n(|f| matches!(f, Some((_, true)))), different: n(|f| matches!(f, Some((_, false)))) }
}

pub struct Passwords {
    dir: PathBuf,
    content: Content,
}

/// Held while the file is read and written, so two Crisp windows cannot undo each other's changes.
/// Windows lets go of it when the process ends, whatever way it ends.
struct Lock(#[allow(dead_code)] File);

const BUSY: &str = "Another Crisp window is using the saved passwords. Please try again.";
const CLOSED: &str = "Windows cannot open the saved passwords at the moment. They were left as they are. Restarting the PC may help.";

impl Passwords {
    pub fn new(folder: &Path) -> Self {
        Passwords { dir: folder.to_path_buf(), content: Content::default() }
    }

    pub fn logins(&self) -> &[Login] {
        &self.content.logins
    }

    pub fn never(&self) -> &[String] {
        &self.content.never
    }

    /// The logins for a site, the one saved last first.
    pub fn for_site(&self, site: &str) -> Vec<&Login> {
        let mut found: Vec<&Login> = self.content.logins.iter().filter(|l| l.site == site).collect();
        found.sort_by_key(|l| std::cmp::Reverse(l.changed));
        found
    }

    fn lock(&self) -> Result<Lock, String> {
        let path = self.dir.join(LOCK);
        for _ in 0..40 {
            // Share mode 0: nobody else can open it meanwhile.
            match File::options().write(true).create(true).truncate(false).share_mode(0).open(&path) {
                Ok(f) => return Ok(Lock(f)),
                Err(e) if e.raw_os_error() == Some(32) => std::thread::sleep(Duration::from_millis(25)),
                Err(e) => return Err(format!("The saved passwords cannot be used: {e}")),
            }
        }
        Err(BUSY.to_string())
    }

    fn read(&self) -> Result<Content, String> {
        let path = self.dir.join(FILE);
        let data = match std::fs::read(&path) {
            Ok(d) => d,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Content::default()),
            Err(e) => return Err(format!("The saved passwords could not be read: {e}")),
        };
        if let Some(mut plain) = store::unseal(&data) {
            let c = std::str::from_utf8(&plain).ok().and_then(parse);
            wipe(&mut plain);
            return c.ok_or_else(|| "The saved passwords were written by a newer version of Crisp. This one cannot use them and left them as they are.".to_string());
        }
        // Either this file belongs to another PC or account, or Windows' encryption is not working
        // right now. Only the first is a reason to start over, and even then nothing is deleted.
        if store::seal(&data).and_then(|s| store::unseal(&s)).as_ref() != Some(&data) {
            return Err(CLOSED.to_string());
        }
        let aside = (1..1000).map(|n| self.dir.join(format!("passwords-not-readable-{n}.bin"))).find(|p| !p.exists());
        let aside = aside.ok_or_else(|| CLOSED.to_string())?;
        std::fs::rename(&path, &aside).map_err(|e| format!("The saved passwords could not be read or set aside: {e}"))?;
        Err(format!(
            "The saved passwords were made on another PC or Windows account, or the file is damaged. Crisp kept it as {} and starts a new, empty one.",
            aside.file_name().unwrap_or_default().to_string_lossy()
        ))
    }

    /// Takes over what another Crisp window saved.
    pub fn refresh(&mut self) -> Result<(), String> {
        let _lock = self.lock()?;
        match self.read() {
            Ok(c) => self.content = c,
            Err(e) => {
                // What was read before still holds, unless the file was set aside.
                if !self.dir.join(FILE).exists() {
                    self.content = Content::default();
                }
                return Err(e);
            }
        }
        Ok(())
    }

    /// Reads the file, changes it and writes it, all under the lock. On an error the file is as it was.
    fn change<R>(&mut self, f: impl FnOnce(&mut Content) -> Result<R, String>) -> Result<R, String> {
        let _lock = self.lock()?;
        let mut new = self.read()?;
        let r = f(&mut new)?;
        let mut plain = render(&new).into_bytes();
        let sealed = store::seal(&plain);
        wipe(&mut plain);
        let sealed = sealed.ok_or_else(|| CLOSED.to_string())?;
        // Never replace good passwords with something that cannot be read back.
        if store::unseal(&sealed).as_deref().and_then(|p| std::str::from_utf8(p).ok()).and_then(parse).as_ref() != Some(&new) {
            return Err(CLOSED.to_string());
        }
        store::write(&self.dir.join(FILE), &sealed).map_err(|e| format!("The password could not be saved: {e}"))?;
        self.content = new;
        Ok(r)
    }

    /// Saves a login. One that is there gets the new password only with `replace`; without it the
    /// answer is false and nothing changes.
    pub fn save(&mut self, site: &str, user: &str, password: &Secret, replace: bool, now: u64) -> Result<bool, String> {
        if password.text().is_empty() {
            return Err("The password is empty. Nothing was changed.".to_string());
        }
        if self::site(site).as_deref() != Some(site) || !fits(user, password.text()) {
            return Err("Crisp cannot save this password: it is too long or has characters that cannot be typed.".to_string());
        }
        let sealed = store::seal(password.text().as_bytes()).ok_or_else(|| CLOSED.to_string())?;
        self.change(|c| {
            let there = |l: &Login| l.site == site && l.user == user;
            if !replace && c.logins.iter().any(there) {
                return Ok(false);
            }
            c.logins.retain(|l| !there(l));
            if c.logins.len() >= MAX_LOGINS {
                return Err(format!("Crisp keeps at most {MAX_LOGINS} passwords."));
            }
            c.logins.push(Login { site: site.to_string(), user: user.to_string(), sealed, changed: now });
            Ok(true)
        })
    }

    /// How the logins of a file compare with the saved ones.
    pub fn compare(&self, entries: &[Entry]) -> Compared {
        count(&self.content.compare(entries))
    }

    /// Saves the logins of a file, all of them or none. Those that are there with another password
    /// get the file's only with `replace`.
    pub fn import(&mut self, entries: &[Entry], replace: bool, now: u64) -> Result<Compared, String> {
        if entries.iter().any(|e| site(&e.site).as_deref() != Some(&e.site) || !fits(&e.user, e.password.text())) {
            return Err("Crisp cannot save one of these passwords. Nothing was imported.".to_string());
        }
        // Before the lock, because it takes a while and another window may want to save something.
        let sealed: Option<Vec<Vec<u8>>> = entries.iter().map(|e| store::seal(e.password.text().as_bytes())).collect();
        let sealed = sealed.ok_or_else(|| CLOSED.to_string())?;
        self.change(|c| {
            let found = c.compare(entries);
            for ((e, sealed), at) in entries.iter().zip(sealed).zip(&found) {
                match *at {
                    None => c.logins.push(Login { site: e.site.clone(), user: e.user.clone(), sealed, changed: e.changed.unwrap_or(now).min(now) }),
                    Some((i, false)) if replace => (c.logins[i].sealed, c.logins[i].changed) = (sealed, now),
                    Some(_) => {}
                }
            }
            if c.logins.len() > MAX_LOGINS {
                return Err(format!("Crisp keeps at most {MAX_LOGINS} passwords, and with these there would be {}. Nothing was imported.", c.logins.len()));
            }
            Ok(count(&found))
        })
    }

    pub fn delete(&mut self, gone: &[(String, String)], allow_again: &[String]) -> Result<(), String> {
        self.change(|c| {
            c.logins.retain(|l| !gone.iter().any(|(s, u)| *s == l.site && *u == l.user));
            c.never.retain(|s| !allow_again.contains(s));
            Ok(())
        })
    }

    /// The user does not want to save passwords of this site.
    pub fn never_ask(&mut self, site: &str) -> Result<(), String> {
        self.change(|c| {
            if !c.never.iter().any(|s| s == site) {
                c.never.push(site.to_string());
            }
            Ok(())
        })
    }
}

fn render(c: &Content) -> String {
    let mut out = format!("{HEADER}\n");
    for l in &c.logins {
        let hex: String = l.sealed.iter().map(|b| format!("{b:02x}")).collect();
        out.push_str(&format!("login\t{}\t{}\t{}\t{hex}\n", l.site, l.user, l.changed));
    }
    for s in &c.never {
        out.push_str(&format!("never\t{s}\n"));
    }
    // A file that was cut short has no end.
    out.push_str("end\n");
    out
}

/// None unless every line is understood: a file from a newer Crisp must not lose what is in it.
fn parse(text: &str) -> Option<Content> {
    let mut lines = text.strip_suffix("end\n")?.lines();
    if lines.next()? != HEADER {
        return None;
    }
    let mut c = Content::default();
    for line in lines {
        match line.split('\t').collect::<Vec<_>>()[..] {
            ["login", site, user, changed, hex] => c.logins.push(Login { site: site.to_string(), user: user.to_string(), sealed: from_hex(hex)?, changed: changed.parse().ok()? }),
            ["never", site] => c.never.push(site.to_string()),
            _ => return None,
        }
    }
    Some(c)
}

fn from_hex(s: &str) -> Option<Vec<u8>> {
    if !s.len().is_multiple_of(2) || !s.is_ascii() {
        return None;
    }
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).ok()).collect()
}

/// Asks Windows to leave this process out of crash reports' memory dumps, which could hold a password.
pub fn keep_out_of_crash_reports() {
    const NO_HEAP: u32 = 1;
    let Some(f) = system_function("kernel32.dll", "WerSetFlags\0") else { return };
    // SAFETY: documented signature: HRESULT WerSetFlags(DWORD).
    unsafe {
        let f: unsafe extern "system" fn(u32) -> i32 = std::mem::transmute(f);
        f(NO_HEAP);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("crisp-passwords-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn secret(s: &str) -> Secret {
        Secret::new(s.to_string())
    }

    fn open(p: &Passwords, site: &str, user: &str) -> Option<String> {
        p.logins().iter().find(|l| l.site == site && l.user == user)?.password().map(|s| s.text().to_string())
    }

    #[test]
    fn a_site_is_scheme_host_and_port() {
        let s = |u| site(u);
        assert_eq!(s("https://Example.com/login?a=b#c").as_deref(), Some("https://example.com"));
        assert_eq!(s("https://example.com:443/").as_deref(), Some("https://example.com"));
        assert_eq!(s("https://example.com:8443/").as_deref(), Some("https://example.com:8443"));
        assert_eq!(s("https://bank.com@evil.com/").as_deref(), Some("https://evil.com"));
        assert_eq!(s("https://evil.com/https://bank.com").as_deref(), Some("https://evil.com"));
        assert_eq!(s("https://evil.com?@bank.com").as_deref(), Some("https://evil.com"));
        assert_eq!(s("https://evil.com#@bank.com").as_deref(), Some("https://evil.com"));
        assert_eq!(s("https://evil.com\\@bank.com"), None);
        assert_eq!(s("http://127.0.0.1:12000/x").as_deref(), Some("http://127.0.0.1:12000"));
        assert_eq!(s("http://localhost/").as_deref(), Some("http://localhost"));
        assert_eq!(s("http://[::1]:81/").as_deref(), Some("http://[::1]:81"));
        assert_eq!(s("https://[2001:db8::1]/").as_deref(), Some("https://[2001:db8::1]"));
        for no in ["http://example.com/", "http://localhost.evil.com/", "http://127.0.0.1.evil.com/", "file:///C:/a.html", "about:blank", "data:text/html,x", "https:///x", "", "ftp://a.b/"] {
            assert_eq!(s(no), None, "{no}");
        }
    }

    #[test]
    fn saved_changed_and_deleted() {
        let d = folder("life");
        let (a, b) = ("https://a.example", "https://b.example");
        let mut p = Passwords::new(&d);
        p.refresh().unwrap();
        p.save(a, "ann", &secret("first päss\u{1F511}"), true, 10).unwrap();
        p.save(a, "bob", &secret("bobs"), true, 20).unwrap();
        p.save(b, "ann", &secret("other site"), true, 30).unwrap();
        p.save(a, "ann", &secret("second"), true, 40).unwrap();
        p.never_ask("https://c.example").unwrap();
        p.never_ask("https://c.example").unwrap();
        let mut q = Passwords::new(&d);
        q.refresh().unwrap();
        assert_eq!(q.logins().len(), 3);
        assert_eq!(q.never(), ["https://c.example"]);
        assert_eq!(open(&q, a, "ann").as_deref(), Some("second"));
        assert_eq!(open(&q, b, "ann").as_deref(), Some("other site"));
        assert_eq!(q.for_site(a).iter().map(|l| l.user.as_str()).collect::<Vec<_>>(), ["ann", "bob"]);
        assert!(q.for_site("https://sub.a.example").is_empty() && q.for_site("http://a.example").is_empty());
        // Saved by another window since: not replaced without being told to.
        assert_eq!(p.save(b, "ann", &secret("lost"), false, 50), Ok(false));
        assert_eq!(open(&p, b, "ann").as_deref(), Some("other site"));
        q.delete(&[(a.to_string(), "ann".to_string())], &["https://c.example".to_string()]).unwrap();
        p.refresh().unwrap();
        assert_eq!((p.logins().len(), p.never().len()), (2, 0));
        assert_eq!(open(&p, a, "ann"), None);
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn nothing_readable_on_disk_or_in_the_list() {
        let d = folder("disk");
        let mut p = Passwords::new(&d);
        p.save("https://a.example", "ann-user", &secret("hunter2-secret"), true, 1).unwrap();
        for f in std::fs::read_dir(&d).unwrap() {
            let data = std::fs::read(f.unwrap().path()).unwrap();
            for text in ["a.example", "ann-user", "hunter2-secret"] {
                let wide: Vec<u8> = text.encode_utf16().flat_map(u16::to_le_bytes).collect();
                assert!(!data.windows(text.len()).any(|w| w == text.as_bytes()) && !data.windows(wide.len()).any(|w| w == wide), "{text}");
            }
        }
        assert!(!render(&p.content).contains("hunter2-secret"));
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn two_windows_do_not_undo_each_other() {
        let d = folder("two");
        let threads: Vec<_> = (0..4)
            .map(|t| {
                let d = d.clone();
                std::thread::spawn(move || {
                    let mut p = Passwords::new(&d);
                    for i in 0..5 {
                        while let Err(e) = p.save("https://a.example", &format!("user {t} {i}"), &secret("x"), true, 1) {
                            assert_eq!(e, BUSY);
                        }
                    }
                })
            })
            .collect();
        threads.into_iter().for_each(|t| t.join().unwrap());
        let mut p = Passwords::new(&d);
        p.refresh().unwrap();
        assert_eq!(p.logins().len(), 20);
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn a_file_that_cannot_be_read_is_kept() {
        let d = folder("broken");
        let mut p = Passwords::new(&d);
        p.save("https://a.example", "ann", &secret("one"), true, 1).unwrap();
        let mut data = std::fs::read(d.join(FILE)).unwrap();
        let at = data.len() / 2;
        data[at] ^= 1;
        std::fs::write(d.join(FILE), &data).unwrap();
        let e = p.save("https://a.example", "bob", &secret("two"), true, 2).unwrap_err();
        assert!(e.contains("passwords-not-readable-1.bin"), "{e}");
        assert_eq!(std::fs::read(d.join("passwords-not-readable-1.bin")).unwrap(), data);
        p.save("https://a.example", "bob", &secret("two"), true, 3).unwrap();
        assert_eq!(p.logins().len(), 1);
        // A file from a newer Crisp stays where it is, and what is known stays known.
        let newer = store::seal(format!("{HEADER}\npasskey\tx\nend\n").as_bytes()).unwrap();
        std::fs::write(d.join(FILE), &newer).unwrap();
        assert!(p.refresh().unwrap_err().contains("newer version"));
        assert!(p.save("https://a.example", "cat", &secret("three"), true, 4).is_err());
        assert_eq!(std::fs::read(d.join(FILE)).unwrap(), newer);
        assert_eq!(p.logins().len(), 1);
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn a_failed_write_changes_nothing() {
        let d = folder("write");
        let mut p = Passwords::new(&d);
        p.save("https://a.example", "ann", &secret("one"), true, 1).unwrap();
        let before = std::fs::read(d.join(FILE)).unwrap();
        // The temporary file's name is taken by a folder, so it cannot be written.
        std::fs::create_dir(d.join(format!("{FILE}.new"))).unwrap();
        assert!(p.save("https://a.example", "ann", &secret("two"), true, 2).is_err());
        assert_eq!(std::fs::read(d.join(FILE)).unwrap(), before);
        assert_eq!(open(&p, "https://a.example", "ann").as_deref(), Some("one"));
        std::fs::remove_dir_all(&d).unwrap();
    }

    fn entry(site: &str, user: &str, password: &str) -> Entry {
        Entry { site: site.to_string(), user: user.to_string(), password: secret(password), changed: None }
    }

    #[test]
    fn imports_all_or_nothing() {
        let d = folder("import");
        let (a, b) = ("https://a.example", "https://b.example");
        let mut p = Passwords::new(&d);
        p.save(a, "ann", &secret("mine"), true, 10).unwrap();
        p.save(a, "bob", &secret("bobs"), true, 20).unwrap();
        let file = [entry(a, "ann", "theirs"), entry(a, "bob", "bobs"), entry(b, "ann", "new"), Entry { changed: Some(5), ..entry(b, "cat", "cats") }, Entry { changed: Some(9_999), ..entry(b, "dan", "dans") }];
        let expected = Compared { new: 3, same: 1, different: 1 };
        assert_eq!(p.compare(&file), expected);
        assert_eq!(p.logins().len(), 2, "comparing changes nothing");
        assert_eq!(p.import(&file, false, 100), Ok(expected));
        assert_eq!((open(&p, a, "ann").as_deref(), open(&p, b, "ann").as_deref()), (Some("mine"), Some("new")));
        assert_eq!(p.logins().iter().map(|l| l.changed).collect::<Vec<_>>(), [10, 20, 100, 5, 100], "a date in the future counts as today");
        assert_eq!(p.import(&file, true, 200), Ok(Compared { new: 0, same: 4, different: 1 }));
        assert_eq!((open(&p, a, "ann").as_deref(), p.logins().len()), (Some("theirs"), 5));
        // One that cannot be saved, or too many: the file stays as it was.
        let before = std::fs::read(d.join(FILE)).unwrap();
        assert!(p.import(&[entry(b, "eve", "x"), entry("http://b.example", "eve", "x")], true, 300).is_err());
        let many: Vec<Entry> = (0..MAX_LOGINS - 4).map(|i| entry(b, &format!("user {i}"), "x")).collect();
        assert!(p.import(&many, true, 300).unwrap_err().contains("there would be 10001"));
        assert_eq!((std::fs::read(d.join(FILE)).unwrap(), p.logins().len()), (before, 5));
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn exported_and_imported_again() {
        let (d, e) = (folder("export"), folder("export-again"));
        let mut p = Passwords::new(&d);
        for (i, (user, password)) in [("ann", "plain"), ("", "no name"), ("a,b", "q\"uote\"\""), ("\u{FC}ser \u{1F511}", " spaces "), ("\"", "=1+1,'x")].into_iter().enumerate() {
            p.save(&format!("https://site{i}.example"), user, &secret(password), true, 7).unwrap();
        }
        p.save("http://127.0.0.1:81", "here", &secret("x"), true, 7).unwrap();
        let text = crate::csv::render(p.logins()).unwrap();
        assert!(text.text().starts_with("name,url,username,password,note\r\nsite0.example,https://site0.example/,ann,plain,\r\n"));
        let found = crate::csv::read(text.text().as_bytes()).unwrap();
        let mut q = Passwords::new(&e);
        assert_eq!(q.import(&found.entries, false, 8), Ok(Compared { new: 6, same: 0, different: 0 }));
        for l in p.logins() {
            assert_eq!(open(&q, &l.site, &l.user), open(&p, &l.site, &l.user), "{}", l.site);
        }
        std::fs::remove_dir_all(&d).unwrap();
        std::fs::remove_dir_all(&e).unwrap();
    }

    /// Prints how long a file with as many logins as Crisp keeps takes.
    #[test]
    fn a_large_file_is_imported_quickly() {
        let d = folder("large");
        let text: String = std::iter::once("name,url,username,password,note\r\n".to_string()).chain((0..MAX_LOGINS).map(|i| format!("s,https://site{i}.example/login,user{i}@mail.example,\"pass,{i}\",\r\n"))).collect();
        let t = std::time::Instant::now();
        let found = crate::csv::read(text.as_bytes()).unwrap();
        let read = t.elapsed();
        let mut p = Passwords::new(&d);
        assert_eq!(p.import(&found.entries, false, 1).unwrap().new, MAX_LOGINS);
        let all = t.elapsed();
        let out = crate::csv::render(p.logins()).unwrap();
        println!("{MAX_LOGINS} logins: file read in {read:?}, imported in {all:?}, exported in {:?}; {} bytes", t.elapsed() - all, std::fs::metadata(d.join(FILE)).unwrap().len());
        assert_eq!(crate::csv::read(out.text().as_bytes()).unwrap().entries.len(), MAX_LOGINS);
        assert!(all < Duration::from_secs(30));
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn crash_reports_leave_memory_out() {
        keep_out_of_crash_reports();
        let get = system_function("kernel32.dll", "WerGetFlags\0").unwrap();
        let mut flags = 0u32;
        // SAFETY: documented signature: HRESULT WerGetFlags(HANDLE, PDWORD); -1 is this process.
        let r = unsafe {
            let get: unsafe extern "system" fn(isize, *mut u32) -> i32 = std::mem::transmute(get);
            get(-1, &mut flags)
        };
        assert_eq!((r, flags & 1), (0, 1));
    }

    #[test]
    fn odd_input_is_refused() {
        let d = folder("odd");
        let mut p = Passwords::new(&d);
        for (site, user, password) in [
            ("http://a.example", "ann", "x"),
            ("https://a.example/", "ann", "x"),
            ("https://a.example", "an\tn", "x"),
            ("https://a.example", "ann", ""),
            ("https://a.example", "ann", "a\nb"),
            ("https://a.example", "ann", &"x".repeat(MAX_PASSWORD + 1)),
            ("https://a.example", &"u".repeat(MAX_USER + 1), "x"),
        ] {
            assert!(p.save(site, user, &secret(password), true, 1).is_err(), "{site} {user:.10} {password:.10}");
        }
        assert!(!d.join(FILE).exists());
        std::fs::remove_dir_all(&d).unwrap();
    }
}
