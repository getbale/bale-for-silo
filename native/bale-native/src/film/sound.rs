//! Which of the source's tracks the engine plays.

use std::ffi::c_void;
use std::sync::{Arc, OnceLock};

use bale_core::ffmpeginteropx_bindings::FFmpegMediaSource;
use bale_core::film_order::Failure;
use bale_core::film_streams::{Heard, OpeningAudio, Pick, Wanted, opening_track, pick, unfed};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadPackagedLibrary};
use windows_core::{s, w};

use super::engine::Tracks;
use super::notice::{News, Picked};
use super::parts::{FilmParts, NOT_NOW, Wants, address};
use super::shared::Shared;
use super::source::audio_tracks;
use super::worker::Command;

const NO_TRACK: Failure = Failure::Audio {
    decoder_unsupported: false,
};

impl FilmParts {
    /// The engine lists a Dolby Vision film's streams as the source does, and may have chosen the other one.
    pub fn select_picture(&mut self) -> Result<(), Failure> {
        let Some(base_layer) = self.base_layer else {
            return Ok(());
        };
        let streams = self.video_streams()?;
        let videos = self.tracks()?.video;
        if videos.len() != streams.len() {
            return Err(Failure::Unplayable(
                "The DV7 video tracks could not be mapped.",
            ));
        }
        let index = streams.iter().position(|stream| *stream == base_layer);
        let index = index.ok_or(Failure::Unplayable("The DV7 base layer is unavailable."))?;
        if self.select(index, |tracks| &tracks.video) {
            Ok(())
        } else {
            Err(Failure::Unplayable(
                "The DV7 base layer could not be selected.",
            ))
        }
    }

    pub fn select_sound(&mut self, wants: &Wants) -> Result<(), Failure> {
        let question = &wants.question;
        let planned = question.planned_audio();
        #[cfg(feature = "debug-probes")]
        if question.is_original() && planned.is_none() && wants.tuning.is_debug_file {
            // It has no catalog that could name a track.
            self.film
                .log("player: debug file keeps the default audio stream");
            return Ok(());
        }
        let wanted = if question.is_original() {
            Wanted::Original {
                planned,
                catalog: wants.file.audio.as_deref(),
            }
        } else {
            Wanted::Package {
                ordinal: wants.opening.route.audio_ordinal,
                has_audio: wants.file.audio.as_ref().is_some_and(|a| !a.is_empty()),
            }
        };
        let OpeningAudio { select, is_certain } =
            self.heard(|heard| opening_track(heard, wanted))??;
        let Some(index) = select else { return Ok(()) };
        if !self.select(index, |tracks| &tracks.audio) && is_certain {
            return Err(NO_TRACK);
        }
        self.film.refresh();
        Ok(())
    }

    /// The viewer picked a track of the file. The answer may have to wait for FFmpegInteropX.
    pub fn choose_audio(&mut self, planned: i64) {
        if let Some(picked) = self.pick(planned) {
            self.film.tell(News::Audio(picked));
        }
    }

    fn pick(&mut self, planned: i64) -> Option<Picked> {
        let went = self.with_wants(|parts, wants| {
            if !wants.question.is_original() {
                return Err(NO_TRACK);
            }
            let catalog = wants.file.audio.as_deref();
            let feeds = wants.opening.source.as_ref();
            let feeds = feeds.is_some_and(|source| source.audio_switch_in_place);
            parts.unless_reopened(wants, |parts, reopens| {
                parts.heard(|heard| pick(heard, planned, catalog, feeds, reopens))?
            })
        });
        match went {
            Err(failure) => Some(Picked::Failed(failure)),
            Ok(Pick::Plays) => Some(Picked::Plays {
                is_fed: self.fed.is_some(),
            }),
            Ok(Pick::Feed { index, ordinal }) => self.feed(index, ordinal),
            Ok(Pick::Select { index }) => Some(self.plays(index)),
            Ok(Pick::Reopen { from }) => Some(Picked::Reopens { from }),
        }
    }

    /// FFmpegInteropX has answered.
    pub fn was_fed(&mut self, index: usize, is_fed: bool) {
        let picked = if is_fed {
            self.fed = Some(index);
            self.film.refresh();
            Picked::Plays { is_fed }
        } else {
            let went = self.with_wants(|parts, wants| {
                parts.unless_reopened(wants, |parts, reopens| {
                    parts.heard(|heard| unfed(heard, index, reopens))?
                })
            });
            match went {
                Ok(Pick::Reopen { from }) => Picked::Reopens { from },
                Ok(_) => self.plays(index),
                Err(failure) => Picked::Failed(failure),
            }
        };
        self.film.tell(News::Audio(picked));
    }

    /// The engine switches to it.
    fn plays(&mut self, index: usize) -> Picked {
        self.fed = None;
        if !self.select(index, |tracks| &tracks.audio) {
            return Picked::Failed(NO_TRACK);
        }
        self.film.refresh();
        Picked::Plays { is_fed: false }
    }

    /// Asks on the helper's thread, because FFmpegInteropX first waits for its own reader. None: the answer comes later.
    fn feed(&mut self, index: usize, ordinal: i32) -> Option<Picked> {
        let Ok(source) = self.source().cloned() else {
            return Some(Picked::Failed(NO_TRACK));
        };
        let (film, answers) = (Arc::downgrade(&self.film), self.commands.clone());
        let ask = move || {
            let Some(film) = film.upgrade() else { return };
            let is_fed = feed(&film, &source, ordinal);
            if film.is_closed() {
                film.log("player: audio feed switch result dropped (mount changed)");
            } else {
                let _ = answers.send(Command::Fed { index, is_fed });
            }
        };
        if self.film.helper.run(ask) {
            return None;
        }
        self.was_fed(index, false);
        None
    }

    /// Asks `choice` with `true`. The debug server can turn the reopening off, and then it is asked with `false`.
    fn unless_reopened(
        &self,
        wants: &Wants,
        choice: impl Fn(&Self, bool) -> Result<Pick, Failure>,
    ) -> Result<Pick, Failure> {
        let picked = choice(self, true)?;
        #[cfg(feature = "debug-probes")]
        if matches!(picked, Pick::Reopen { .. }) && !wants.tuning.reopens_for_dolby {
            self.film
                .log("player: audio reopen skipped (debug dolbyreopen=off)");
            return choice(self, false);
        }
        let _ = wants;
        Ok(picked)
    }

    fn with_wants<T>(
        &self,
        work: impl FnOnce(&Self, &Wants) -> Result<T, Failure>,
    ) -> Result<T, Failure> {
        work(self, self.wants.as_ref().ok_or(NOT_NOW)?)
    }

    fn heard<T>(&self, work: impl FnOnce(Heard<'_>) -> T) -> Result<T, Failure> {
        let engine = self.tracks()?.audio;
        let source = (self.source.as_ref())
            .map(|source| audio_tracks(source, self.has_unnamed_tracks()))
            .transpose();
        let source = source.map_err(|_| NO_TRACK)?;
        Ok(work(Heard {
            engine: &engine,
            source: source.as_deref(),
            fed: self.fed,
        }))
    }

    fn tracks(&self) -> Result<Tracks, Failure> {
        let tracks = self.film.with_session(|session| session.tracks());
        tracks.ok_or(NOT_NOW)
    }

    /// By a track's place in its list.
    fn select(
        &self,
        index: usize,
        list: impl Fn(&Tracks) -> &Vec<bale_core::film_streams::EngineTrack>,
    ) -> bool {
        let selected = self.film.with_session(|session| {
            let tracks = session.tracks();
            let Some(track) = list(&tracks).get(index) else {
                return false;
            };
            session.select(track.index, |now| {
                list(now).get(index).is_some_and(|track| track.is_selected)
            })
        });
        selected == Some(true)
    }
}

type FeedFunction = unsafe extern "C" fn(*mut c_void, i32) -> i32;

/// Whether the source gives the track that already plays the sound of this one from now on. Waits for the source's lock.
fn feed(film: &Shared, source: &FFmpegMediaSource, ordinal: i32) -> bool {
    static FEED: OnceLock<Option<FeedFunction>> = OnceLock::new();
    let find = || {
        // SAFETY: a library of this package, which stays loaded, and names that end in a zero.
        unsafe {
            let library = LoadPackagedLibrary(w!("FFmpegInteropX.dll"), None).ok()?;
            let function = GetProcAddress(library, s!("bale_audio_switch_feed"))?;
            Some(std::mem::transmute::<
                unsafe extern "system" fn() -> isize,
                FeedFunction,
            >(function))
        }
    };
    let Some(function) = *FEED.get_or_init(find) else {
        film.log("player: wrapper has no bale_audio_switch_feed (needs 2.1.0-bale.99)");
        return false;
    };
    // SAFETY: a live source by its default interface, as the function takes it.
    let result = unsafe { function(address(source), ordinal) };
    let then = if result == 0 {
        ""
    } else {
        " (normal Media Foundation switch)"
    };
    film.log(&format!(
        "player: audio feed switch ordinal={ordinal} result={result}{then}"
    ));
    result == 0
}
