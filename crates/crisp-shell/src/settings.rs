//! Settings the user changes in the browser, kept in `settings.txt` in the profile's private folder
//! (store.rs) as one `key=value` per line: the RAM cap, the folder for downloads, whether to ask
//! where each one goes, whether to keep history, whether Windows asks before a password is shown, whether every
//! start opens the tabs from last time, the theme and the dates of the signed files seen. A command-line
//! option wins over the file for that run and does not change it.

use crate::store;
use crate::theme;
use std::io;
use std::path::{Path, PathBuf};

pub const FILE: &str = "settings.txt";

#[derive(Debug, Default, Clone, PartialEq)]
pub struct Settings {
    /// Memory cap in MB set in the dashboard; `None` uses the default.
    pub ram_cap_mb: Option<u64>,
    /// Folder of the last download; `None` uses Windows' Downloads folder.
    pub download_folder: Option<PathBuf>,
    /// Downloads a click started go straight to that folder, without asking.
    pub download_without_asking: bool,
    /// Pages visited are not recorded.
    pub no_history: bool,
    /// Saved passwords are shown without Windows asking first.
    pub show_without_asking: bool,
    /// Every start opens the tabs that were open when Crisp was closed.
    pub reopen_tabs: bool,
    /// Colours of Crisp's own windows, and what pages are told.
    pub theme: theme::Choice,
    /// The newest dates seen on the signed files of updates (update.rs).
    pub seen: crate::update::Seen,
}

const SEEN_KEYS: [&str; 4] = ["newest-update-seen", "newest-revoked-list-seen", "newest-dangerous-list-seen", "newest-youtube-list-seen"];

/// Reads settings text. Unknown keys, comments and bad values are skipped, so a file written
/// by a newer Crisp still loads.
pub fn parse(text: &str) -> Settings {
    let mut s = Settings::default();
    for line in text.lines() {
        let Some((key, value)) = line.split_once('=') else { continue };
        let value = value.trim();
        match key.trim() {
            "ram-cap-mb" => s.ram_cap_mb = value.parse().ok().or(s.ram_cap_mb),
            "download-folder" if Path::new(value).is_absolute() => s.download_folder = Some(PathBuf::from(value)),
            "download-without-asking" => s.download_without_asking = value == "yes",
            "keep-history" => s.no_history = value == "no",
            "ask-before-showing-passwords" => s.show_without_asking = value == "no",
            "open-tabs-from-last-time" => s.reopen_tabs = value == "yes",
            "theme" => s.theme = theme::Choice::parse(value),
            other => {
                if let Some(i) = SEEN_KEYS.iter().position(|k| *k == other) {
                    s.seen[i] = value.parse().unwrap_or(0);
                }
            }
        }
    }
    s
}

pub fn render(s: &Settings) -> String {
    let mut out = String::from("# Crisp settings. Changed from the Menu, the privacy dashboard and the Downloads, History and Passwords windows.\n");
    if let Some(v) = s.ram_cap_mb {
        out.push_str(&format!("ram-cap-mb={v}\n"));
    }
    if let Some(v) = &s.download_folder {
        out.push_str(&format!("download-folder={}\n", v.display()));
    }
    if s.download_without_asking {
        out.push_str("download-without-asking=yes\n");
    }
    if s.no_history {
        out.push_str("keep-history=no\n");
    }
    if s.show_without_asking {
        out.push_str("ask-before-showing-passwords=no\n");
    }
    if s.reopen_tabs {
        out.push_str("open-tabs-from-last-time=yes\n");
    }
    if s.theme != theme::Choice::default() {
        out.push_str(&format!("theme={}\n", s.theme.key()));
    }
    for (key, seen) in SEEN_KEYS.iter().zip(s.seen).filter(|x| x.1 > 0) {
        out.push_str(&format!("{key}={seen}\n"));
    }
    out
}

pub fn path(profile: &Path) -> PathBuf {
    store::dir(profile).join(FILE)
}

/// Moves the settings of a Crisp before 0.17.0 out of the folder the network process can write to.
/// Only for a private folder that was just made: after that, a file there is not ours.
pub fn take_over(profile: &Path) -> io::Result<()> {
    let old = profile.join(FILE);
    match std::fs::read_to_string(&old) {
        Ok(text) => {
            save(profile, &parse(&text))?;
            std::fs::remove_file(&old)
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

/// Missing or unreadable file: default settings.
pub fn load(profile: &Path) -> Settings {
    std::fs::read_to_string(path(profile)).map(|t| parse(&t)).unwrap_or_default()
}

pub fn save(profile: &Path, s: &Settings) -> io::Result<()> {
    store::write(&path(profile), render(s).as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let s = Settings { ram_cap_mb: Some(750), download_folder: Some(PathBuf::from(r"C:\My = files\new")), download_without_asking: true, no_history: true, show_without_asking: true, reopen_tabs: true, theme: theme::Choice::Dark, seen: [1_797_379_200, 0, 7, 0] };
        assert_eq!(parse(&render(&s)), s);
        assert_eq!(parse(&render(&Settings::default())), Settings::default());
    }

    #[test]
    fn skips_what_it_does_not_know() {
        let s = parse("# comment\nfuture-thing=yes\nram-cap-mb = 600 \r\nnot a setting\n");
        assert_eq!(s.ram_cap_mb, Some(600));
        assert_eq!(parse("ram-cap-mb=lots").ram_cap_mb, None);
        assert_eq!(parse("").ram_cap_mb, None);
        assert_eq!(parse("download-folder=somewhere").download_folder, None, "only full paths");
        assert!(!parse("download-without-asking=maybe").download_without_asking, "asking is the default");
        assert!(!parse("ask-before-showing-passwords=perhaps").show_without_asking, "asking is the default");
        assert!(!parse("open-tabs-from-last-time=maybe").reopen_tabs, "off is the default");
        assert!(!parse("keep-history=yes").no_history && parse("keep-history=no").no_history);
    }

    #[test]
    fn saves_and_loads_in_a_folder() {
        let dir = std::env::temp_dir().join(format!("crisp-settings-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(load(&dir), Settings::default(), "missing file gives defaults");
        // Settings from before 0.17.0 move over, once.
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(FILE), "ram-cap-mb=640\n").unwrap();
        assert!(store::prepare(&dir).unwrap());
        take_over(&dir).unwrap();
        take_over(&dir).unwrap();
        assert_eq!(load(&dir).ram_cap_mb, Some(640));
        assert!(!dir.join(FILE).exists());
        save(&dir, &Settings { ram_cap_mb: Some(0), ..Settings::default() }).unwrap();
        assert_eq!(load(&dir).ram_cap_mb, Some(0));
        save(&dir, &Settings { ram_cap_mb: Some(1200), ..Settings::default() }).unwrap();
        assert_eq!(load(&dir).ram_cap_mb, Some(1200));
        assert_eq!(std::fs::read_dir(store::dir(&dir)).unwrap().count(), 1, "no temporary file left");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
