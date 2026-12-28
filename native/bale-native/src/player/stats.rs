//! The figures of the film that plays, for the Options shelf (`bale_app::player_stats`), and for a debug build's statistics.

#[cfg(feature = "debug-probes")]
mod debug;

use std::cell::RefCell;

#[cfg(feature = "debug-probes")]
use bale_app::film_measures::FilmMeasures;
#[cfg(feature = "debug-probes")]
use bale_app::player_stats::debug_pane::Pane;
use bale_app::player_stats::{
    Audio, Bandwidth, MountedFilm, Playing, Sources, Streams, Video, with_measured,
};
use bale_core::film_media::ReaderFigures;
use bale_core::film_opening::StreamKind;
use bale_core::playback_plan::PlaybackPlan;
use bale_core::playback_stats::rows::{ShelfArgs, StatsArgs};
use bale_core::smoothness::NativeSmoothnessSnapshot;

use super::films::{self, Decided};
use super::visit::Visit;
use crate::console;
use crate::film::{self, Figures};

/// What they are read from.
#[derive(Default)]
struct Sourced {
    /// Of the attempt that is under way.
    plan: Option<PlaybackPlan>,
    /// The film that is mounted.
    film: Option<u64>,
    bandwidth: Bandwidth,
    /// As they were read last.
    last: StatsArgs,
    #[cfg(feature = "debug-probes")]
    was_rav1g_withdrawn: bool,
    /// The debug server's rows, as they were read last.
    #[cfg(feature = "debug-probes")]
    pane: Pane,
    #[cfg(feature = "debug-probes")]
    measures: FilmMeasures,
}

#[derive(Default)]
pub struct Statistics(RefCell<Sourced>);

impl Statistics {
    /// An attempt begins, or is over.
    pub fn forget(&self) {
        let mut sourced = self.0.borrow_mut();
        (sourced.plan, sourced.film) = (None, None);
    }

    pub fn take_plan(&self, plan: &PlaybackPlan) {
        self.0.borrow_mut().plan = Some(plan.clone());
    }

    /// This film opens with this plan.
    pub fn mounts(&self, film: u64, plan: &PlaybackPlan) {
        let mut sourced = self.0.borrow_mut();
        sourced.plan = Some(plan.clone());
        if sourced.film.replace(film) != Some(film) {
            sourced.bandwidth.new_film();
        }
    }

    #[cfg(feature = "debug-probes")]
    pub fn note_withdrawn(&self, is_withdrawn: bool) {
        self.0.borrow_mut().was_rav1g_withdrawn = is_withdrawn;
    }

    /// Before its engine closes.
    pub fn unmounts(&self, film: u64) {
        self.0.borrow_mut().film.take_if(|mounted| *mounted == film);
    }

    /// The film that is mounted.
    #[cfg(feature = "debug-probes")]
    pub fn film(&self) -> Option<u64> {
        self.0.borrow().film
    }

    pub fn last(&self) -> StatsArgs {
        self.0.borrow().last.clone()
    }
}

/// The figures as they are now, and what they were read from.
struct Read {
    stats: StatsArgs,
    plan: Option<PlaybackPlan>,
    film: Option<MountedFilm>,
    #[cfg(feature = "debug-probes")]
    number: Option<u64>,
    #[cfg(feature = "debug-probes")]
    decided: Decided,
    #[cfg(feature = "debug-probes")]
    figures: Option<Figures>,
    #[cfg(feature = "debug-probes")]
    smooth: Option<NativeSmoothnessSnapshot>,
}

impl Visit {
    /// The figures for the shelf, if it `shows` them. `samples`: with one more look at the network.
    pub fn read_figures(&self, samples: bool, shows: bool) {
        let read = self.figures_now(samples);
        #[cfg(feature = "debug-probes")]
        if samples {
            self.tell_debug_rows(&read);
        }
        if shows {
            self.give_figures(&self.shelf(read));
        }
    }

    fn figures_now(&self, samples: bool) -> Read {
        let (plan, number) = {
            let sourced = self.statistics.0.borrow();
            (sourced.plan.clone(), sourced.film)
        };
        let decided = number.and_then(|film| self.films.decided(film));
        let figures = number.and_then(film::film).map(|film| film.figures());
        let film = number.map(|number| self.mounted(number, decided.as_ref(), figures.as_ref()));
        let subtitles = self.controls.read(|face| face.subtitles_in_figures());
        let title = self.title.borrow().clone();
        let sources = Sources {
            plan: plan.as_ref(),
            versions: title.versions(),
            film: film.as_ref(),
            is_seeking: self.controls.is_seeking(),
            subtitles: subtitles.as_ref().and_then(Option::as_deref),
        };
        let stats = sources.figures();
        let has_player = film.as_ref().is_some_and(|film| film.playing.is_some());
        let smooth = has_player
            .then(|| self.smoothness(stats.frame_rate))
            .flatten();
        let bandwidth = self.bandwidth(number, samples);
        let stats = with_measured(stats, smooth.as_ref(), bandwidth, (0, 0.0));
        self.statistics.0.borrow_mut().last = stats.clone();
        Read {
            stats,
            plan,
            film,
            #[cfg(feature = "debug-probes")]
            number,
            #[cfg(feature = "debug-probes")]
            decided: decided.unwrap_or_default(),
            #[cfg(feature = "debug-probes")]
            figures,
            #[cfg(feature = "debug-probes")]
            smooth,
        }
    }

    fn mounted(
        &self,
        number: u64,
        decided: Option<&Decided>,
        figures: Option<&Figures>,
    ) -> MountedFilm {
        let is_debug_file = self.request.debug_file.is_some();
        let has_player = self.films.has_player(number);
        let stream = decided.and_then(|film| film.stream);
        MountedFilm {
            is_ffmpeg: decided
                .map(|film| film.route.use_ffmpeg)
                .or(is_debug_file.then_some(false)),
            is_hls: stream == Some(StreamKind::Hls),
            is_forward_only: stream.is_some_and(|stream| stream != StreamKind::File),
            maps_range: decided.is_some_and(|film| film.route.console_tone_map),
            playing: has_player.then(|| Playing {
                media: films::now(number).media,
            }),
            streams: figures.map(streams).unwrap_or_default(),
        }
    }

    fn smoothness(&self, frame_rate: Option<f64>) -> Option<NativeSmoothnessSnapshot> {
        let meter = self.attempts.with(|attempt| attempt.meter.clone())?;
        let mut meter = meter
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        Some(meter.read(film::seconds(), frame_rate))
    }

    /// The meter wants one look a second. In between, and without a film, the last one's result holds.
    fn bandwidth(&self, number: Option<u64>, samples: bool) -> Option<i64> {
        let mut sourced = self.statistics.0.borrow_mut();
        if samples {
            let reader = number.and_then(film::film).and_then(|film| film.reader());
            sourced
                .bandwidth
                .sample(reader.map(|reader| match reader.figures() {
                    ReaderFigures::File(stats) => (stats.downloaded_bytes, stats.download_us),
                    ReaderFigures::Forward(stats) => (stats.downloaded_bytes, stats.download_us),
                }));
        }
        sourced.bandwidth.last()
    }

    fn shelf(&self, read: Read) -> ShelfArgs {
        let mode = console::here().map(console::Console::display_mode_text);
        let sources = Sources {
            plan: read.plan.as_ref(),
            versions: &[],
            film: read.film.as_ref(),
            is_seeking: false,
            subtitles: None,
        };
        #[cfg(feature = "debug-probes")]
        let hdr_output = Some(self.debug_hdr_output(&sources, &read.decided));
        #[cfg(not(feature = "debug-probes"))]
        let hdr_output = sources.hdr_output();
        // An attempt that is over leaves its last figures to be read.
        let stats = if read.plan.is_some() || read.film.is_some() {
            read.stats
        } else {
            self.statistics.last()
        };
        sources.shelf(stats, mode.unwrap_or_default(), hdr_output)
    }
}

fn streams(figures: &Figures) -> Streams {
    let film::Streams { video, audio } = &figures.streams;
    Streams {
        video: video.as_ref().map(|video| Video {
            codec: video.codec.clone(),
            decoder: video.decoder.to_owned(),
            width: video.width,
            height: video.height,
            frames_per_second: video.frames_per_second,
        }),
        audio: audio.as_ref().map(|audio| Audio {
            codec: audio.codec.clone(),
            decoder: audio.decoder.to_owned(),
            channels: audio.channels,
        }),
        packets: figures.packets.clone(),
    }
}
