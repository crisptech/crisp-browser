//! Two lists of sites, looked up on this PC so nobody is told where the user goes (made by
//! scripts\site-lists.py, which describes the format):
//!
//! - `crisp-dangerous.bin`: sites known for phishing, malware and scams. Crisp warns before it opens one.
//! - `crisp-known.bin`: the million sites most others link to. New phishing sites are on no list yet, but
//!   they are not on this one either, so a site that asks for a password and is missing here gets a note.
//!
//! The lists stay on the disk: a lookup reads a few dozen bytes for each part of the host name.

use std::fs::File;
use std::io;
use std::os::windows::fs::FileExt;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

pub const DANGEROUS_FILE: &str = "crisp-dangerous.bin";
pub const KNOWN_FILE: &str = "crisp-known.bin";
/// Sites the user said they know, in the profile's private folder: one host on each line.
const MINE_FILE: &str = "known-sites.txt";
/// Sites where the user turned ad blocking off, kept in the same way.
const ADS_FILE: &str = "ads-allowed.txt";

const HEAD: u64 = 40;
const STARTS: u64 = 65_537;
const BASE: u64 = HEAD + 4 * STARTS;

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Dangerous = 1,
    Known = 2,
}

struct List {
    file: File,
    made: u64,
    /// Bytes kept of each hash after the two that choose its place.
    keep: usize,
}

impl List {
    /// None if the file is not a complete list of this kind.
    fn open(path: &Path, kind: Kind) -> Option<List> {
        let file = File::open(path).ok()?;
        let mut head = [0u8; HEAD as usize];
        read(&file, &mut head, 0).ok()?;
        let u32_at = |i: usize| u32::from_le_bytes([head[i], head[i + 1], head[i + 2], head[i + 3]]);
        let u64_at = |i: usize| u64::from(u32_at(i)) | u64::from(u32_at(i + 4)) << 32;
        let (made, count, keep) = (u64_at(16), u64_at(24), u32_at(32));
        let right = &head[..8] == b"CRISPSIT" && u32_at(8) == 1 && u32_at(12) == kind as u32 && (4..=30).contains(&keep) && count <= u64::from(u32::MAX);
        (right && file.metadata().ok()?.len() == BASE + count * u64::from(keep)).then_some(List { file, made, keep: keep as usize })
    }

    fn has(&self, name: &str) -> bool {
        self.find(name).unwrap_or(false)
    }

    fn find(&self, name: &str) -> Option<bool> {
        let hash = crate::update::crypto::sha256(name.as_bytes()).ok()?;
        let mut at = [0u8; 8];
        read(&self.file, &mut at, HEAD + 4 * u64::from(u16::from_be_bytes([hash[0], hash[1]]))).ok()?;
        let (from, to) = (u32::from_le_bytes([at[0], at[1], at[2], at[3]]), u32::from_le_bytes([at[4], at[5], at[6], at[7]]));
        // About 15 names share a place; a damaged file must not make this read much.
        let names = to.checked_sub(from).filter(|&n| n < 10_000)? as usize;
        let mut part = vec![0u8; names * self.keep];
        read(&self.file, &mut part, BASE + u64::from(from) * self.keep as u64).ok()?;
        Some(part.chunks_exact(self.keep).any(|h| *h == hash[2..2 + self.keep]))
    }
}

/// Reads all of `buf` at `offset`.
fn read(file: &File, mut buf: &mut [u8], mut offset: u64) -> io::Result<()> {
    while !buf.is_empty() {
        let n = file.seek_read(buf, offset)?;
        if n == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        buf = &mut buf[n..];
        offset += n as u64;
    }
    Ok(())
}

static DANGEROUS: OnceLock<Option<List>> = OnceLock::new();
static KNOWN: OnceLock<Option<List>> = OnceLock::new();

/// Picks the lists for this run: the files named, or those next to crisp.exe. Called once.
pub fn use_lists(dangerous: Option<PathBuf>, known: Option<PathBuf>) -> Result<(), String> {
    let folder = std::env::current_exe().ok().and_then(|e| Some(e.parent()?.to_path_buf()));
    for (cell, chosen, name, kind) in [(&DANGEROUS, dangerous, DANGEROUS_FILE, Kind::Dangerous), (&KNOWN, known, KNOWN_FILE, Kind::Known)] {
        let list = match chosen {
            Some(p) => Some(List::open(&p, kind).ok_or_else(|| format!("{} is not a list of sites this Crisp can read.", p.display()))?),
            // A damaged file of our own must not keep the browser from starting; the dashboard says so.
            None => folder.as_ref().and_then(|f| List::open(&f.join(name), kind)),
        };
        let _ = cell.set(list);
    }
    Ok(())
}

/// When the list of dangerous sites in use was made.
pub fn dangerous_made() -> Option<u64> {
    DANGEROUS.get()?.as_ref().map(|l| l.made)
}

/// The same for a file.
pub fn made(path: &Path) -> Option<u64> {
    List::open(path, Kind::Dangerous).map(|l| l.made)
}

/// The host, then each domain above it, down to two labels.
fn parents(host: &str) -> impl Iterator<Item = &str> {
    std::iter::successors(Some(host), |h| h.split_once('.').map(|(_, up)| up)).filter(|h| h.contains('.'))
}

/// The host of a web address, in lower case and without its port.
fn host(url: &str) -> Option<String> {
    let web = ["http://", "https://"].iter().any(|s| url.get(..s.len()).is_some_and(|u| u.eq_ignore_ascii_case(s)));
    web.then(|| crisp_block::host_of(url)).filter(|h| !h.is_empty())
}

/// The name on the list of dangerous sites that covers this address.
pub fn dangerous(url: &str) -> Option<String> {
    listed(DANGEROUS.get()?.as_ref()?, &host(url)?)
}

fn listed(list: &List, host: &str) -> Option<String> {
    parents(host).find(|p| list.has(p)).map(str::to_string)
}

/// The host of an address when it is not among the well-known sites, nor on this PC or the home network.
pub fn stranger(url: &str) -> Option<String> {
    let list = KNOWN.get()?.as_ref()?;
    host(url).filter(|h| !is_local(h) && !well_known(list, h))
}

/// Names such as "*.github.io" in the list mark hosts under which anyone can get a site: one there is known
/// only by its own name.
fn well_known(list: &List, host: &str) -> bool {
    for p in parents(host) {
        if p != host && host.strip_suffix(p) != Some("www.") && list.has(&format!("*.{p}")) {
            return false;
        }
        if list.has(p) {
            return true;
        }
    }
    false
}

fn is_local(host: &str) -> bool {
    if let Some(v6) = host.strip_prefix('[').and_then(|h| h.strip_suffix(']')) {
        return v6.parse::<std::net::Ipv6Addr>().is_ok_and(|a| a.is_loopback() || a.is_unique_local() || a.is_unicast_link_local());
    }
    if let Ok(v4) = host.parse::<std::net::Ipv4Addr>() {
        return v4.is_loopback() || v4.is_private() || v4.is_link_local();
    }
    !host.contains('.') || [".localhost", ".local", ".lan", ".internal", ".home.arpa"].iter().any(|s| host.ends_with(s))
}

/// The site an address belongs to, all its hosts together: "example.com" for "https://www.example.com/a".
pub fn site(url: &str) -> Option<String> {
    host(url).map(|h| crisp_block::registrable_domain(&h).to_string())
}

/// The sites where ads are allowed.
pub fn ads_allowed(profile: &Path) -> Vec<String> {
    std::fs::read_to_string(crate::store::dir(profile).join(ADS_FILE)).map(|t| t.lines().map(str::to_string).collect()).unwrap_or_default()
}

pub fn allow_ads(profile: &Path, site: &str, allow: bool) -> io::Result<()> {
    keep(&crate::store::dir(profile).join(ADS_FILE), site, allow)
}

fn mine(profile: &Path) -> PathBuf {
    crate::store::dir(profile).join(MINE_FILE)
}

/// Whether the user said before that they know this host.
pub fn is_mine(profile: &Path, host: &str) -> bool {
    std::fs::read_to_string(mine(profile)).is_ok_and(|t| t.lines().any(|l| l == host))
}

pub fn add_mine(profile: &Path, host: &str) -> io::Result<()> {
    keep(&mine(profile), host, true)
}

/// Adds a line to a file of names, or takes it out.
fn keep(path: &Path, name: &str, listed: bool) -> io::Result<()> {
    let mut text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
        // One that cannot be read now is not written over.
        Err(e) => return Err(e),
    };
    if text.lines().any(|l| l == name) == listed {
        return Ok(());
    }
    if listed {
        text.push_str(name);
        text.push('\n');
    } else {
        text = text.lines().filter(|l| *l != name).map(|l| format!("{l}\n")).collect();
    }
    crate::store::write(path, text.as_bytes())
}

/// A small list as scripts\site-lists.py writes it, for the tests.
#[cfg(test)]
pub fn test_list(dangerous: bool, names: &[&str], made: u64) -> Vec<u8> {
    let keep = if dangerous { 4 } else { 6 };
    let mut hashes: Vec<_> = names.iter().map(|n| crate::update::crypto::sha256(n.as_bytes()).unwrap()).collect();
    hashes.sort();
    let mut out = b"CRISPSIT".to_vec();
    for v in [1, if dangerous { 1u32 } else { 2 }] {
        out.extend(v.to_le_bytes());
    }
    out.extend(made.to_le_bytes());
    out.extend((hashes.len() as u64).to_le_bytes());
    out.extend((keep as u32).to_le_bytes());
    out.extend(0u32.to_le_bytes());
    for start in 0..STARTS {
        let before = hashes.iter().filter(|h| u64::from(u16::from_be_bytes([h[0], h[1]])) < start).count();
        out.extend((before as u32).to_le_bytes());
    }
    hashes.iter().for_each(|h| out.extend(&h[2..2 + keep]));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("crisp-sites-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn a_listed_site_covers_its_subdomains_only() {
        let d = temp("bad");
        let p = d.join(DANGEROUS_FILE);
        std::fs::write(&p, test_list(true, &["evil.test", "bad.shop.test"], 7)).unwrap();
        let l = List::open(&p, Kind::Dangerous).unwrap();
        let on = |h: &str| listed(&l, h);
        assert_eq!(on("evil.test").as_deref(), Some("evil.test"));
        assert_eq!(on("login.www.evil.test").as_deref(), Some("evil.test"));
        assert_eq!(on("x.bad.shop.test").as_deref(), Some("bad.shop.test"));
        for fine in ["shop.test", "good.shop.test", "notevil.test", "evil.test.example", "test", ""] {
            assert_eq!(on(fine), None, "{fine}");
        }
        assert_eq!(made(&p), Some(7));
        assert!(List::open(&p, Kind::Known).is_none(), "the wrong kind of list");
        drop(l);
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn shared_hosts_do_not_vouch_for_their_users() {
        let d = temp("known");
        let p = d.join(KNOWN_FILE);
        std::fs::write(&p, test_list(false, &["bank.test", "pages.test", "*.pages.test", "famous.pages.test"], 1)).unwrap();
        let l = List::open(&p, Kind::Known).unwrap();
        for known in ["bank.test", "www.bank.test", "login.bank.test", "pages.test", "www.pages.test", "famous.pages.test", "a.famous.pages.test"] {
            assert!(well_known(&l, known), "{known}");
        }
        for not in ["bank-login.test", "anyone.pages.test", "bank.test.pages.test", "www.anyone.pages.test"] {
            assert!(!well_known(&l, not), "{not}");
        }
        drop(l);
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn damaged_lists_are_refused() {
        let d = temp("damaged");
        let p = d.join("list");
        let good = test_list(true, &["evil.test"], 1);
        let opens = |data: &[u8]| {
            std::fs::write(&p, data).unwrap();
            List::open(&p, Kind::Dangerous).is_some()
        };
        assert!(opens(&good));
        assert!(!opens(&good[..good.len() - 1]), "cut short");
        assert!(!opens(&[&good[..], &[0]].concat()), "something added");
        assert!(!opens(&good[..20]));
        assert!(!opens(b""));
        let with = |at: usize, v: u8| {
            let mut b = good.clone();
            b[at] = v;
            b
        };
        assert!(!opens(&with(8, 2)), "a later format");
        assert!(!opens(&with(32, 0)), "no bytes kept");
        // Starts that point outside the file: nothing is found and nothing breaks.
        let mut wild = good.clone();
        wild[HEAD as usize..BASE as usize].fill(0xff);
        std::fs::write(&p, &wild).unwrap();
        assert!(!List::open(&p, Kind::Dangerous).unwrap().has("evil.test"));
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn hosts_and_the_home_network() {
        assert_eq!(host("HTTPS://User@WWW.Example.COM.:8443/a?b#c").as_deref(), Some("www.example.com"));
        for none in ["about:blank", "file:///C:/x.html", "data:text/html,x", "https://", ""] {
            assert_eq!(host(none), None, "{none}");
        }
        for local in ["localhost", "a.localhost", "router", "nas.local", "127.0.0.1", "192.168.1.1", "10.0.0.8", "172.16.4.4", "[::1]", "[fe80::1]", "[fd00::2]"] {
            assert!(is_local(local), "{local}");
        }
        for far in ["example.com", "8.8.8.8", "172.32.0.1", "[2001:db8::1]", "local.example"] {
            assert!(!is_local(far), "{far}");
        }
    }

    #[test]
    fn sites_the_user_knows_are_kept() {
        let d = temp("mine");
        std::fs::create_dir_all(crate::store::dir(&d)).unwrap();
        assert!(!is_mine(&d, "club.test"));
        add_mine(&d, "club.test").unwrap();
        add_mine(&d, "club.test").unwrap();
        add_mine(&d, "other.test").unwrap();
        assert!(is_mine(&d, "club.test") && is_mine(&d, "other.test") && !is_mine(&d, "test"));
        assert_eq!(std::fs::read_to_string(mine(&d)).unwrap(), "club.test\nother.test\n");
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn sites_with_ads_are_kept_and_taken_out() {
        let d = temp("ads");
        std::fs::create_dir_all(crate::store::dir(&d)).unwrap();
        assert!(ads_allowed(&d).is_empty());
        for s in ["news.test", "shop.test", "news.test"] {
            allow_ads(&d, s, true).unwrap();
        }
        assert_eq!(ads_allowed(&d), ["news.test", "shop.test"]);
        allow_ads(&d, "news.test", false).unwrap();
        allow_ads(&d, "never.test", false).unwrap();
        assert_eq!(ads_allowed(&d), ["shop.test"]);
        for (url, s) in [("https://www.News.test/a?b", Some("news.test")), ("http://a.b.co.uk:8080/", Some("b.co.uk")), ("http://127.0.0.1:81/", Some("127.0.0.1")), ("file:///C:/a.html", None), ("", None)] {
            assert_eq!(site(url).as_deref(), s, "{url}");
        }
        std::fs::remove_dir_all(&d).unwrap();
    }

    /// Needs the real lists: `cargo test --release -p crisp-shell real_lists -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn real_lists() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../third_party/sites");
        let l = List::open(&dir.join(DANGEROUS_FILE), Kind::Dangerous).unwrap();
        let text = std::fs::read_to_string(dir.join("hagezi-tif.txt")).unwrap();
        let names: Vec<_> = text.lines().filter(|l| !l.is_empty() && !l.starts_with('#')).map(str::to_ascii_lowercase).collect();
        let missed = names.iter().step_by(10).filter(|n| listed(&l, &format!("www.{n}")).is_none()).count();
        let known = List::open(&dir.join(KNOWN_FILE), Kind::Known).unwrap();
        let start = std::time::Instant::now();
        let mut found = 0;
        for i in 0..20_000 {
            let h = format!("www.shop{i}.example{}.invalid", i * 7);
            found += usize::from(listed(&l, &h).is_some()) + usize::from(well_known(&known, &h));
        }
        println!("{} names, every 10th looked up: {missed} missed. 20,000 made-up hosts: {found} found, {:.1} us for both lists", names.len(), start.elapsed().as_secs_f64() * 50.0);
        assert_eq!((missed, found), (0, 0));
    }
}
