//! The player's subtitles: what the plan has the client draw, and how it comes to the screen. Text files are fetched with
//! their fonts and drawn at the film's clock, pictures come from the file that plays or from the server window by window,
//! and closed captions are found in the video itself.
//!
//! A failure here never stops the film: it goes on without subtitles. Nothing says an address, a text or a font's name.

pub mod address;
pub mod clock;
pub mod drawn;
pub mod layout;
#[cfg(test)]
mod tests;
