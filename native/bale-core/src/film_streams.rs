//! What FFmpegInteropX and the engine found in a film, held against what its plan promised: the decoders, the Dolby Vision
//! base layer and the audio track.

mod audio;
mod decoders;
mod engine_track;

pub use audio::{Heard, OpeningAudio, Pick, SourceAudio, Wanted, opening_track, pick, unfed};
pub use decoders::{DecodedBy, Decoders, FoundVideo};
pub use engine_track::EngineTrack;

#[cfg(test)]
mod tests;
