//! `bale_ui.dll`: the pages of bale-ui for Bale's C# app, which gives them a container visual and its keys.
//!
//! The C ABI, declared again in `src/Bale.Xbox/Services/DebugRustUi.cs`:
//!
//! - Every call but `bale_ui_abi_version` and `bale_ui_free` comes from the XAML UI thread, which owns the one page.
//! - A handle is a number, not a pointer. It goes stale when its page closes, and calls with a stale or foreign one
//!   change nothing: closing twice is safe.
//! - Results are HRESULTs, negative on failure; `bale_ui_key`'s is one of [`Reply`] when not negative.
//! - The two WinRT pointers are borrowed for the call. The page holds its own references, and drops them, its visuals,
//!   its graphics device and its threads' work when it closes.
//! - Panics stop at the boundary, and end the page alone (`E_UNEXPECTED`).

#![cfg_attr(not(windows), allow(dead_code))]

#[cfg(windows)]
mod abi;

/// What became of a key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
enum Reply {
    /// Not one of the page's keys.
    NotHandled = 0,
    /// The page's, edges included, so that XAML moves no focus for it.
    Handled = 1,
    /// Up at the top of the page: the host may take focus.
    LeaveUp = 2,
    /// Back with nothing left to go back to on the page: the host goes back.
    LeaveBack = 3,
}

/// The reply to a press: `changed` is whether it did something on the page.
fn reply(up: bool, back: bool, changed: bool) -> Reply {
    match (changed, up, back) {
        (false, true, _) => Reply::LeaveUp,
        (false, _, true) => Reply::LeaveBack,
        _ => Reply::Handled,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_press_the_page_had_no_use_for_leaves_it() {
        assert_eq!(reply(true, false, true), Reply::Handled);
        assert_eq!(reply(false, true, true), Reply::Handled);
        assert_eq!(reply(true, false, false), Reply::LeaveUp);
        assert_eq!(reply(false, true, false), Reply::LeaveBack);
        // An edge stays put.
        assert_eq!(reply(false, false, false), Reply::Handled);
    }
}
