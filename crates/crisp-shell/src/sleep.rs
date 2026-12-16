//! Which background tabs to put to sleep when the browser is over its RAM cap, kept apart from
//! Win32 and WebKit so it can be tested. A sleeping tab has no page process; its history and
//! scroll positions are kept and it loads again when selected.

use std::collections::HashMap;

/// How often the browser measures itself against the cap.
pub const CHECK_INTERVAL_MS: u32 = 5000;
/// Default cap in MB, the goal for 20 open tabs.
pub const DEFAULT_CAP_MB: u64 = 1000;
/// A tab sleeps only after this long in the background. WebKit writes the scroll position into
/// history about a second after scrolling stops, so a tab put to sleep sooner could come back
/// at the top; it also keeps quick back-and-forth tab switching from reloading pages.
pub const MIN_BACKGROUND_MS: u64 = 10_000;

/// One open tab as the policy sees it.
#[derive(Clone, Debug, Default)]
pub struct TabInfo {
    pub id: usize,
    /// How long ago the tab stopped being the shown tab (or was opened).
    pub idle_ms: u64,
    /// Memory sleeping this tab would free (see `share_by_process`).
    pub bytes: u64,
    /// The tab is shown, plays sound, waits to load or is tied to a pop-up.
    pub keep_awake: bool,
    pub asleep: bool,
}

/// Tabs to put to sleep, longest in the background first, until the estimate drops to the cap.
/// A cap of 0 turns sleeping off.
pub fn choose(tabs: &[TabInfo], total: u64, cap: u64) -> Vec<usize> {
    if cap == 0 || total <= cap {
        return Vec::new();
    }
    let mut candidates: Vec<&TabInfo> =
        tabs.iter().filter(|t| !t.asleep && !t.keep_awake && t.idle_ms >= MIN_BACKGROUND_MS).collect();
    candidates.sort_by_key(|t| std::cmp::Reverse(t.idle_ms));
    let mut over = total - cap;
    let mut out = Vec::new();
    for t in candidates {
        if over == 0 {
            break;
        }
        out.push(t.id);
        over = over.saturating_sub(t.bytes);
    }
    out
}

/// Memory per tab: each page process's memory split evenly between the awake tabs it serves
/// (a pop-up can share its opener's process). Tabs without a known process get 0.
pub fn share_by_process(tab_pids: &[(usize, Option<u32>)], process_bytes: &HashMap<u32, u64>) -> HashMap<usize, u64> {
    let mut users: HashMap<u32, u64> = HashMap::new();
    for pid in tab_pids.iter().filter_map(|(_, p)| *p) {
        *users.entry(pid).or_default() += 1;
    }
    tab_pids
        .iter()
        .map(|&(id, pid)| {
            let bytes = pid.and_then(|p| Some(process_bytes.get(&p)? / users[&p])).unwrap_or(0);
            (id, bytes)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const MB: u64 = 1 << 20;

    /// A tab `idle_s` seconds in the background using `mb` MB.
    fn tab(id: usize, idle_s: u64, mb: u64) -> TabInfo {
        TabInfo { id, idle_ms: idle_s * 1000, bytes: mb * MB, ..Default::default() }
    }

    #[test]
    fn nothing_under_the_cap_or_when_off() {
        let tabs = [tab(1, 60, 300), tab(2, 60, 300)];
        assert!(choose(&tabs, 900 * MB, 1000 * MB).is_empty());
        assert!(choose(&tabs, 1000 * MB, 1000 * MB).is_empty());
        assert!(choose(&tabs, 5000 * MB, 0).is_empty());
    }

    #[test]
    fn longest_in_the_background_first_until_under() {
        let tabs = [tab(1, 30, 200), tab(2, 90, 200), tab(3, 60, 200), tab(4, 20, 200)];
        // 350 MB over: the two longest in the background (ids 2 and 3) free 400.
        assert_eq!(choose(&tabs, 1350 * MB, 1000 * MB), [2, 3]);
        // 1 byte over still sleeps one tab.
        assert_eq!(choose(&tabs, 1000 * MB + 1, 1000 * MB), [2]);
    }

    #[test]
    fn keeps_shown_and_busy_tabs_and_skips_sleeping_ones() {
        let mut tabs = [tab(1, 90, 500), tab(2, 60, 500), tab(3, 30, 500)];
        tabs[0].keep_awake = true;
        tabs[1].asleep = true;
        assert_eq!(choose(&tabs, 3000 * MB, 1000 * MB), [3]);
        tabs[2].keep_awake = true;
        assert!(choose(&tabs, 3000 * MB, 1000 * MB).is_empty());
    }

    #[test]
    fn a_tab_just_left_waits() {
        let mut tabs = [tab(1, 9, 500), tab(2, 10, 500)];
        assert_eq!(choose(&tabs, 3000 * MB, 1000 * MB), [2]);
        tabs[1].idle_ms = MIN_BACKGROUND_MS - 1;
        assert!(choose(&tabs, 3000 * MB, 1000 * MB).is_empty());
    }

    #[test]
    fn tabs_of_unknown_size_still_count_as_candidates() {
        let tabs = [tab(1, 60, 0), tab(2, 30, 400)];
        assert_eq!(choose(&tabs, 1300 * MB, 1000 * MB), [1, 2]);
    }

    #[test]
    fn shared_processes_are_split() {
        let bytes = HashMap::from([(10, 600 * MB), (20, 100 * MB)]);
        let shares = share_by_process(&[(1, Some(10)), (2, Some(10)), (3, Some(20)), (4, None), (5, Some(99))], &bytes);
        assert_eq!(shares[&1], 300 * MB);
        assert_eq!(shares[&2], 300 * MB);
        assert_eq!(shares[&3], 100 * MB);
        assert_eq!(shares[&4], 0);
        assert_eq!(shares[&5], 0);
    }
}
