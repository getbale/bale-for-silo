//! Bale's Rust UI library. `layout`, `access`, `card`, `edit`, `icon`, `rail`, `focus`, `grid`, `input`, `queue` and `log` are plain Rust, tested on Linux;
//! `win` draws them with Windows.UI.Composition visuals and is the only module with `unsafe` code.

pub mod access;
pub mod card;
pub mod edit;
pub mod focus;
pub mod grid;
pub mod icon;
pub mod input;
pub mod layout;
pub mod log;
pub mod queue;
pub mod rail;
#[cfg(windows)]
pub mod win;
