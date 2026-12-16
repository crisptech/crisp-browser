//! Settings the user changes in the browser, kept in `settings.txt` in the profile folder as
//! one `key=value` per line. Only the RAM cap so far. A command-line option wins over the file
//! for that run and does not change it.

use std::io;
use std::path::{Path, PathBuf};

pub const FILE: &str = "settings.txt";

#[derive(Debug, Default, Clone, PartialEq)]
pub struct Settings {
    /// Memory cap in MB set in the dashboard; `None` uses the default.
    pub ram_cap_mb: Option<u64>,
}

/// Reads settings text. Unknown keys, comments and bad values are skipped, so a file written
/// by a newer Crisp still loads.
pub fn parse(text: &str) -> Settings {
    let mut s = Settings::default();
    for line in text.lines() {
        let Some((key, value)) = line.split_once('=') else { continue };
        if key.trim() == "ram-cap-mb"
            && let Ok(v) = value.trim().parse()
        {
            s.ram_cap_mb = Some(v);
        }
    }
    s
}

pub fn render(s: &Settings) -> String {
    let mut out = String::from("# Crisp settings. Changed from the privacy dashboard.\n");
    if let Some(v) = s.ram_cap_mb {
        out.push_str(&format!("ram-cap-mb={v}\n"));
    }
    out
}

pub fn path(profile: &Path) -> PathBuf {
    profile.join(FILE)
}

/// Missing or unreadable file: default settings.
pub fn load(profile: &Path) -> Settings {
    std::fs::read_to_string(path(profile)).map(|t| parse(&t)).unwrap_or_default()
}

/// Writes a temporary file and renames it over the old one, so a crash mid-write never
/// leaves a half-written settings file.
pub fn save(profile: &Path, s: &Settings) -> io::Result<()> {
    std::fs::create_dir_all(profile)?;
    let tmp = profile.join("settings.txt.new");
    std::fs::write(&tmp, render(s))?;
    std::fs::rename(&tmp, path(profile))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let s = Settings { ram_cap_mb: Some(750) };
        assert_eq!(parse(&render(&s)), s);
        assert_eq!(parse(&render(&Settings::default())), Settings::default());
    }

    #[test]
    fn skips_what_it_does_not_know() {
        let s = parse("# comment\nfuture-thing=yes\nram-cap-mb = 600 \r\nnot a setting\n");
        assert_eq!(s.ram_cap_mb, Some(600));
        assert_eq!(parse("ram-cap-mb=lots").ram_cap_mb, None);
        assert_eq!(parse("").ram_cap_mb, None);
    }

    #[test]
    fn saves_and_loads_in_a_folder() {
        let dir = std::env::temp_dir().join(format!("crisp-settings-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(load(&dir), Settings::default(), "missing file gives defaults");
        save(&dir, &Settings { ram_cap_mb: Some(0) }).unwrap();
        assert_eq!(load(&dir).ram_cap_mb, Some(0));
        save(&dir, &Settings { ram_cap_mb: Some(1200) }).unwrap();
        assert_eq!(load(&dir).ram_cap_mb, Some(1200));
        assert!(!dir.join("settings.txt.new").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
