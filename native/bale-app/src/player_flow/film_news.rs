//! What follows as something happens to the film: opened, playing, waiting, broken, at its end.

use super::attempt::{Mount, OpenFailure};
use super::errors::{self, Trouble};
use super::films::{Button, FilmNews};
use super::order::Order;
use super::playback_control::Control;
use super::recovering::Failed;
use super::world::{ControlsNews, SubtitleCall};
use super::{Later, PlayerFlow, Shows, Turn, timeline};
use crate::player_face::facts::Media;

/// The clock has moved this far from where it first ran: the first picture is on the screen. The film says it plays before
/// that, and again before it waits for its first bytes.
const FIRST_PICTURE: f64 = 0.05;

/// The engine's own word when it fails while it plays.
const ENGINE_FAILED: i32 = 0x8000_4005_u32.cast_signed();

impl PlayerFlow {
    pub(super) fn hear_of_film(&mut self, turn: &mut Turn<'_>, film: u64, news: FilmNews) {
        let Some(attempt) = self.attempt.as_mut() else {
            return;
        };
        if let Some(early) = attempt.early_film.as_mut().filter(|e| e.number == film) {
            note_reader(&mut early.reader_opened, &news);
            return;
        }
        let Some(media) = attempt.media.as_mut().filter(|media| media.number == film) else {
            return;
        };
        match news {
            FilmNews::ReaderOpened { .. } => note_reader(&mut media.reader_opened, &news),
            FilmNews::NotOpened { .. } if media.reader_opened.is_none() => {
                note_reader(&mut media.reader_opened, &news);
            }
            FilmNews::NotOpened {
                failure,
                was_engine,
            } if media.film_opened.is_none() => {
                media.film_opened = Some(Err(OpenFailure {
                    failure,
                    was_engine,
                }));
            }
            FilmNews::Opened { subtitles } => {
                media.has_opened = true;
                self.film_opened(turn, film, subtitles);
                if let Some(media) = self.mount_mut(film) {
                    media.film_opened = Some(Ok(()));
                }
            }
            FilmNews::SeekLanded if media.has_opened => {
                media.seek = Some(Ok(()));
                self.watched_seek_landed(film);
            }
            FilmNews::SeekRefused(hresult) if media.has_opened => {
                media.seek = Some(Err(hresult));
            }
            // Before that it was the film's own way to its start.
            FilmNews::SeekLanded | FilmNews::SeekRefused(_) => {}
            FilmNews::Audio(pick) => media.audio = Some(pick),
            _ if media.has_player => self.hear_of_player(turn, film, news),
            _ => {}
        }
    }

    fn hear_of_player(&mut self, turn: &mut Turn<'_>, film: u64, news: FilmNews) {
        match news {
            FilmNews::NotOpened { failure, .. } => {
                self.queue_failure(turn, film, Failed::by(&Trouble::of_film(failure)));
            }
            FilmNews::Broke => self.film_broke(turn, film),
            FilmNews::WrongPicture => self.queue_failure(turn, film, Failed::default()),
            FilmNews::Runs => self.film_runs(turn, film),
            FilmNews::PictureSize => {
                self.subtitles(turn, SubtitleCall::Layout);
            }
            FilmNews::Ended if self.is_current(film) => self.film_ended(turn, film),
            FilmNews::Button(button) => self.press_system_button(turn, button),
            _ => {}
        }
    }

    pub(super) fn film_runs(&mut self, turn: &mut Turn<'_>, film: u64) {
        let has_player = |media: &Mount| media.has_player && !media.has_failed;
        if self.is_current(film) && self.mount(film).is_some_and(has_player) {
            self.update_playback(turn, film);
        }
    }

    pub(super) fn mount(&self, film: u64) -> Option<&Mount> {
        self.attempt.as_ref()?.mount(film)
    }

    pub(super) fn mount_mut(&mut self, film: u64) -> Option<&mut Mount> {
        let media = self.attempt.as_mut()?.media.as_mut();
        media.filter(|media| media.number == film)
    }

    fn film_opened(&mut self, turn: &mut Turn<'_>, film: u64, streams: Vec<i32>) {
        let is_sound = self.mount(film).is_some_and(|media| !media.has_failed);
        if !is_sound || !self.is_current(film) {
            return;
        }
        if self.ignores_opened_film(turn, film) {
            return;
        }
        // Only a stream whose decoder opened hands over pictures.
        if self
            .mount(film)
            .is_some_and(|media| media.pictures.is_some())
        {
            let mount = film;
            self.subtitles(turn, SubtitleCall::FoundStreams { mount, streams });
        }
        // Before it plays: another plan for the subtitle keeps this session and place.
        let has_recovered = self.attempt.as_ref().is_some_and(|a| a.has_replanned);
        let mount = film;
        let opened = SubtitleCall::Opened {
            mount,
            has_recovered,
        };
        if self.subtitles(turn, opened).is() {
            return self.ask_for_another_subtitle(turn, film);
        }
        self.show_opened_film(turn, film);
    }

    fn show_opened_film(&mut self, turn: &mut Turn<'_>, film: u64) {
        if let Some(media) = self.mount_mut(film) {
            media.is_open = true;
        }
        self.say(turn, "player: opened");
        // A pick is the viewer's choice once a plan that plays it opens.
        self.save_track_picks(turn);
        self.read_debug_figures(turn);
        self.subtitles(turn, SubtitleCall::Layout);
        let starts_paused = self.mount(film).is_some_and(|media| media.starts_paused);
        if starts_paused {
            if let Some(media) = self.mount_mut(film) {
                media.has_started = true;
            }
        } else {
            self.run_film(turn, true);
        }
        self.update_playback(turn, film);
        if let Some(media) = self.mount_mut(film) {
            media.is_usable.get_or_insert(true);
        }
    }

    /// The film's own subtitle can't be drawn: another plan has the server give it as a file or in the picture.
    pub(super) fn ask_for_another_subtitle(&mut self, turn: &mut Turn<'_>, film: u64) {
        self.queue_failure(turn, film, Failed::because(errors::embedded_subtitle()));
    }

    fn film_broke(&mut self, turn: &mut Turn<'_>, film: u64) {
        let reads = turn.world.reads(film).forward;
        let forward = reads.unwrap_or_default();
        let has_started = self.mount(film).is_some_and(|media| media.has_started);
        let is_stream_of_packets =
            reads.is_some() && turn.world.film(film).packets_may_be_the_reason;
        // A response that was cut off is a lost connection, not a failed route.
        if forward.has_broken {
            self.quality.signals.note_media_request_failed();
            self.queue_reconnect(turn, film, "transport");
        } else if has_started && is_stream_of_packets {
            // FFmpeg's demuxer has its turn before the server hears of a decoder that failed.
            turn.world.order(Order::RefusePackets);
            self.queue_reconnect(turn, film, "packets");
        } else if !has_started && forward.has_no_media {
            self.film_is_empty(turn, film);
        } else {
            let failed = Failed {
                hresult: ENGINE_FAILED,
                is_decoder: true,
                ..Failed::default()
            };
            self.queue_failure(turn, film, failed);
        }
    }

    fn film_ended(&mut self, turn: &mut Turn<'_>, film: u64) {
        let reads = turn.world.reads(film);
        // A response that isn't complete is a lost connection, never the film's end.
        if reads.forward.is_some_and(|forward| !forward.is_complete) {
            if turn.world.film(film).packets_may_be_the_reason {
                turn.world.order(Order::RefusePackets);
            }
            self.queue_reconnect(turn, film, "incomplete");
        } else if reads.has_given_up {
            self.say(
                turn,
                "player: media ended after a failed range read; treating it as a transport stall",
            );
            let failed = Failed {
                is_network: true,
                lost_connection: true,
                ..Failed::because(errors::transport_stall())
            };
            self.queue_failure(turn, film, failed);
        } else {
            self.end_film(turn);
        }
    }

    /// Says what the film does now to everyone who goes by it.
    pub(super) fn update_playback(&mut self, turn: &mut Turn<'_>, film: u64) {
        let now = turn.world.film(film);
        let runs = now.media;
        let Some(media) = self.mount_mut(film) else {
            return;
        };
        if media.is_open && !media.has_started && runs == Media::Playing {
            // From where it first ran, which can be a keyframe before the start.
            let from = *media.playing_from.get_or_insert(now.position);
            media.has_started = now.position > from + FIRST_PICTURE;
        }
        let (is_open, has_started) = (media.is_open, media.has_started);
        let is_forward_only = media.is_forward_only();
        if has_started {
            self.note_first_picture(turn);
        }
        if has_started && is_forward_only {
            self.note_idle_time(turn, film, runs);
        }
        self.shows = match runs {
            _ if !is_open || !has_started => Shows::Loading,
            Media::Playing => Shows::Playing,
            Media::Paused => Shows::Paused,
            Media::Buffering => Shows::Buffering,
            Media::None | Media::Opening => Shows::Loading,
        };
        let is_loading = matches!(self.shows, Shows::Loading | Shows::Buffering);
        self.set_loading(turn, is_loading);
        self.set_display_active(turn, self.shows != Shows::Paused);
        // The subtitles go on counting by themselves while the film plays.
        self.tell_subtitles_clock(turn, false);
        self.update_quality_signals(turn);
    }

    fn note_first_picture(&mut self, turn: &mut Turn<'_>) {
        if let Some(attempt) = self.attempt.as_mut() {
            attempt.has_played = true;
        }
        self.has_played = true;
        if !std::mem::replace(&mut self.film_began, true) {
            self.tell(turn, ControlsNews::FilmBegan);
        }
    }

    fn note_idle_time(&mut self, turn: &mut Turn<'_>, film: u64, runs: Media) {
        let now = turn.ms;
        let Some(attempt) = self.attempt.as_mut() else {
            return;
        };
        let Some(media) = attempt.media.as_mut().filter(|media| media.number == film) else {
            return;
        };
        match runs {
            Media::Paused => {
                media.paused_at.get_or_insert(now);
            }
            Media::Playing => {
                let paused_at = media.paused_at.take();
                let plan = attempt.play.as_ref().map(|play| &play.plan);
                // The server may have let go of a response that nobody read for a minute.
                if plan.is_some_and(|plan| timeline::reopens_after_idle(plan, paused_at, now)) {
                    self.queue_reconnect(turn, film, "idle");
                }
            }
            _ => {}
        }
    }

    /// Plays or pauses, if the film has a picture. What follows from it comes after the flow that asked.
    pub(super) fn run_film(&mut self, turn: &mut Turn<'_>, plays: bool) {
        let media = self.attempt.as_ref().and_then(|a| a.media.as_ref());
        // It opens paused.
        let Some(media) = media.filter(|media| media.has_player && media.has_picture()) else {
            return;
        };
        if turn.world.run_film(media.number, plays) {
            self.later.push_back(Later::FilmRuns(media.number));
        }
    }

    fn press_system_button(&mut self, turn: &mut Turn<'_>, button: Button) {
        if !self.is_active || self.is_leaving {
            return;
        }
        let (word, news) = match button {
            Button::Play => return self.press_system_control(turn, Control::Play),
            Button::Pause => return self.press_system_control(turn, Control::Pause),
            Button::Forward => ("forward", ControlsNews::SystemSkip { forward: true }),
            Button::Back => ("back", ControlsNews::SystemSkip { forward: false }),
        };
        self.say(turn, format!("player: transport system={word}"));
        self.tell(turn, news);
    }

    fn press_system_control(&mut self, turn: &mut Turn<'_>, control: Control) {
        self.say(turn, format!("player: transport system={}", control.word()));
        // The console can send a press as a key and as a button.
        if !self.has_controls || self.tell(turn, ControlsNews::SystemToggle) {
            self.control_playback(turn, control, "system");
        }
    }
}

fn note_reader(reader: &mut Option<Result<f64, OpenFailure>>, news: &FilmNews) {
    let opened = match *news {
        FilmNews::ReaderOpened { starts_at } => Ok(starts_at),
        FilmNews::NotOpened {
            failure,
            was_engine,
        } => Err(OpenFailure {
            failure,
            was_engine,
        }),
        _ => return,
    };
    reader.get_or_insert(opened);
}
