//! Bale's one Rust library for its C# app: `bale_native.dll` on the Xbox, `libbale_native.so` for the .NET tests and
//! bale-cli. It holds bale-core, whose exports (`bale_core_*`, `native/bale-core/src/abi*.rs`) pass through unchanged,
//! and this crate's own exports (`bale_ui_*`, Windows only): the pages of bale-ui, to which the C# app gives a container
//! visual and its keys; and `bale_app_*` (Windows only), the pages whose logic is bale-app's (ABI 63).
//!
//! The C ABI of the pages, declared again in `src/Bale.Xbox/Services/RustUi.cs`:
//!
//! - Every call but `bale_ui_abi_version`, `bale_ui_free` and `bale_app_free` comes from the XAML UI thread, which owns the one page.
//! - A handle is a number, not a pointer. It goes stale when its page closes, and calls with a stale or foreign one
//!   change nothing: closing twice is safe.
//! - Results are HRESULTs, negative on failure; `bale_ui_key`'s is one of [`Reply`] when not negative.
//! - The two WinRT pointers are borrowed for the call. The page holds its own references, and drops them, its visuals,
//!   its graphics device and its threads' work when it closes.
//! - Panics stop at the boundary, and end the page alone (`E_UNEXPECTED`).
//! - One page at a time: Home (`bale_ui_open`) or a page of bale-app (`bale_app_open`);
//!   ABI 19 adds the player controls
//!   (`bale_ui_player_open`, `_set`, `_show`, `_progress`, `_focus`), ABI 20 its track menus (`bale_ui_player_menu`);
//!   `bale_ui_key`, `bale_ui_focus`, `bale_ui_resize`, `bale_ui_suspend`, `bale_ui_resume`, `bale_ui_stats` and
//!   `bale_ui_close` take any of them.
//! - ABI 25: the modal dialog has its own slot beside the page's (`bale_ui_dialog_open`, `_set`, `_key`, `_focus`,
//!   `_resize`, `_power`, `_stats`, `_close`), so that it opens over a Rust page as over a XAML one.
//! - ABI 6: `bale_ui_set_accent(handle, argb)` gives any page the viewer's accent (Settings › Appearance › Accent
//!   colour, or high contrast's system colour); the host sends it after opening and on every change. Before it, a
//!   page draws with `color::ACCENT_FALLBACK`.
//! - ABI 7: `bale_ui_trueline(handle, &text, &length)` gives the open landing or grid page at rest as Trueline screen
//!   JSON (Trueline's README, "A screen"; epx from the screen's top left), freed with `bale_ui_free`. E_NOTIMPL for
//!   Home; S_FALSE before the page is built. ABI 8 adds the Detail page to it.
//!
//! ABI 42 adds the synopsis reader payload to `bale_ui_dialog_set`.
//! ABI 44 adds Request Detail to the Detail page's JSON: the action kinds `request`, `requesting`, `request-again`,
//! `open`, `status` (unfocusable, with `icon` `clock`, `download` or `info`), `cancel` and `follow` (`on`), and the hero's
//! `alert`.
//! ABI 47 adds independent passive surfaces drawn from the host overlay model.
//! ABI 46 adds `bale_ui_detail_action_rect` so the host can anchor a menu without the debug Trueline export.
//! ABI 48 adds the host's text fields over any page (`bale_ui_field_events`, `_set`, `_text`, `_focus`,
//! `_keyboard`; `field_abi.rs`): Rust draws and edits them, and `bale_ui_key` gives the focused field each key first.
//! ABI 49 adds the toast (ui-components B.3 item 6; `toast_abi.rs`: `bale_ui_toast_open`, `_show`, `_clear`, `_close`)
//! and `bale_ui_bar_toast_room`, where the toast goes in the Rust top bar.
//! ABI 50 adds the Detail action `"coming-soon"` (ui-pages B.1, decisions #41): the white, labelled pill in Play's
//! place with no icon, progress or time left; it takes focus and Select does nothing.
//! ABI 56: `bale_ui_player_menu` and the player's menu events (5, 6) are gone; the host opens Audio and Subtitles in
//! the shared menu panel (`panel_abi.rs`, ui-components §B.3 item 3), hung from `bale_ui_player_button_rect`. The
//! player's stats no longer carry `menu_open`.
//! ABI 57 adds the Options shelf opener glyph and removes the player button rect export.
//! ABI 58 adds `bale_ui_bar_open`'s kind (the back bar in its own slot), the bar's tagline and anchored tabs.
//! ABI 59 adds `explore` to a card of a Detail section: the Explore all card that ends the row.
//! ABI 60 adds `play_sign` to a Detail section: every card carries the play sign (the trailers); `kind`: what the
//! section is, so that a late one above it doesn't cost it its focus and scroll; and `accessible_count` to a season tab.
//! ABI 61 makes the text of the Detail page's events 1 and 3 say what they are about, and adds `number` to a season tab;
//! events 7 (Select on a season tab) and 8 (a press at the end of the episodes); the shape of a loading page's skeleton;
//! to a section `loading`, the episodes of a title whose seasons aren't known yet, and `empty`, a season without any; to
//! the page's JSON `focus`; and focus on a card stays on it by the card's id.
//!
//! ABI 63 adds the pages that run themselves (`app_abi`; the JSON is in native/bale-app/src/host.rs). The host keeps such a
//! page as long as there is a way back to it, and shows it when its XAML page is on screen:
//! - `bale_app_create(session, json, len, &app)`: a page (`Start` says which), which reads through that API session.
//!   `bale_app_free(app)`, from any thread, ends it.
//! - `bale_app_open(app, compositor, container, width, height, scale, assets, len, json, len, requests, &handle)` puts it on
//!   screen (`Attach`). `handle` is a page's like any other here: `bale_ui_key`, `_focus`, `_resize`, `_close` and the rest
//!   take it. `requests` gets what the page asks the host for (`Request`), always from the message loop, never within a call.
//! - `bale_app_tell(app, json, len)`: what happened (`Told`). Without effect while the page is not on screen.
//! - `bale_app_menu_card(app, &text, &len)`: the focused card as the card menu takes it, freed with `bale_ui_free`; S_FALSE
//!   when there is none.
//!
//! ABI 64: `bale_app_create` makes every kind of page, a person's too, and `bale_ui_grid_set_person` is gone.
//!
//! ABI 65: the Calendar too, and `bale_ui_calendar_*` are gone. `bale_app_over_shell(app, container, width, height, scale)`
//! gives a page a container over the shell when it asks for one (its month picker); null takes it back. `bale_ui_key` takes
//! the bumpers, and a release does something while the picker is open.
//!
//! ABI 66: the Requests page and the page of a requested title too.
//! `bale_app_fail_next_call` (debug server) takes whether the call gets the answer of a server that has nothing, instead of
//! none.
//!
//! ABI 67: `bale_ui_grid_*` are gone. Every page with a grid is a `bale_app_*` page.
//!
//! ABI 68: the landings too. `bale_app_card_menu(app, &text, &len)` gives the menu of the focused card with its rows, for a
//! page that does itself what they say. Of `bale_ui_landing_*` only `bale_ui_landing_focused_art` stays, which anchors a
//! card menu on any page. `bale_ui_suspend` and `bale_ui_resume` also stop and start what a page follows on the server.
//!
//! ABI 69: a title's page too, and `bale_ui_detail_open`, `_set`, `_set_top`, `_set_state` and `_picture` are gone.
//! `bale_app_title(app, id, length)`: the title with this id that the page gave the player, as a page of bale-core, freed with
//! `bale_core_page_free`; null when it gave none. `bale_app_menu_card` gives an episode's facts where one has focus.
//!
//! ABI 70: a page of bale-app has its own text fields: `bale_ui_field_set` takes no `look` or `page_keys` and is for the
//! host's pages alone, and `bale_ui_key` tells such a page of keys that its field, or a button beside what is drawn, has
//! focus for. Who's watching, a profile's form and its pictures are pages of ABI 63 too, and `bale_ui_profiles_*`,
//! `bale_ui_pictures_*` and `bale_ui_signin_choice`, `_close` are gone.
//!
//! ABI 71: `bale_core_settings_known` and `bale_core_settings_forget` give the player in C# the settings the session
//! remembers. Settings and Customize Home are `bale_app_*` pages: `bale_ui_home_sections_*`, `bale_ui_settings_choice`,
//! `_choice_close`, `_accent` and `_accent_back` are gone. A menu that a page asks for says `closes_on_left` and
//! `beside_rows`, and its rows `heading` and `destructive`.
//!
//! ABI 72: `bale_app_create` takes a null session for a page before anyone is signed in. Settings › Accounts is a
//! `bale_app_*` page. A question that a page asks can have a third button (`alternative`) and a text that `scrolls`.
//!
//! ABI 34: bale_ui_close(handle, transition) leaves the last grid, landing or Detail visual
//! on the outgoing host until XAML unloads it when transition is nonzero. bale_ui_return_slot reads the focused landing slot or
//! grid line. bale_ui_artwork_pending returns 1 for visible disk decodes still pending.
//!
//! ABI 36: `bale_ui_panel_update(handle, json)` gives the open menu panel new row state and keeps its focus and scroll;
//! the panel JSON adds rows' `muted` (dimmed, still focusable).
//!
//! ABI 37: the library-panel look of ABI 36 is gone (no `eyebrow`, `header_divider`, `mark`, `trail`, `row_radius`,
//! `row_gap`, `mark_w`, `row_pad`, `focus_bold`, `chrome` or text sizes): the grid pages' Sort and Filter are plain menus.
//!
//! ABI 38: menu rows can be nonfocusable `heading` rows or use `destructive` ink.
//!
//! ABI 39: `bale_ui_player_options` draws the Options card from XAML's measured boxes, text and scroll viewport.
//! The player's stats include `options_open` and, when open, `options` with its `tab`, `focused_row` and `scroll_epx`.
//! ABI 40: an Options text piece can mark a tracked line as `fits_in_xaml` so the Rust layout keeps it whole.
//! ABI 41: `bale_ui_player_options` is gone; `bale_ui_player_shelf` draws the Options shelf over the controls from the
//! host's model (null JSON closes it) and `bale_ui_player_shelf_picture` gives a chapter thumbnail's file. The player's
//! stats `options` has `tab`, `on_tab`, `focused_item`, `stats_page` ("n/N") and `scroll_epx`.
//!
//! `bale_ui_landing_focused_art(handle, rect)`: the focused card's art at rest (left, top, width, height in epx), S_FALSE
//! when no card has focus; the host anchors its card menu on it.
//!
//! ## The Detail page (ABI 8)
//!
//! What a title's page and that of a requested title are drawn with (ui-pages.md B.1 Detail). Both are pages of ABI 63; of
//! their own they need only the place of a button and focus on it:
//!
//! - `bale_ui_detail_action_rect(handle, index, rect)`: the button at rest (left, top, width and height, each a fraction of
//!   the page's width), S_FALSE when it has no place: the host opens a menu at it.
//! - `bale_ui_detail_focus_action(handle, index)`: focus on a button, without a slide.
//!
//! ## Settings (ABI 12)
//!
//! The page of Settings (ui-pages.md B.2 item 8) for Accounts and Change account: the title, the category column and the
//! focused category's rows, under the host's top bar. The host keeps the accounts, and Back's step out of the page.
//! Settings itself is a `bale_app_*` page.
//!
//! - `bale_ui_settings_open(compositor, container, width, height, scale, assets, assets_length, events, &handle)`.
//! - `bale_ui_settings_set(handle, json)`: `{"title", "categories": [{"label", "lines": [{"kind": "header", "text"} |
//!   {"kind": "row", "label", "value", "chevron", "destructive", "locked", "description"}]}]}`, as they are now; focus
//!   stays where it was as far as it still exists. `"single": true`: one column, no category list (Accounts); focus stays
//!   in the first category's rows, Left does nothing and Up from the first row leaves.
//! - `bale_ui_settings_focus(handle, category, row)`: focus on a category (`row` -1) or its row, without a slide.
//! - `events(kind, first, second, text, length)`: 1 a row chosen (category, row); 2 focus on a category (index, -1, its
//!   label); 3 focus on a row (category, row, its name). Up from the first category and Back from a category are
//!   `bale_ui_key`'s replies.

#![cfg_attr(not(windows), allow(dead_code))]

// Linked for its exports.
use bale_core as _;

#[cfg(windows)]
mod abi;
#[cfg(any(windows, test))]
#[cfg(any(windows, test))]
mod dialog_json;
#[cfg(any(windows, test))]
mod panel_json;
#[cfg(any(windows, test))]
mod toast_json;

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
#[cfg(any(feature = "debug-probes", test))]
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
