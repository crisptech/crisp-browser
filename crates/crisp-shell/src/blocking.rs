//! Ad and tracker blocking: filter lists go through crisp-block into one WebKit content rule
//! list, which WebKit compiles once and keeps in the profile.
//!
//! The compiled list is reused while the list files and the crisp-block version are
//! unchanged, so a normal start only looks it up instead of parsing and compiling again.

use crisp_block::Engine;
use std::path::{Path, PathBuf};

/// Identifier of the compiled rule list in WebKit's store.
pub const RULE_LIST_ID: &str = "crisp-block";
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

/// What went into a compiled rule list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Built {
    pub fingerprint: u64,
    /// Network rules exported to WebKit.
    pub rules: usize,
    /// Network rules WebKit cannot express.
    pub skipped: usize,
}

/// Parses the lists and exports their network rules as WebKit content rule list JSON.
pub fn build(lists: &[String]) -> (String, Built) {
    let mut engine = Engine::new();
    for l in lists {
        engine.add_list(l);
    }
    let (json, st) = engine.to_webkit_json_with_stats();
    (json, Built { fingerprint: fingerprint(lists), rules: st.exported, skipped: st.skipped })
}

/// The stamp saved next to the compiled rule list, if it matches `fingerprint`.
pub fn read_stamp(store_dir: &Path, fingerprint: u64) -> Option<Built> {
    let text = std::fs::read_to_string(store_dir.join(STAMP_FILE)).ok()?;
    let mut it = text.split_whitespace();
    let fp = u64::from_str_radix(it.next()?, 16).ok()?;
    let rules = it.next()?.parse().ok()?;
    let skipped = it.next()?.parse().ok()?;
    (fp == fingerprint).then_some(Built { fingerprint: fp, rules, skipped })
}

pub fn write_stamp(store_dir: &Path, b: &Built) {
    let _ = std::fs::create_dir_all(store_dir);
    let _ = std::fs::write(store_dir.join(STAMP_FILE), format!("{:016x} {} {}\n", b.fingerprint, b.rules, b.skipped));
}

/// Short text for the status bar.
pub fn summary(b: &Built) -> String {
    format!("Blocking {} rules", group(b.rules))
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
        assert!(json.starts_with('[') && json.ends_with(']'));
        assert!(json.contains("\"block\"") && json.contains("ignore-previous-rules"));
    }

    #[test]
    fn stamp_round_trip_and_mismatch() {
        let d = temp("stamp");
        let b = Built { fingerprint: 0x1234_abcd, rules: 51_000, skipped: 7 };
        assert_eq!(read_stamp(&d, b.fingerprint), None);
        write_stamp(&d, &b);
        assert_eq!(read_stamp(&d, b.fingerprint), Some(b));
        assert_eq!(read_stamp(&d, 1), None);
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
        assert_eq!(summary(&Built { fingerprint: 0, rules: 51_234, skipped: 0 }), "Blocking 51,234 rules");
        assert_eq!(group(999), "999");
        assert_eq!(group(1_000_000), "1,000,000");
    }
}
