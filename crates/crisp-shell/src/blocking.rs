//! Ad and tracker blocking: filter lists go through crisp-block into two WebKit content rule
//! lists, one for requests and one that hides what is left on the page. WebKit compiles them once and
//! keeps them in the profile.
//!
//! The compiled lists are reused while the list files and the crisp-block version are
//! unchanged, so a normal start only looks it up instead of parsing and compiling again.

use crisp_block::Engine;
use std::path::{Path, PathBuf};

/// Identifiers of the compiled rule lists in WebKit's store: requests, then hiding.
pub const RULE_LIST_IDS: [&str; 2] = ["crisp-block", "crisp-hide"];
/// File in the store folder that records which lists the compiled rule list came from.
const STAMP_FILE: &str = "crisp-block.stamp";

/// Default filter lists: every `*.txt` in the `filters` folder next to crisp.exe, by name.
pub fn default_lists() -> Vec<PathBuf> {
    let Some(dir) = std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.join("filters"))) else {
        return Vec::new();
    };
    lists_in(&dir)
}

fn lists_in(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir)
        .map(|rd| {
            rd.filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("txt")))
                .collect()
        })
        .unwrap_or_default();
    v.sort();
    v
}

/// Filter list contents. Unreadable files are skipped.
pub fn read_lists(paths: &[PathBuf]) -> Vec<String> {
    paths.iter().filter_map(|p| std::fs::read(p).ok()).map(|b| String::from_utf8_lossy(&b).into_owned()).collect()
}

/// FNV-1a over the crisp-block version and every list, so a change to either recompiles.
pub fn fingerprint(lists: &[String]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut eat = |bytes: &[u8]| {
        for b in bytes {
            h ^= *b as u64;
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
        // Separator so ("ab","c") and ("a","bc") differ.
        h ^= 0xff;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    };
    eat(env!("CARGO_PKG_VERSION").as_bytes());
    for l in lists {
        eat(l.as_bytes());
    }
    h
}

/// What went into the compiled rule lists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Built {
    pub fingerprint: u64,
    /// Network rules exported to WebKit.
    pub rules: usize,
    /// Network rules WebKit cannot express.
    pub skipped: usize,
    /// Element hiding rules exported, and those WebKit cannot express.
    pub hiding: usize,
    pub hiding_skipped: usize,
}

impl Built {
    /// Which of the two lists have rules. WebKit gets no empty one.
    pub fn parts(&self) -> [bool; 2] {
        [self.rules > 0, self.hiding > 0]
    }
}

/// Parses the lists and exports them as WebKit content rule lists (JSON), in the order of RULE_LIST_IDS.
pub fn build(lists: &[String]) -> ([String; 2], Built) {
    let mut engine = Engine::new();
    for l in lists {
        engine.add_list(l);
    }
    let (requests, r) = engine.to_webkit_json_with_stats();
    let (hiding, h) = engine.to_webkit_hiding_json();
    let built = Built { fingerprint: fingerprint(lists), rules: r.exported, skipped: r.skipped, hiding: h.exported, hiding_skipped: h.skipped };
    ([requests, hiding], built)
}

/// The stamp saved next to the compiled rule lists, if it matches `fingerprint`.
pub fn read_stamp(store_dir: &Path, fingerprint: u64) -> Option<Built> {
    let text = std::fs::read_to_string(store_dir.join(STAMP_FILE)).ok()?;
    let mut it = text.split_whitespace();
    let fp = u64::from_str_radix(it.next()?, 16).ok()?;
    // Up to 0.27.0 there were two numbers and one list: that one is made again.
    let mut next = || it.next()?.parse().ok();
    let b = Built { fingerprint: fp, rules: next()?, skipped: next()?, hiding: next()?, hiding_skipped: next()? };
    (fp == fingerprint).then_some(b)
}

pub fn write_stamp(store_dir: &Path, b: &Built) {
    let _ = std::fs::create_dir_all(store_dir);
    let _ = std::fs::write(store_dir.join(STAMP_FILE), format!("{:016x} {} {} {} {}\n", b.fingerprint, b.rules, b.skipped, b.hiding, b.hiding_skipped));
}

/// Short text for the status bar. `works` says which of the two lists WebKit took.
pub fn summary(b: &Built, works: [bool; 2]) -> String {
    match works {
        [true, true] => format!("Blocking {} rules, hiding {}", group(b.rules), group(b.hiding)),
        [true, false] if b.hiding > 0 => format!("Blocking {} rules, hiding failed to start", group(b.rules)),
        [true, false] => format!("Blocking {} rules", group(b.rules)),
        [false, true] if b.rules == 0 => format!("Hiding {} rules", group(b.hiding)),
        _ => "Ad blocking failed to start".to_string(),
    }
}

fn group(n: usize) -> String {
    let s = n.to_string();
    let mut o = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            o.push(',');
        }
        o.push(c);
    }
    o
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("crisp-shell-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn fingerprint_changes_with_lists() {
        let a = fingerprint(&["||ads.example^".into()]);
        assert_eq!(a, fingerprint(&["||ads.example^".into()]));
        assert_ne!(a, fingerprint(&["||ads.example.org^".into()]));
        assert_ne!(fingerprint(&["ab".into(), "c".into()]), fingerprint(&["a".into(), "bc".into()]));
    }

    #[test]
    fn builds_rule_list_json() {
        let (json, b) = build(&["||ads.example^\n/banner.png\n@@||ads.example/ok.js\n! comment".into()]);
        assert_eq!(b.rules, 3);
        assert_eq!(b.skipped, 0);
        assert!(json[0].starts_with('[') && json[0].ends_with(']'));
        assert!(json[0].contains("\"block\"") && json[0].contains("ignore-previous-rules"));
        assert_eq!((json[1].as_str(), b.parts()), ("[]", [true, false]));
    }

    #[test]
    fn hiding_has_a_list_of_its_own() {
        let (json, b) = build(&["||ads.example^\n##.ad\nx.com##.promo\nx.com,~y.x.com##.odd".into()]);
        assert_eq!((b.rules, b.hiding, b.hiding_skipped), (1, 2, 1));
        assert!(!json[0].contains("css-display-none") && json[1].contains("css-display-none") && !json[1].contains("\"block\""));
        assert_eq!(b.parts(), [true, true]);
    }

    #[test]
    fn stamp_round_trip_and_mismatch() {
        let d = temp("stamp");
        let b = Built { fingerprint: 0x1234_abcd, rules: 51_000, skipped: 7, hiding: 24_000, hiding_skipped: 2 };
        assert_eq!(read_stamp(&d, b.fingerprint), None);
        write_stamp(&d, &b);
        assert_eq!(read_stamp(&d, b.fingerprint), Some(b));
        assert_eq!(read_stamp(&d, 1), None);
        // As 0.27.0 wrote it.
        std::fs::write(d.join(STAMP_FILE), "000000001234abcd 51000 7\n").unwrap();
        assert_eq!(read_stamp(&d, b.fingerprint), None);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn finds_txt_lists_sorted() {
        let d = temp("lists");
        for f in ["b.txt", "a.TXT", "notes.md"] {
            std::fs::write(d.join(f), "x").unwrap();
        }
        let names: Vec<String> = lists_in(&d).iter().map(|p| p.file_name().unwrap().to_string_lossy().into_owned()).collect();
        assert_eq!(names, ["a.TXT", "b.txt"]);
        assert!(lists_in(&d.join("missing")).is_empty());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn summary_groups_thousands() {
        let b = Built { fingerprint: 0, rules: 51_234, skipped: 0, hiding: 24_000, hiding_skipped: 0 };
        assert_eq!(summary(&b, [true, true]), "Blocking 51,234 rules, hiding 24,000");
        assert_eq!(summary(&b, [true, false]), "Blocking 51,234 rules, hiding failed to start");
        assert_eq!(summary(&Built { hiding: 0, ..b }, [true, false]), "Blocking 51,234 rules");
        assert_eq!(summary(&Built { rules: 0, ..b }, [false, true]), "Hiding 24,000 rules");
        assert_eq!(summary(&b, [false, true]), "Ad blocking failed to start");
        assert_eq!(group(999), "999");
        assert_eq!(group(1_000_000), "1,000,000");
    }
}
