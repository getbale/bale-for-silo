//! The film itself: what belongs to one mount, by its number. The host asks for it on the UI thread and never waits; each
//! film has a thread of its own ([`worker`]) that opens, plays and closes it.

pub mod gpu;
pub mod holders;
pub mod notice;

#[cfg(windows)]
mod config;
#[cfg(windows)]
mod controls;
#[cfg(windows)]
mod device;
#[cfg(windows)]
mod engine;
#[cfg(windows)]
pub mod ffmpeg_log;
#[cfg(test)]
mod ffmpeg_log_tests;
#[cfg(windows)]
mod figures;
#[cfg(all(feature = "debug-probes", any(windows, test)))]
pub mod file_probe;
#[cfg(windows)]
mod film_packets;
#[cfg(all(windows, feature = "debug-probes"))]
mod frame_reader;
#[cfg(windows)]
mod helper;
#[cfg(all(windows, feature = "debug-probes"))]
mod media_type;
#[cfg(windows)]
mod parts;
#[cfg(windows)]
mod picture;
#[cfg(windows)]
mod playing;
#[cfg(all(windows, feature = "debug-probes"))]
mod probes;
#[cfg(windows)]
mod running;
#[cfg(windows)]
mod shared;
#[cfg(windows)]
mod sound;
#[cfg(windows)]
mod source;
#[cfg(windows)]
mod worker;

#[cfg(windows)]
mod films;
#[cfg(windows)]
pub use figures::{Figures, Streams};
#[cfg(windows)]
pub use films::{Film, OpenRequest, Screen, close, create, film};
#[cfg(windows)]
pub use parts::Reads;
#[cfg(all(windows, feature = "debug-probes"))]
pub use probes::Tuning;
#[cfg(all(windows, feature = "debug-probes"))]
pub use shared::performance_counter;
#[cfg(windows)]
pub use shared::{Closed, Listener, Moment, Pointer, seconds};
