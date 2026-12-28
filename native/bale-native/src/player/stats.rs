//! The figures of the film that plays, for the Options shelf (`bale_app::player_stats`), and for a debug build's statistics.

use std::cell::RefCell;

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
    /// The debug server's, as they were read last.
    #[cfg(feature = "debug-probes")]
    rows: Vec<(String, String)>,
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

    /// The debug server's rows, completed with what only the host knows.
    #[cfg(feature = "debug-probes")]
    pub fn take_rows(&self, rows: Vec<(String, String)>) {
        self.0.borrow_mut().rows = rows;
    }

    #[cfg(feature = "debug-probes")]
    pub fn rows(&self) -> Vec<(String, String)> {
        self.0.borrow().rows.clone()
    }

    #[cfg(feature = "debug-probes")]
    pub fn note_withdrawn(&self, is_withdrawn: bool) {
        self.0.borrow_mut().was_rav1g_withdrawn = is_withdrawn;
    }

    /// Before its engine closes.
    pub fn unmounts(&self, film: u64) {
        self.0.borrow_mut().film.take_if(|mounted| *mounted == film);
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

#[cfg(feature = "debug-probes")]
mod debug {
    use bale_app::player_host::Ask;
    use bale_app::player_host::debug::Figures as DebugFigures;
    use bale_app::player_stats::debug_rows::{
        self, Av1, DebugReadings, DebugRow, EngineFrames, debug_rows, reads_line,
    };

    use super::*;
    use crate::abi::debug_server::media::decoder_log;

    impl Visit {
        /// As the figures have it, without another look at the network.
        pub fn frame_rate(&self) -> Option<f64> {
            self.figures_now(false).stats.frame_rate
        }

        pub(super) fn debug_hdr_output(&self, sources: &Sources<'_>, decided: &Decided) -> String {
            let (is_pretended, removes_stage) = self
                .attempts
                .with(|attempt| {
                    let settings = &attempt.settings;
                    let removes_stage = settings.overrides.removes_stage();
                    (settings.claims.pretends_hdr, removes_stage)
                })
                .unwrap_or_default();
            let maps_range = decided.route.console_stage() && !removes_stage;
            debug_rows::hdr_output(sources, is_pretended, maps_range)
        }

        /// How the picture of the plan that plays leaves the console.
        pub fn hdr_output(&self) -> String {
            let plan = self.statistics.0.borrow().plan.clone();
            let sources = Sources {
                plan: plan.as_ref(),
                versions: &[],
                film: None,
                is_seeking: false,
                subtitles: None,
            };
            self.debug_hdr_output(&sources, &self.mounted_decision())
        }

        /// The switch pretends an HDR display, which changes that.
        pub fn log_pretended_hdr(&self) {
            let output = self.hdr_output();
            self.host.write(&format!("player: HDR output: {output}"));
        }

        /// The film that is mounted is AV1.
        pub fn plays_av1(&self) -> bool {
            self.mounted_decision().route.video_codec.as_deref() == Some("av1")
        }

        fn mounted_decision(&self) -> Decided {
            let film = self.statistics.0.borrow().film;
            film.and_then(|film| self.films.decided(film))
                .unwrap_or_default()
        }

        pub fn log_reads(&self, film: u64) {
            let reader = film::film(film).and_then(|film| film.reader());
            if let Some(ReaderFigures::File(stats)) = reader.map(|reader| reader.figures()) {
                self.host.write(&reads_line(&stats));
            }
        }

        /// The page completes them.
        pub(super) fn tell_debug_rows(&self, read: &Read) {
            let film = read.number;
            let waits = film.map(|film| self.films.waits(film)).unwrap_or_default();
            let stats = StatsArgs {
                buffering_count: waits.0,
                buffering_seconds: waits.1,
                ..read.stats.clone()
            };
            let rows = debug_rows(&stats, read.film.as_ref(), self.debug_readings(read));
            self.tell_rows(read, &rows);
        }

        fn tell_rows(&self, read: &Read, rows: &[DebugRow]) {
            // The host completes them (`bale_player_debug_rows`). One that has nothing to add leaves them so.
            let known = |row: &DebugRow| {
                let value = row.1.as_deref().unwrap_or("unavailable");
                (row.0.to_owned(), value.to_owned())
            };
            self.statistics.take_rows(rows.iter().map(known).collect());
            let film = read.film.as_ref();
            let has_source = film.is_some_and(|film| film.streams.is_known());
            self.host.ask(&Ask::Figures(DebugFigures {
                rows,
                film: read.number.unwrap_or(0),
                reader: match film {
                    Some(film) if film.is_ffmpeg == Some(true) => "ffmpeg",
                    Some(film) if film.is_hls => "hls",
                    _ => "native",
                },
                has_opened: read.number.is_some_and(|film| self.films.has_opened(film)),
                has_started: self.controls.has_started(),
                has_source,
            }));
        }

        fn av1(&self, read: &Read) -> Av1 {
            let unusable = console::here().filter(|console| !console.is_rav1g_usable());
            let decided = &read.decided;
            let is_active = || read.number.map(|film| films::now(film).is_rav1g);
            let figures = read.figures.as_ref();
            let gpu_engine = figures.and_then(|figures| figures.gpu_engine);
            let is_av1 = decided.route.video_codec.as_deref() == Some("av1");
            let wants_rav1g = self
                .attempts
                .with(|attempt| attempt.settings.claims.asks_rav1g());
            let verdict = figures.and_then(|figures| figures.verdict);
            Av1 {
                wants_rav1g: wants_rav1g.unwrap_or(true),
                is_software: decided.is_software && is_av1,
                is_rav1g: decided.is_rav1g,
                library: unusable.map(|console| console.rav1g_detail().to_owned()),
                gpu_engine: gpu_engine.or_else(|| is_active().filter(|_| decided.is_rav1g)),
                verdict: verdict.map(str::to_owned),
                was_withdrawn: self.statistics.0.borrow().was_rav1g_withdrawn,
                said: decoder_log().rav1g(),
            }
        }

        fn debug_readings(&self, read: &Read) -> DebugReadings {
            let film = read.number.and_then(film::film);
            let frames = film.as_ref().map(|film| {
                let now = film.moment();
                EngineFrames {
                    rendered: now.frames_rendered,
                    dropped: now.frames_dropped,
                    corrupted: now.frames_corrupted,
                    frames_per_second: now.frames_per_second,
                    delay: now.frame_delay,
                }
            });
            let reader = film.and_then(|film| film.reader());
            let reads = reader.and_then(|reader| match reader.figures() {
                ReaderFigures::File(stats) => {
                    let gives_parts = reader.file().is_some_and(|file| file.supports_ranges());
                    Some((stats, gives_parts))
                }
                ReaderFigures::Forward(_) => None,
            });
            let probes = read.figures.as_ref().map(|figures| figures.probes.clone());
            let probes = probes.unwrap_or_default();
            let tuning = self
                .attempts
                .with(|attempt| attempt.settings.tuning.clone());
            let tuning = tuning.unwrap_or_default();
            let sources = Sources {
                plan: read.plan.as_ref(),
                versions: &[],
                film: read.film.as_ref(),
                is_seeking: false,
                subtitles: None,
            };
            let mode = console::here().map(console::Console::display_mode_text);
            DebugReadings {
                frames,
                smoothness: read.smooth,
                reads,
                read_ahead: probes.read_ahead,
                stream_reads: probes.stream_reads,
                hdr_support: probes.hdr_support.map(str::to_owned),
                overrides: [tuning.decoder, tuning.tone_map, tuning.color_info],
                hdr_output: self.debug_hdr_output(&sources, &read.decided),
                display_mode: mode.unwrap_or_default(),
                decoder: decoder_log().counts(),
                av1: self.av1(read),
            }
        }

        /// What was measured of the last film doesn't count for the next: the plan's own figures come first.
        pub fn reset_debug_rows(&self) {
            let plan = self.statistics.0.borrow().plan.clone();
            let sources = Sources {
                plan: plan.as_ref(),
                versions: &[],
                film: None,
                is_seeking: false,
                subtitles: None,
            };
            let read = Read {
                stats: sources.figures(),
                plan: None,
                film: None,
                number: None,
                decided: Decided::default(),
                figures: None,
                smooth: None,
            };
            let read = Read { plan, ..read };
            self.tell_debug_rows(&read);
        }
    }
}
