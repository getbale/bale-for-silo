//! Direct play through HuitzilAV's MKV and MP4 demuxers: they read the film with the same reader as FFmpeg would, and
//! FFmpegInteropX takes their packets. H.264 and HEVC only. What they refuse FFmpeg opens from the same reader. What fails later
//! is mounted once more on FFmpeg's demuxer, and the attempt stays there. `bale-debug.sh packet-source off` leaves it all to
//! FFmpeg, to compare.

use std::sync::Arc;
use std::time::{Duration, Instant};

use bale_core::film_opening::{FfmpegSource, MediaOptions};
use bale_core::film_order::Failure;

use super::parts::{FilmParts, Wants};

impl FilmParts {
    /// Opens the film's packets and tells FFmpegInteropX of them. False: FFmpeg reads the film.
    pub(super) fn read_film_packets(
        &self,
        wants: &Wants,
        plan: &FfmpegSource,
        options: &mut MediaOptions,
    ) -> Result<bool, Failure> {
        let is_wanted = (self.reads.as_ref()).is_some_and(|reads| reads.from_film_packets);
        if !is_wanted {
            return Ok(false);
        }
        let reader = self.reader();
        let Some(file) = reader.as_ref().and_then(|reader| reader.file()) else {
            return Ok(false);
        };
        let start = if plan.opens_at_start {
            wants.opening.window.to
        } else {
            0.0
        };
        let subtitle = wants.subtitles.map(|(stream, _)| stream);
        // A film that the debug server opens by its address has no list.
        let sounds = wants.file.audio.as_ref().map(Vec::len);
        let (film, began) = (Arc::clone(file), Instant::now());
        // A cancel closes the reader, which ends the wait.
        let opened = film.open_packets(
            Duration::try_from_secs_f64(start).unwrap_or_default(),
            subtitle.and_then(|stream| u32::try_from(stream).ok()),
            sounds.and_then(|count| u32::try_from(count).ok()),
        );
        if self.film.cancel.is_cancelled() {
            return Err(Failure::Cancelled);
        }
        let ms = began.elapsed().as_millis();
        match opened {
            Ok(packets) => {
                options.read_packets(packets.api as u64, packets.source as u64);
                let landed = Some(packets.landed_seconds).filter(|seconds| !seconds.is_nan());
                let landed = landed.map_or("unknown".to_owned(), |at| format!("{at:.3}"));
                self.film.log(&format!(
                    "player: film packets open ms={ms} start={start:.3} landed={landed}"
                ));
                Ok(true)
            }
            Err(status) => {
                self.film.log(&format!(
                    "player: film packets refused status={status} ms={ms}; FFmpeg's demuxer reads the film"
                ));
                self.film.refuses_packets();
                Ok(false)
            }
        }
    }
}
