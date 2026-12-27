//! "Delete browsing data": what websites stored, the copies of their pages, and history. browser.rs closes
//! the pages first, so that none can write its data back.

use crate::ask::{self, Busy, Field};
use crate::browser::{main_hwnd, wk};
use crate::webkit::Ref;
use std::cell::Cell;
use std::ffi::c_void;
use std::rc::Rc;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct What {
    /// Cookies and everything else that websites keep.
    pub sites: bool,
    /// Copies of pages and pictures.
    pub copies: bool,
    /// History, closed tabs and the tabs from last time.
    pub history: bool,
}

const TEXT: &str = "What should Crisp delete? It goes for all sites and cannot be undone.\n\nThe open pages load again, so text you typed there and have not sent is lost. Bookmarks, saved passwords, settings and downloaded files stay.";
/// WebKit is asked again when something was still being written.
const ROUNDS: usize = 3;
const PATIENCE: Duration = Duration::from_secs(60);
const ENDING: Duration = Duration::from_secs(5);

/// Asks what to delete. None means Cancel, or nothing ticked.
pub fn ask() -> Option<What> {
    let fields = [
        Field::tick("&Cookies and site data (you will be signed out everywhere)", true),
        Field::tick("Stored copies of &pages and pictures", true),
        Field::tick("&History and closed tabs", false),
    ];
    let a = ask::ask_first(main_hwnd(), "Delete browsing data", TEXT, &fields, "&Delete", "Cancel")?;
    let on = |i: usize| a.get(i).is_some_and(|v| v == ask::TICKED);
    let what = What { sites: on(0), copies: on(1), history: on(2) };
    (what.sites || what.copies || what.history).then_some(what)
}

/// How it went with the part that WebKit deletes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Left {
    Nothing,
    /// This many sites still have something.
    Sites(u64),
    /// No answer, or the user did not want to wait for one.
    Unknown,
}

/// Deletes site data, copies or both, looks whether something is left, and waits for the answer.
pub fn delete(store: Ref, what: What) -> Left {
    if !what.sites && !what.copies {
        return Left::Nothing;
    }
    let Some(mut busy) = Busy::new("Delete browsing data", "Deleting...") else { return Left::Unknown };
    // A page process that is still ending could write once more.
    let started = Instant::now();
    busy.wait(|| pages_running() == 0 || started.elapsed() > ENDING);
    let mut left = Left::Unknown;
    for _ in 0..ROUNDS {
        let answer = Rc::new(Cell::new(None::<u64>));
        // SAFETY: the store lives as long as the browser. The callback comes once and takes its share of the
        // answer back, also when nobody waits for it any more.
        unsafe { (wk().WKWebsiteDataStoreRemoveAllData)(store, what.sites, what.copies, Rc::into_raw(answer.clone()).cast(), on_removed) };
        busy.wait(|| answer.get().is_some() || started.elapsed() > PATIENCE);
        left = match answer.get() {
            Some(0) => Left::Nothing,
            Some(n) => Left::Sites(n),
            None => Left::Unknown,
        };
        if !matches!(left, Left::Sites(_)) {
            break;
        }
    }
    left
}

/// Page processes of this browser.
fn pages_running() -> usize {
    let all = crisp_guard::process::snapshot();
    crisp_guard::process::tree(&all, std::process::id()).iter().filter(|p| p.name.eq_ignore_ascii_case("WebKitWebProcess.exe")).count()
}

unsafe extern "C" fn on_removed(sites_left: u64, context: *const c_void) {
    // SAFETY: made by Rc::into_raw in delete, once per callback.
    let answer = unsafe { Rc::from_raw(context.cast::<Cell<Option<u64>>>()) };
    answer.set(Some(sites_left));
}

/// What to tell the user afterwards. `history` is what went wrong there.
pub fn report(what: What, left: Left, history: Option<&str>) -> String {
    let mut gone = Vec::new();
    if left == Left::Nothing {
        if what.sites {
            gone.push("cookies and site data");
        }
        if what.copies {
            gone.push("stored copies of pages");
        }
    }
    if what.history && history.is_none() {
        gone.push("history and closed tabs");
    }
    let mut lines = Vec::new();
    if !gone.is_empty() {
        lines.push(format!("Deleted: {}.", gone.join(", ")));
    }
    match left {
        Left::Nothing => {}
        Left::Sites(1) => lines.push("One site still has data on this PC. Close Crisp, start it again and try once more.".to_string()),
        Left::Sites(n) => lines.push(format!("{n} sites still have data on this PC. Close Crisp, start it again and try once more.")),
        Left::Unknown => lines.push("Crisp did not wait for the end of it, so some site data may still be there. Try once more to be sure.".to_string()),
    }
    if let Some(e) = history {
        lines.push(format!("The history could not be deleted: {e}"));
    }
    lines.join("\n\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_what_happened() {
        let all = What { sites: true, copies: true, history: true };
        assert_eq!(report(all, Left::Nothing, None), "Deleted: cookies and site data, stored copies of pages, history and closed tabs.");
        assert_eq!(report(What { sites: true, copies: false, history: false }, Left::Nothing, None), "Deleted: cookies and site data.");
        let bad = report(all, Left::Sites(3), Some("access denied"));
        assert!(!bad.contains("Deleted"), "nothing is called deleted that is not: {bad}");
        assert!(bad.contains("3 sites still have data") && bad.contains("access denied"));
        let half = report(all, Left::Unknown, None);
        assert!(half.starts_with("Deleted: history and closed tabs.") && half.contains("may still be there"), "{half}");
    }
}
