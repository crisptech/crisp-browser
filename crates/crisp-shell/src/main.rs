//! crisp: the Crisp browser.
//!
//! Usage: `crisp [URL] [--profile DIR] [--filters FILE]... [--no-block] [--ram-cap MB]
//! [--revoked-list FILE] [--dangerous-sites FILE] [--known-sites FILE] [--youtube-fields FILE]
//! [--no-site-isolation]`
//!
//! - `URL`: page to open (anything the address bar accepts, including a search).
//! - `--profile DIR`: where cookies, cache and site data are kept.
//!   Default `%LOCALAPPDATA%\Crisp\Profile`.
//! - `--filters FILE`: filter list (Adblock Plus / uBlock Origin syntax) for ad and tracker
//!   blocking. Repeat for more lists. Default: every `*.txt` in `filters\` next to crisp.exe.
//! - `--no-block`: turn ad and tracker blocking off, in YouTube's videos too.
//! - `--ram-cap MB`: memory for the whole browser for this run (default: the cap set in the
//!   privacy dashboard, or 1000). Above it, the tabs used least recently go to sleep: their
//!   pages close and load again, with history and scroll position, when selected.
//!   `--ram-cap 0` keeps every tab awake.
//! - `--revoked-list FILE`: list of revoked certificates (scripts\revoked-list.py). Default:
//!   `crisp-revoked.bin` next to crisp.exe.
//! - `--dangerous-sites FILE`, `--known-sites FILE`: lists of sites (scripts\site-lists.py). Default:
//!   `crisp-dangerous.bin` and `crisp-known.bin` next to crisp.exe.
//! - `--youtube-fields FILE`: the names of the fields in which YouTube lists a video's ads
//!   (scripts\youtube-fields.py). Default: `crisp-youtube.bin` next to crisp.exe.
//! - `--no-site-isolation`: keep frames from other sites in the page's own process, and draw without
//!   the GPU process (as before 0.23.0). Only for finding out whether a problem comes from there.
//!
//! WebKit2.dll is found through `CRISP_WEBKIT_BIN`, next to crisp.exe, or in this repo's
//! `third_party\WebKit\WebKitBuild\Release\bin`.

#![windows_subsystem = "windows"]

mod address;
mod ask;
#[cfg(feature = "automation")]
mod automation;
mod blocking;
mod bookmarks;
mod browser;
mod cleardata;
mod csv;
mod dashboard;
mod downloads;
mod filedialog;
mod filename;
mod frame;
mod fullscreen;
mod history;
mod keys;
mod library;
mod lowlabel;
mod menu;
mod newtab;
mod passwords;
mod pdf;
mod print;
mod revoked;
mod savepage;
mod security;
mod session;
mod settings;
mod sites;
mod sleep;
mod store;
mod suggest;
mod tabs;
mod theme;
mod update;
mod upload;
mod verify;
mod webkit;
mod win32;
mod youtube;

use std::path::PathBuf;

fn parse_args(args: impl Iterator<Item = String>) -> Result<browser::Options, String> {
    let mut url = None;
    let mut profile = None;
    let mut site_isolation = true;
    let mut filters = Vec::new();
    let mut no_block = false;
    let mut ram_cap_mb = None;
    let mut revoked_list = None;
    let (mut dangerous_sites, mut known_sites, mut youtube_fields) = (None, None, None);
    let mut after_pid = None;
    let mut args = args.peekable();
    while let Some(a) = args.next() {
        match a.as_str() {
            "--profile" => profile = Some(PathBuf::from(args.next().ok_or("--profile needs a folder")?)),
            "--no-site-isolation" => site_isolation = false,
            "--filters" => filters.push(PathBuf::from(args.next().ok_or("--filters needs a file")?)),
            "--no-block" => no_block = true,
            "--revoked-list" => revoked_list = Some(PathBuf::from(args.next().ok_or("--revoked-list needs a file")?)),
            "--dangerous-sites" => dangerous_sites = Some(PathBuf::from(args.next().ok_or("--dangerous-sites needs a file")?)),
            "--known-sites" => known_sites = Some(PathBuf::from(args.next().ok_or("--known-sites needs a file")?)),
            "--youtube-fields" => youtube_fields = Some(PathBuf::from(args.next().ok_or("--youtube-fields needs a file")?)),
            "--ram-cap" => {
                let v = args.next().ok_or("--ram-cap needs a size in MB")?;
                ram_cap_mb = Some(v.parse().map_err(|_| format!("--ram-cap needs a size in MB, not {v}"))?);
            }
            // Internal: the updater's restart waits for the old browser to end.
            "--after-pid" => after_pid = args.next().and_then(|v| v.parse::<u32>().ok()),
            s if s.starts_with("--") => return Err(format!("unknown option {s}")),
            _ => url = address::resolve(&a),
        }
    }
    let filters = match (no_block, filters.is_empty()) {
        (true, _) => Vec::new(),
        (false, true) => blocking::default_lists(),
        (false, false) => filters,
    };
    if let Some(pid) = after_pid {
        update::wait_for(pid);
    }
    Ok(browser::Options { url, profile: profile.unwrap_or_else(browser::default_profile), site_isolation, filters, ram_cap_mb, revoked_list, dangerous_sites, known_sites, youtube_fields })
}

fn main() {
    passwords::keep_out_of_crash_reports();
    let opts = parse_args(std::env::args().skip(1)).and_then(|o| revoked::use_list(o.revoked_list.clone()).map(|_| o));
    let opts = opts.and_then(|o| sites::use_lists(o.dangerous_sites.clone(), o.known_sites.clone()).map(|_| o));
    let opts = opts.and_then(|o| youtube::use_list(o.youtube_fields.clone(), !o.filters.is_empty()).map(|_| o));
    let opts = match opts {
        Ok(o) => o,
        Err(e) => {
            win32::message_box(std::ptr::null_mut(), &e, "Crisp", win32::MB_OK | win32::MB_ICONERROR);
            std::process::exit(2);
        }
    };
    let api = webkit::find_bin()
        .ok_or_else(|| "WebKit2.dll was not found. Build WebKit (scripts\\build-webkit.ps1) or set CRISP_WEBKIT_BIN.".to_string())
        .and_then(|bin| webkit::load(&bin));
    match api {
        Ok(api) => std::process::exit(browser::run(api, opts)),
        Err(e) => {
            win32::message_box(std::ptr::null_mut(), &e, "Crisp", win32::MB_OK | win32::MB_ICONERROR);
            std::process::exit(1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Result<browser::Options, String> {
        parse_args(args.iter().map(|s| s.to_string()))
    }

    #[test]
    fn parses_url_profile_and_site_isolation() {
        let o = parse(&["example.com", "--profile", r"C:\tmp\p", "--no-site-isolation"]).unwrap();
        assert_eq!(o.url.as_deref(), Some("https://example.com"));
        assert_eq!(o.profile, PathBuf::from(r"C:\tmp\p"));
        assert!(!o.site_isolation);
    }

    #[test]
    fn defaults() {
        let o = parse(&[]).unwrap();
        assert_eq!(o.url, None);
        assert!(o.site_isolation, "on unless it is turned off");
        assert!(o.profile.ends_with(r"Crisp\Profile"));
        assert_eq!(o.ram_cap_mb, None, "the saved setting or the default applies");
    }

    #[test]
    fn ram_cap() {
        assert_eq!(parse(&["--ram-cap", "600"]).unwrap().ram_cap_mb, Some(600));
        assert_eq!(parse(&["--ram-cap", "0"]).unwrap().ram_cap_mb, Some(0));
        assert!(parse(&["--ram-cap"]).is_err());
        assert!(parse(&["--ram-cap", "lots"]).is_err());
    }

    #[test]
    fn filters_and_no_block() {
        let o = parse(&["--filters", "a.txt", "--filters", "b.txt"]).unwrap();
        assert_eq!(o.filters, [PathBuf::from("a.txt"), PathBuf::from("b.txt")]);
        assert!(parse(&["--filters", "a.txt", "--no-block"]).unwrap().filters.is_empty());
    }

    #[test]
    fn rejects_bad_options() {
        assert!(parse(&["--filters"]).is_err());
        assert!(parse(&["--profile"]).is_err());
        assert!(parse(&["--revoked-list"]).is_err());
        assert!(parse(&["--dangerous-sites"]).is_err() && parse(&["--known-sites"]).is_err());
        assert!(parse(&["--nope"]).is_err());
    }
}
