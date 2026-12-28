//! What Bale's pages load, remember and do on a key (docs/rust-app-plan.md). native/bale-core has their requests and data,
//! native/bale-ui draws them.
//!
//! A page is a state with one function: an event goes in (a key's outcome, an answer, a timer), and what is to be done
//! comes out (draw this, read that, open that page). Nothing here calls Windows or waits for anything, so every rule is
//! tested on Linux. native/bale-native runs the pages: it draws, reads and tells the host.

pub mod accounts_page;
pub mod back_bar;
pub mod calendar_page;
pub mod card_grid;
pub mod card_menu;
pub mod card_play;
pub mod cards;
pub mod change_account_page;
pub mod coming_back;
#[cfg(any(test, feature = "debug-probes"))]
pub mod debug_server;
pub mod detail_cards;
mod drawn_focus;
pub mod failure_text;
#[cfg(any(test, feature = "debug-probes"))]
pub mod film_measures;
pub mod grid_page;
pub mod home_sections_page;
pub mod host;
pub mod in_session;
pub mod landing_cards;
pub mod landing_page;
mod landing_rows;
pub mod media;
pub mod navigation;
pub mod over_page;
pub mod overlays;
pub mod page;
pub mod person_page;
pub mod player_face;
pub mod player_flow;
pub mod player_host;
pub mod player_start;
pub mod player_stats;
pub mod profile_editor_page;
pub mod profile_faces;
pub mod profile_picture_page;
pub mod profiles_page;
pub mod program;
mod qr_code;
pub mod reading;
mod request_texts;
pub mod request_title_page;
pub mod requests_page;
pub mod saved_accounts;
pub mod search_page;
pub mod session_calls;
pub mod settings_page;
pub mod shell;
pub mod sign_in_page;
pub mod text_fields;
pub mod title_page;
pub mod window;

#[cfg(test)]
mod test_spec;
#[cfg(test)]
mod test_visit;
