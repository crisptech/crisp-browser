//! Keyboard shortcuts and page zoom steps, kept apart from Win32 so they can be tested.

use crate::win32::{VK_DELETE, VK_F3, VK_F4, VK_F5, VK_F6, VK_F11, VK_TAB};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    Dashboard,
    Downloads,
    BookmarkPage,
    Bookmarks,
    History,
    FillPassword,
    Print,
    SavePage,
    NewTab,
    ReopenTab,
    CloseTab,
    FocusAddress,
    Reload,
    NextTab,
    PreviousTab,
    Find,
    FindNext,
    FindPrevious,
    ZoomIn,
    ZoomOut,
    ZoomReset,
    FullScreen,
    DeleteData,
}

const OEM_PLUS: u16 = 0xBB;
const OEM_MINUS: u16 = 0xBD;
const ADD: u16 = 0x6B;
const SUBTRACT: u16 = 0x6D;
const NUMPAD0: u16 = 0x60;

/// The browser shortcut for a key, or None to let the page have it. With AltGr, Windows reports
/// Ctrl and Alt together; those keys type characters on many keyboards, so they are left alone.
pub fn shortcut(ctrl: bool, shift: bool, alt: bool, vk: u16) -> Option<Action> {
    if alt {
        return None;
    }
    Some(match (ctrl, vk) {
        (true, 0x44) if shift => Action::Dashboard, // Ctrl+Shift+D
        (true, 0x44) => Action::BookmarkPage,        // Ctrl+D
        (true, 0x4F) if shift => Action::Bookmarks,  // Ctrl+Shift+O
        (true, 0x48) => Action::History,             // Ctrl+H
        (true, 0x4A) => Action::Downloads,           // Ctrl+J
        (true, 0x50) if !shift => Action::Print,     // Ctrl+P
        (true, 0x53) if !shift => Action::SavePage,  // Ctrl+S
        (true, 0x54) if shift => Action::ReopenTab,  // Ctrl+Shift+T
        (true, 0x54) => Action::NewTab,              // Ctrl+T
        (true, 0x57) | (true, VK_F4) => Action::CloseTab, // Ctrl+W, Ctrl+F4
        (true, 0x4C) if shift => Action::FillPassword, // Ctrl+Shift+L
        (true, 0x4C) | (false, VK_F6) => Action::FocusAddress, // Ctrl+L, F6
        (true, 0x52) | (false, VK_F5) => Action::Reload, // Ctrl+R, F5
        (true, VK_TAB) if shift => Action::PreviousTab,
        (true, VK_TAB) => Action::NextTab,
        (true, 0x46) => Action::Find, // Ctrl+F
        (false, VK_F3) | (true, 0x47) => if shift { Action::FindPrevious } else { Action::FindNext }, // F3, Ctrl+G
        (true, OEM_PLUS | ADD) => Action::ZoomIn,
        (true, OEM_MINUS | SUBTRACT) => Action::ZoomOut,
        (true, 0x30 | NUMPAD0) => Action::ZoomReset, // Ctrl+0
        (false, VK_F11) => Action::FullScreen,
        (true, VK_DELETE) if shift => Action::DeleteData, // Ctrl+Shift+Del
        _ => return None,
    })
}

/// Page zoom levels in percent, the ones other browsers use.
const STEPS: [u32; 16] = [25, 33, 50, 67, 75, 80, 90, 100, 110, 125, 150, 175, 200, 300, 400, 500];

/// The next zoom level up or down from `percent`; the ends stay where they are.
pub fn zoom_step(percent: u32, up: bool) -> u32 {
    if up {
        STEPS.iter().copied().find(|&s| s > percent).unwrap_or(STEPS[STEPS.len() - 1])
    } else {
        STEPS.iter().rev().copied().find(|&s| s < percent).unwrap_or(STEPS[0])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcuts() {
        let s = |ctrl, shift, vk| shortcut(ctrl, shift, false, vk);
        assert_eq!(s(true, false, 0x46), Some(Action::Find));
        assert_eq!(s(false, false, 0x46), None, "a plain F is typing");
        assert_eq!(s(false, false, VK_F3), Some(Action::FindNext));
        assert_eq!(s(false, true, VK_F3), Some(Action::FindPrevious));
        assert_eq!(s(true, true, 0x47), Some(Action::FindPrevious));
        assert_eq!(s(true, false, OEM_PLUS), Some(Action::ZoomIn));
        assert_eq!(s(true, true, OEM_PLUS), Some(Action::ZoomIn), "Ctrl+Shift+= is Ctrl++ on many keyboards");
        assert_eq!(s(true, false, SUBTRACT), Some(Action::ZoomOut));
        assert_eq!(s(true, false, 0x30), Some(Action::ZoomReset));
        assert_eq!(s(false, false, 0x30), None);
        assert_eq!(s(true, false, 0x4A), Some(Action::Downloads));
        assert_eq!(s(true, true, 0x44), Some(Action::Dashboard));
        assert_eq!(s(true, false, 0x44), Some(Action::BookmarkPage));
        assert_eq!(s(true, true, 0x4F), Some(Action::Bookmarks));
        assert_eq!(s(true, false, 0x4F), None);
        assert_eq!(s(true, false, 0x48), Some(Action::History));
        assert_eq!(s(true, true, 0x4C), Some(Action::FillPassword));
        assert_eq!(s(true, false, 0x4C), Some(Action::FocusAddress));
        assert_eq!(s(true, false, 0x50), Some(Action::Print));
        assert_eq!(s(true, false, 0x53), Some(Action::SavePage));
        assert_eq!((s(true, true, 0x53), s(false, false, 0x50)), (None, None));
        assert_eq!(s(true, false, VK_TAB), Some(Action::NextTab));
        assert_eq!(s(true, true, VK_TAB), Some(Action::PreviousTab));
        assert_eq!(s(true, false, 0x43), None, "Ctrl+C belongs to the page");
        assert_eq!((s(true, false, 0x54), s(true, true, 0x54)), (Some(Action::NewTab), Some(Action::ReopenTab)));
        assert_eq!((s(false, false, VK_F11), s(true, false, VK_F11)), (Some(Action::FullScreen), None));
        assert_eq!((s(true, true, VK_DELETE), s(true, false, VK_DELETE), s(false, false, VK_DELETE)), (Some(Action::DeleteData), None, None));
    }

    #[test]
    fn altgr_keys_type_characters() {
        assert_eq!(shortcut(true, false, true, 0x30), None, "AltGr+0 types a closing brace on German keyboards");
        assert_eq!(shortcut(true, false, true, OEM_PLUS), None, "AltGr++ is ~ on German keyboards");
    }

    #[test]
    fn zoom_goes_up_and_down_through_the_same_levels() {
        assert_eq!(zoom_step(100, true), 110);
        assert_eq!(zoom_step(110, false), 100);
        assert_eq!(zoom_step(500, true), 500);
        assert_eq!(zoom_step(25, false), 25);
        let mut z = 25;
        let mut seen = vec![z];
        while zoom_step(z, true) != z {
            z = zoom_step(z, true);
            seen.push(z);
        }
        assert_eq!(seen, STEPS);
        while zoom_step(z, false) != z {
            assert_eq!(Some(z), seen.pop());
            z = zoom_step(z, false);
        }
    }
}
