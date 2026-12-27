//! Tab order and selection, kept apart from Win32 so it can be tested.

pub struct Tabs<T> {
    items: Vec<T>,
    active: usize,
}

impl<T> Tabs<T> {
    pub fn new() -> Self {
        Tabs { items: Vec::new(), active: 0 }
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn active(&self) -> usize {
        self.active
    }

    pub fn get(&self, i: usize) -> Option<&T> {
        self.items.get(i)
    }

    pub fn get_mut(&mut self, i: usize) -> Option<&mut T> {
        self.items.get_mut(i)
    }

    pub fn iter(&self) -> impl Iterator<Item = &T> {
        self.items.iter()
    }

    pub fn position(&self, f: impl Fn(&T) -> bool) -> Option<usize> {
        self.items.iter().position(f)
    }

    /// Opens a tab right after the active one (or at the end when empty) and returns its index.
    /// The active index is updated when `activate` is set or this is the first tab.
    pub fn open(&mut self, item: T, activate: bool) -> usize {
        let at = if self.items.is_empty() { 0 } else { self.active + 1 };
        self.items.insert(at, item);
        if activate || self.items.len() == 1 {
            self.active = at;
        }
        at
    }

    /// Puts a tab at place `i`, or at the end when there are fewer, and returns its index. The same tab stays
    /// active.
    pub fn insert(&mut self, i: usize, item: T) -> usize {
        let at = i.min(self.items.len());
        if at <= self.active && !self.items.is_empty() {
            self.active += 1;
        }
        self.items.insert(at, item);
        at
    }

    /// Selects tab `i`. Returns false when it does not exist.
    pub fn select(&mut self, i: usize) -> bool {
        if i < self.items.len() {
            self.active = i;
            true
        } else {
            false
        }
    }

    /// Next (or previous) tab index, wrapping around.
    pub fn cycle(&self, forward: bool) -> usize {
        let n = self.items.len().max(1);
        if forward { (self.active + 1) % n } else { (self.active + n - 1) % n }
    }

    /// Removes tab `i`. Closing the active tab selects the one to its right, or the left
    /// one when it was last. Returns the removed item.
    pub fn close(&mut self, i: usize) -> Option<T> {
        if i >= self.items.len() {
            return None;
        }
        let item = self.items.remove(i);
        if self.items.is_empty() {
            self.active = 0;
        } else if i < self.active || self.active >= self.items.len() {
            self.active -= 1;
        }
        Some(item)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tabs(n: usize, active: usize) -> Tabs<usize> {
        let mut t = Tabs::new();
        for i in 0..n {
            t.open(i, true);
        }
        t.select(active);
        t
    }

    #[test]
    fn inserts_without_changing_the_shown_tab() {
        let mut t = tabs(3, 1);
        let shown = *t.get(t.active()).unwrap();
        assert_eq!((t.insert(0, 10), t.active()), (0, 2));
        assert_eq!((t.insert(2, 11), t.active()), (2, 3));
        assert_eq!((t.insert(4, 12), t.active()), (4, 3));
        assert_eq!((t.insert(99, 13), t.active()), (6, 3));
        assert_eq!(t.get(t.active()), Some(&shown));
        let mut empty = Tabs::new();
        assert_eq!((empty.insert(5, 'a'), empty.active()), (0, 0));
    }

    #[test]
    fn opens_after_active() {
        let mut t = tabs(3, 0);
        let at = t.open(9, false);
        assert_eq!(at, 1);
        assert_eq!(t.active(), 0);
        assert_eq!(t.iter().copied().collect::<Vec<_>>(), [0, 9, 1, 2]);
        let at = t.open(8, true);
        assert_eq!((at, t.active()), (1, 1));
    }

    #[test]
    fn first_tab_is_active_even_in_background() {
        let mut t = Tabs::new();
        t.open('a', false);
        assert_eq!(t.active(), 0);
    }

    #[test]
    fn closing_active_selects_right_then_left() {
        let mut t = tabs(3, 1);
        assert_eq!(t.close(1), Some(1));
        assert_eq!((t.active(), *t.get(t.active()).unwrap()), (1, 2));
        assert_eq!(t.close(1), Some(2));
        assert_eq!((t.active(), *t.get(t.active()).unwrap()), (0, 0));
        assert_eq!(t.close(0), Some(0));
        assert!(t.is_empty());
        assert_eq!(t.close(0), None);
    }

    #[test]
    fn closing_other_tabs_keeps_selection() {
        let mut t = tabs(4, 2);
        t.close(0);
        assert_eq!(*t.get(t.active()).unwrap(), 2);
        t.close(2);
        assert_eq!(*t.get(t.active()).unwrap(), 2);
    }

    #[test]
    fn cycles_with_wrap() {
        let t = tabs(3, 2);
        assert_eq!(t.cycle(true), 0);
        assert_eq!(t.cycle(false), 1);
        let one = tabs(1, 0);
        assert_eq!((one.cycle(true), one.cycle(false)), (0, 0));
    }

    #[test]
    fn select_out_of_range_fails() {
        let mut t = tabs(2, 0);
        assert!(!t.select(2));
        assert_eq!(t.active(), 0);
    }
}
