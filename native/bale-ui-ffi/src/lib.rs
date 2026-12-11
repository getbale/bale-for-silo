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
//! - One page at a time, Home (`bale_ui_open`) or a grid (`bale_ui_grid_open`); `bale_ui_key`, `bale_ui_focus`,
//!   `bale_ui_resize`, `bale_ui_suspend`, `bale_ui_resume`, `bale_ui_stats` and `bale_ui_close` take either.
//!
//! ## The grid pages (ABI 4)
//!
//! History, Watchlist, Favorites, Explore all, a Collection and a library's Collections list (ui-pages.md B.2 item
//! 2). The host keeps the server calls, the artwork cache and its own panels (Sort, Filter); the DLL draws and drives
//! the page, its header controls included.
//!
//! - `bale_ui_grid_open(..., title, card_kind = 0, events, &handle)`: the page starts with its skeleton.
//! - `bale_ui_grid_set_items(handle, json, append)`: `{"badge_style": {...} | null, "items": [...]}`. An item:
//!   `id`, `title`, `name` (what a screen reader says; the title if absent), `picture` (the host's key, or null),
//!   `progress` (0 to 1, or null), `watched`, `episodes_left` (or null) and `badges`: `[{"position": "top_left" |
//!   "bottom_left" | "bottom_right" | "left_edge" | "right_edge", "text", "fill", "ink", "edge"}]`, colours as
//!   0xAARRGGBB numbers, text already uppercased if the overlay style says so. `badge_style` holds the overlay's
//!   sizes in epx (`font_size`, `weight`, `tracking`, `height`, `pad_x`, `pad_y`, `border`, `radius`, `gap`, `inset`,
//!   `status_reserve`, `scale`) and `band`, `flush_edges`. Shelves: `"sections": [name | null, ...]` and each item's
//!   `section` (an index into it): each shelf starts a new row, the focused card's shelf is named in the controls
//!   slot and the others are dimmed.
//! - `bale_ui_grid_set_header(handle, json)`: `{"count": text | null, "caption": text | null, "controls": [{"label",
//!   "detail", "glyph": "sort" | "filter" | "clear" | null, "badge", "active", "name"}], "letters": {"jump": index |
//!   null, "chosen": entry} | null}`: the count after the title,
//!   the note over the title line, and B.4 selector pills on its right (PM-Grid-1: Up from the first row reaches
//!   them, Down returns to the remembered card). With nothing under the header that can take focus (the skeleton,
//!   an empty page), focus is on the first control. `letters`: Library Browse's A–Z column (PM-Grid-3), opened by the
//!   `jump` control and by Right from a row's last card; `chosen` is the current entry (0 All, 1 #, 2.. A–Z).
//! - `bale_ui_grid_focus_control(handle, index)`: focus on a control (a closed panel returns to its pill).
//! - `bale_ui_grid_set_state(handle, state, heading, hint)`: 0 items, 1 skeleton, 2 empty (heading and hint), 3 error
//!   (heading, with Retry). `bale_ui_grid_set_action(handle, label)`: a button under an empty page's message or under
//!   an error's Retry (Clear filters); an empty label removes it. `bale_ui_grid_set_more(handle, more)`: the next page 0 idle, 1 loading, 2 failed.
//! - `bale_ui_grid_picture(handle, key, path)`: the file of a wanted picture, or a null path when there is none.
//! - `bale_ui_grid_focus_item(handle, index)`: focus on a card without a slide (a return to the page).
//! - `events(kind, index, extra, text, length)`, called on the UI thread and never inside a call to the DLL; `text` is
//!   UTF-8, valid during the call only:
//!   1 activate (`index`, `text` = the item's id); 2 the pictures wanted now (`text` = a JSON array of keys, nearest
//!   first: download those, release any other); 3 focus (`index` = the card or -1 for a Retry button, `extra` = the
//!   last card on screen at rest, `text` = its name, for the host's screen-reader peers); 4 near the end (`index`,
//!   `extra` as in 3: load the next page if there is one); 5 retry the first page; 6 retry the next page; 7 a header
//!   control was activated (`index`); 8 focus on a header control (`index`, `text` = its name); 9 the action button
//!   (`bale_ui_grid_set_action`) was chosen; 10 an A–Z entry was picked (`index` = the entry, `extra` = 1 when the
//!   column was opened from a card: focus the new first card; 0: it was opened from "Jump to letter", which keeps
//!   focus). While the column is open, event 3 names the highlighted entry with `index` -1.
//!   Leaving up and going back are `bale_ui_key`'s replies, so that one press is one step for the host.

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
