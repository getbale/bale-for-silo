//! The Windows backend: Windows.UI.Composition visuals, Direct2D/DirectWrite text and WIC pictures.

pub mod accent;
pub mod avatars;
pub mod backbar;
pub mod calendar;
pub mod calendar_day;
pub mod calendar_picker;
mod caption;
mod card;
pub mod detail;
pub mod dialog;
pub mod entry;
mod explore;
mod field;
pub mod fields;
mod gap_words;
mod gfx;
pub mod grid;
pub mod ground;
#[cfg(feature = "debug-probes")]
pub mod home;
pub mod home_sections;
pub mod landing;
mod mark;
mod motion;
#[cfg(feature = "debug-probes")]
pub mod narrator;
pub mod over_page;
pub mod overlay;
pub mod page_fade;
pub mod panel;
mod people;
mod pictures;
pub mod pieces;
pub mod player;
pub mod profilemenu;
pub mod profiles;
mod round;
mod rows;
#[cfg(feature = "debug-probes")]
pub mod sample;
#[cfg(feature = "debug-probes")]
mod search;
pub mod settings;
mod shelf;
pub mod shell;
#[cfg(feature = "debug-probes")]
pub mod shell_stats;
pub mod signin;
mod slot;
pub mod status_line;
mod system;
mod text;
pub mod toast;
pub mod topbar;

pub use gfx::{live_surfaces, shared_counts};
pub use pictures::workers as picture_workers;
pub use system::{
    GpuMemory, Memory, UiThread, end_process, ms_since_process_start, process_created_unix_ms,
};
