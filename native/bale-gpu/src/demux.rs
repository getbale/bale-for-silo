//! Container demuxers (`bale_demux_*`, `include/bale_demux.h`, ABI 1): Bale's own Rust replacement for
//! libavformat's demuxers, called by the FFmpegInteropX fork instead of `av_read_frame`.
//!
//! Layers:
//! - [`io`] holds the caller's positional `read_at` source ([`io::Source`]), the buffered [`io::Reader`] that never
//!   reads backwards on a forward-only source, the caller's packet allocator ([`io::PacketAlloc`]), the limits
//!   and counters. Shared by every container.
//! - [`demuxer`] holds the container-neutral [`demuxer::Demuxer`] trait, its packet/track/format types and the
//!   container registry. A container module implements the trait; nothing above it knows the container.
//! - [`handle`] is what one `bale_demux_open` handle holds: the demuxer, its IO context and a queue of packets
//!   read ahead for start times, `bale_demux_video_params` and `bale_demux_audio_params` (handed out later by
//!   `read_packet`, never read twice).
//! - [`audio_params`] reads audio codec headers for `bale_demux_audio_params`.
//! - [`mkv`] is Matroska/WebM (the first container); [`ts`] adapts the MPEG-TS/M2TS demuxer (`crate::demux_ts`).
//! - [`ffi`] is the C ABI (`#[repr(C)]` structs and `extern "C"` exports).
//!
//! Output follows FFmpeg's demuxers as the wrapper sees them; the rules were measured with ffprobe 9.0.2 and,
//! since 2026-12, FFmpeg 9.1 (74e43935, the wrapper's build) on synthetic fixtures and real files. For the 9.1
//! rules (durations, seek direction and timestamp search, parser cuts) libavformat's source was read to learn
//! the behaviour; no FFmpeg code was copied or translated. Since 2026-12-10 new work uses only the specifications and
//! black-box runs (ffprobe, programs linked against libavformat's public API); no FFmpeg source is read.

pub mod audio_params;
pub mod demuxer;
pub mod ebml;
pub mod ffi;
pub mod handle;
pub mod io;
pub mod mkv;
pub mod ts;

#[cfg(test)]
mod tests;
