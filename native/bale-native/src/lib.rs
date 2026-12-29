//! Bale's pages, player and debug server as one library: native/bale-xbox, the program, takes it as a crate (`program`).
//! It also has a C interface, made for the app in C# that Bale was before; nothing calls that any more. It holds
//! bale-core, whose exports (`bale_core_*`, `native/bale-core/src/abi*.rs`) pass through unchanged, and this crate's own
//! exports (`bale_ui_*`, Windows only): the pages of bale-ui, to which a host gives a container visual and its keys;
//! and `bale_app_*` (Windows only), the pages whose logic is bale-app's (ABI 63).
//!
//! The C ABI of the pages:
//!
//! - Every call but `bale_ui_abi_version` and `bale_ui_free` comes from the XAML UI thread, which owns the pages.
//! - A handle is a number, not a pointer. It goes stale when its page closes, and calls with a stale or foreign one
//!   change nothing: closing twice is safe.
//! - Results are HRESULTs, negative on failure; `bale_ui_key`'s is one of [`Reply`] when not negative.
//! - The two WinRT pointers are borrowed for the call. The page holds its own references, and drops them, its visuals,
//!   its graphics device and its threads' work when it closes.
//! - Panics stop at the boundary, and end the page alone (`E_UNEXPECTED`).
//! - The pages of bale-app are in one window (ABI 84), which the player's controls and the debug server's Home
//!   (`bale_ui_open`) are beside;
//!   ABI 19 adds the player controls
//!   (`bale_ui_player_open`, `_set`, `_show`, `_progress`, `_focus`), ABI 20 its track menus (`bale_ui_player_menu`);
//!   `bale_ui_key`, `bale_ui_focus`, `bale_ui_resize`, `bale_ui_suspend`, `bale_ui_resume`, `bale_ui_stats` and
//!   `bale_ui_close` take any of them.
//! - ABI 6: `bale_ui_set_accent(handle, argb)` gives any page the viewer's accent (Settings › Appearance › Accent
//!   colour, or high contrast's system colour); the host sends it after opening and on every change. Before it, a
//!   page draws with `color::ACCENT_FALLBACK`.
//! - ABI 7: `bale_ui_trueline(handle, &text, &length)` gives the open landing or grid page at rest as Trueline screen
//!   JSON (Trueline's README, "A screen"; epx from the screen's top left), freed with `bale_ui_free`. E_NOTIMPL for
//!   Home; S_FALSE before the page is built. ABI 8 adds the Detail page to it.
//!
//! ABI 44 adds Request Detail to the Detail page's JSON: the action kinds `request`, `requesting`, `request-again`,
//! `open`, `status` (unfocusable, with `icon` `clock`, `download` or `info`), `cancel` and `follow` (`on`), and the hero's
//! `alert`.
//! ABI 47 adds independent passive surfaces drawn from the host overlay model.
//! ABI 48 adds text fields that Rust draws and edits; `bale_ui_key` gives the focused field each key first.
//! ABI 49 adds the toast (ui-components B.3 item 6; `toast_abi.rs`: `bale_ui_toast_open`, `_show`, `_clear`, `_close`)
//! and `bale_ui_bar_toast_room`, where the toast goes in the Rust top bar.
//! ABI 50 adds the Detail action `"coming-soon"` (ui-pages B.1, decisions #41): the white, labelled pill in Play's
//! place with no icon, progress or time left; it takes focus and Select does nothing.
//! ABI 56: `bale_ui_player_menu` and the player's menu events (5, 6) are gone; the host opens Audio and Subtitles in
//! the shared menu panel (ui-components §B.3 item 3), hung from `bale_ui_player_button_rect`. The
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
//! ABI 68: the landings too, and `bale_ui_landing_*` are gone. `bale_ui_suspend` and `bale_ui_resume` also stop and start what a page follows on the server.
//!
//! ABI 69: a title's page too, and `bale_ui_detail_open`, `_set`, `_set_top`, `_set_state` and `_picture` are gone.
//! `bale_app_title(app, id, length)`: the title with this id that the page gave the player, as a page of bale-core, freed with
//! `bale_core_page_free`; null when it gave none.
//!
//! ABI 70: a page of bale-app has its own text fields, and `bale_ui_key` tells such a page of keys that its field, or a button
//! beside what is drawn, has focus for. Who's watching, a profile's form and its pictures are pages of ABI 63 too, and
//! `bale_ui_profiles_*` and `bale_ui_pictures_*` are gone.
//!
//! ABI 71: `bale_core_settings_known` and `bale_core_settings_forget` give the player in C# the settings the session
//! remembers. Settings and Customize Home are `bale_app_*` pages: `bale_ui_home_sections_*`, `bale_ui_settings_choice`,
//! `_choice_close`, `_accent` and `_accent_back` are gone. A menu that a page asks for says `closes_on_left` and
//! `beside_rows`, and its rows `heading` and `destructive`.
//!
//! ABI 72: `bale_app_create` takes a null session for a page before anyone is signed in. Settings › Accounts, Change account
//! and sign-in are `bale_app_*` pages, and `bale_ui_settings_*`, `bale_ui_signin_*` and `bale_ui_field_*` (the text fields
//! of a page of the host's own) are gone. A question that a page asks can have a third button (`alternative`) and a text
//! that `scrolls`. The calls `saved_servers.requires_http_approval` and `.approve_http` take the server.
//!
//! ABI 79: one layer over every page has what opens there (`app_abi/overlays_abi.rs`): `bale_app_overlays_open`, `_ask`,
//! `_key` and `_describe`. A page asks it itself, so its host hears of neither the question nor the answer. `bale_ui_toast_*`
//! and `bale_ui_dialog_*` are gone, and `bale_ui_detail_action_rect` with the host's own menus. The menu of a card is the
//! page's and the layer's too: `bale_ui_key` tells the page of Select and Menu on a card, and `bale_ui_landing_focused_art`,
//! `bale_app_menu_card`, `bale_app_card_menu` and `bale_ui_panel_*` are gone.
//!
//! ABI 80: the player's subtitles, closed captions and picture subtitles are Rust (`bale_ui_subtitles_*`, `subtitles_abi.rs`),
//! which draws them through bale_gpu.dll itself. The page tells them its mounts, its clock and the viewer's picks.
//!
//! ABI 81: the shell over a root page is a `bale_app_*` page too, in a container of its own beside
//! the root page's: its bar, the menus of the bar and what they do. `bale_app_back` tells it of Back before the page under
//! the bar and after it. `bale_ui_bar_*`, `bale_ui_menu_*` and `bale_ui_pieces_*` are gone with the host's own bar.
//! ABI 82: what lies over the film and takes the viewer's keys is Rust (`bale_player_*`, `player_abi/`). The page opens a face
//! for each visit, tells it what happens to the film and does what it asks for. `bale_ui_player_*` are gone: the drawn layer
//! is opened with `bale_player_open_layer`, and its text and lists no longer go through the host.
//! ABI 90: the film itself is Rust (`bale_film_*`, `film_abi.rs`): its reader, FFmpegInteropX, the media engine, the system's
//! media controls and the order in which they open and close. The page asks for a film by its number and hears of it in notices.
//! ABI 91: `bale_film_reading` says whether a file's server gives any part of it. The page plays its films through them.
//!
//! ABI 34: bale_ui_close(handle, transition) leaves the last grid, landing or Detail visual
//! on the outgoing host until XAML unloads it when transition is nonzero.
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
//! ## The Detail page (ABI 8)
//!
//! What a title's page and that of a requested title are drawn with: ui-pages.md B.1 Detail. Both are pages of ABI 63.
//!
//! ABI 83: what stands over a page is drawn here too: Bale's start screen, an error or a warning with Retry, a notice, and that
//! the page couldn't be drawn at all. `bale_app_open` answers S_FALSE for that, and the page's bar is there; `open_again` asks
//! the host to close it and open it. `bale_app_fail_opens` (debug server) makes it so.
//!
//! ABI 84 adds the one window that all of it is in, with the way between the pages (`app_abi/window/abi.rs`):
//! `bale_app_window_*`. `bale_ui_close` leaves the last frame of any page but the player's.
//!
//! ABI 85: that window is all there is, and the host makes, opens and closes no pages itself. ABI 86: `bale_app_create`,
//! `_open`, `_over_shell`, `_back`, `_free`, `bale_app_overlays_key`, `bale_ui_return_slot` and `bale_ui_artwork_pending` are
//! gone. What ABI 63 to 83 say of them is how it was. ABI 87: `bale_ui_surface_set` takes an error only.
//!
//! ABI 110: who is signed in is decided here (`app_abi/window/session.rs`), and the host's player follows it
//! (`bale_core_app_client`): `bale_app_window_session` is gone. ABI 111: `bale_app_window_system` takes what the system says of
//! the app, instead of `bale_app_window_power` and `_foreground`; `bale_app_window_is_away` tells whether it has left.
//! ABI 112: `bale_app_window_network_changed` and `_film` are for the connection to the server, which is read and tested here
//! (`app_abi/window/connection.rs`).
//! ABI 113: the film's exports (`film_abi.rs`: `bale_film_*`) join it. `bale_film_open` takes a ContainerVisual, which the
//! film fills. What a film and the player's controls do by themselves has no export any more: `bale_video_output_guard_*`,
//! `bale_core_delivery_*`, `bale_core_trace_*`, `bale_core_hold_scan_*`, `bale_core_remote_key_action`,
//! `bale_core_chapters_target`, and of `bale_core_smoothness_*` all but `_create`, `_read` and `_destroy`.
//! ABI 114: what this console decodes, shows and passes on as sound, and what the app is to a server, is found out here
//! (`console_abi.rs`: `bale_console_*`). The window needn't ask for it any more, and `bale_app_window_pressed` says that a key
//! goes down. ABI 115: what the pages get of this Xbox is asked of Windows here too: the region, the accent and high contrast,
//! what is kept for them, the network, the pictures' folder, links and QR codes. `bale_ui_set_accent`,
//! `bale_app_window_colours`, `bale_app_window_network_changed`, `bale_core_pictures_open` and `_trim` are gone.
//! ABI 116: a visit to the player is Rust from its first request to its last (`bale_player_*`, `player/`). The page hands over its
//! elements, its keys and the app's life, and does what the player asks it for. `bale_film_*` is left with the picture's size and
//! what the debug server reads; `bale_ui_subtitles_*`, `bale_ui_surface_*` and `bale_app_title` are gone. The player asks the console
//! itself, the network included: `bale_console_is_known`, `_wait` and `_read_sound_output` are gone, and `bale_console_begin` isn't told how to ask
//! whether a film runs. So are bale-core's exports for the old page (`bale_core_buffering_*`, `_signals_*`, `_seek_*`,
//! `_seek_watchdog_*`, `_start_budget_*`, `_throughput_*`, `_smoothness_*` and others).
//! ABI 117: the window keeps no setting at the host any more, nor tells it of the connection: `attach` only names the page, and
//! `match_xbox_captions`, `connection` and `read_playback_settings` are gone from what it asks. The debug server gets what is known of
//! the connection as text (`bale_app_window_describe_connection`). bale-core's calls `storage.read_setting`, `storage.write_setting` and
//! `storage.journal_path` are gone.
//! ABI 118: `bale.log` is written here (`app_log.rs`), and C# writes to it with `bale_app_log_write`. So neither `bale_console_begin`
//! nor `bale_player_open` is given a function for lines any more, and bale-core's `bale_core_log_*` are gone.
//! ABI 119: the debug server listens, reads and answers here (`debug_server/`, `bale_debug_server_start`). What isn't answered in Rust goes
//! to the host, which answers by number (`bale_debug_server_answer`).
//! ABI 120: the debug server presses keys and says what is on screen itself. It hears of the pages, the player and the keys here, and only
//! of Back from the host (`bale_debug_server_note_back`); the host completes the player's figures (`bale_player_debug_rows`).
//! ABI 121: the debug server goes home, to a title and into a film itself, and has `network-limits`: `bale_player_debug_settings` leaves
//! it out. The host only says what a file is that plays without a server (`bale_player_debug_probed` takes its facts);
//! `bale_player_debug_prepare` and `bale_ui_detail_focus_action` are gone.
//! `bale_core_pictures_stats` and `_clear` are gone.
//! ABI 122: the debug server has the player do things itself, and has the switches `delivery`, `packet-source`, `start-budget` and
//! `seek-watchdog`: `bale_player_debug_settings` leaves them out, `bale_player_debug_command` is gone, and the page isn't asked for a
//! hang any more nor told what a command came to.
//! ABI 123: the debug server reads what is drawn, and shows, fails and measures things itself (`debug_server/stage.rs`), so these are
//! gone: `bale_ui_stats`, `bale_ui_trueline`, `bale_app_describe`, `_overlays_describe`, `_shell_stats`, `_shell_fail`, `_fail_opens`,
//! `_fail_next_call`, `bale_app_window_describe`, `_test_connection` and `_describe_connection`. `bale_debug_server_measure` is for the
//! host's sample of Home, and `bale_player_debug_read` only has the subtitles left: `bale_player_debug_read_subtitles`.
//! ABI 124: the host has no session any more, not even for the debug server: `bale_core_app_client`, the window's `session`, the
//! console's `identity` and the calls `app.known` and `look.known` are gone.
//! ABI 125: the debug server has the switches of a film's decoders and picture, and reads FFmpeg's log: `bale_player_debug_settings`
//! only has the host's three left, the console has no call for the AV1 decoder (`HostCalls`) and no questions about rav1g.dll, and the
//! page isn't told of rav1g or of a film's smoothness.
//! ABI 126: the debug server measures memory, threads and the window's delay: `bale_debug_server_probe` lets the host's probes share its
//! gate, `bale_core_debug_heap_bytes` and the console's question `is_rav1g_warm` are gone.
//! ABI 127: what is measured of a film is read, kept and shown here (`film/frame_reader.rs`, `player/stats/debug.rs`), and the debug server
//! draws subtitles by hand itself. The page isn't asked for any of it any more, and these are gone: `bale_film_figures`,
//! `bale_film_clock`, `bale_player_debug_pane`, `_rows`, `_subtitles` and `_read_subtitles`. The host has `bale_debug_server_rows`,
//! `_hide_rows` and `_frame_trace` for the two commands that are still its own, and `bale_debug_server_start` takes a function that
//! reads what .NET's garbage collector did. `bale_core_frames_add_snapshot`, `_snapshot_for`, `_describe` and `_reset_trace` are gone.
//! ABI 128: the player finds out itself what a file is that plays without a server (`film/file_probe.rs`): `bale_film_read_bytes`,
//! `bale_film_file_length`, `bale_player_debug_probed` and `_refused` are gone.
//! ABI 129: the debug server has the statistics' rows, the late pictures and the memory probe itself: `bale_debug_server_rows`,
//! `_hide_rows` and `_frame_trace` are gone, and `bale_debug_server_probe` has no third question.

#![cfg_attr(not(windows), allow(dead_code))]

// Linked for its exports.
use bale_core as _;

#[cfg(windows)]
mod abi;
#[cfg(windows)]
mod app_log;
#[cfg(any(windows, test))]
mod busy;
#[cfg(any(windows, test))]
mod console;
#[cfg(any(windows, test))]
mod film;
#[cfg(any(windows, test))]
mod gpu_layer;
#[cfg(windows)]
mod gpu_library;
#[cfg(any(all(windows, feature = "debug-probes"), all(test, not(windows))))]
mod gpu_probes;
#[cfg(windows)]
pub use abi::program;

/// What became of a key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum Reply {
    /// Not one of the page's keys.
    NotHandled = 0,
    /// The page's, edges included, so that XAML moves no focus for it.
    Handled = 1,
    /// Up at the top of the page: the host may take focus.
    LeaveUp = 2,
    /// Back with nothing left to go back to on the page: the host goes back.
    LeaveBack = 3,
    /// Select on the page's Back: the host goes back, as for the Back key.
    GoBack = 4,
}

#[cfg(windows)]
impl Reply {
    /// What an export said. A failure: the page had no use for the key.
    fn of(code: i32) -> Self {
        [Self::Handled, Self::LeaveUp, Self::LeaveBack, Self::GoBack]
            .into_iter()
            .find(|reply| *reply as i32 == code)
            .unwrap_or(Self::NotHandled)
    }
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
