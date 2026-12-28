//! Bale's Rust UI library. `layout`, `line`, `access`, `card`, `edit`, `icon`, `rail`, `focus`, `grid`, `input`, `queue` and `log` are plain Rust, tested on Linux;
//! `win` draws them with Windows.UI.Composition visuals and is the only module with `unsafe` code.
//!
//! Pages: Home (`rail`, `win::home`, invented content) and the grid page (`grid`, `win::grid`; ui-pages.md B.2 item 2),
//! which Bale's Watch History uses under the debug switch `rust-grid` (docs/debug-tools.md). The host keeps the server
//! calls and the artwork cache; the grid asks for pictures for the rows on screen plus one row each way, holds no others,
//! and frees everything on close. Shared between them: `card` (badges, status) with `win::card`, and `win::slot`.

pub mod access;
pub mod art;
pub mod avatars;
pub mod avatars_content;
pub mod bar;
pub mod bar_content;
pub mod calendar;
pub mod calendar_content;
pub mod card;
pub mod card_art;
pub mod card_press;
pub mod cascade;
pub mod detail;
pub mod detail_content;
pub mod detail_event;
pub mod detail_keep;
pub mod detail_loading;
pub mod detail_page;
pub mod detail_place;
pub mod detail_rows;
pub mod dialog;
pub mod edit;
pub mod focus;
pub mod grid;
pub mod grid_content;
pub mod home_sections;
pub mod home_sections_content;
pub mod icon;
pub mod input;
pub mod landing;
pub mod landing_content;
pub mod layout;
pub mod line;
pub mod log;
pub mod offline_pill;
pub mod over_page;
pub mod overlay;
pub mod panel;
pub mod pills;
pub mod player;
pub mod player_content;
pub mod profile_menu;
pub mod profiles;
pub mod profiles_content;
pub mod qr;
pub mod queue;
pub mod rail;
pub mod requests;
pub mod settings;
pub mod settings_content;
pub mod shelf;
pub mod shell_content;
pub mod signin;
pub mod signin_content;
pub mod stack;
pub mod status_line;
pub mod text_entry;
pub mod toast;
pub mod trueline;
#[cfg(windows)]
pub mod win;

#[cfg(test)]
mod drawn_tests;
#[cfg(test)]
mod font_tests;
#[cfg(test)]
mod source_constant_tests;
#[cfg(test)]
mod test_spec;
