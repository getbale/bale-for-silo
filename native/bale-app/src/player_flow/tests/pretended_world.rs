//! What the flows see of the pretended player.

use std::collections::VecDeque;
use std::sync::Arc;

use bale_core::buffering::Mode;
use bale_core::catalog::title::Title;
use bale_core::models::AudioPreferenceUpdate;
use bale_core::playback_plan::PlaybackPlan;
use bale_core::player_session::attempt::{Asked, NewPlan};
use bale_core::player_subtitles::{Moment, Started};
use bale_core::track_preferences::{
    PlayerTrackKind, PlayerTrackPlayed, TrackChoice, TrackPreferenceWrite,
};

use super::plans;
use super::pretended::{Film, PickedTrack, Pretended};
use super::words::name_of;
use crate::player_face::facts::{Facts, Media};
use crate::player_face::request::Request;
use crate::player_flow::debug::{DebugWorld, Hang, Switches};
use crate::player_flow::errors::Trouble;
use crate::player_flow::films::{FilmNow, Reads};
use crate::player_flow::order::{Number, Order};
use crate::player_flow::world::{
    ControlsNews, OpeningQuestion, Opens, RememberedPlan, SubtitleAnswer, SubtitleCall, TrackPick,
    World,
};

impl World for Pretended {
    fn order(&mut self, order: Order) {
        match order {
            Order::Log(line) => self.note(line),
            Order::Ask(number, question) => self.ask(number, question),
            Order::CallOff(number) => self.call_off(number),
            Order::Film(number, order) => self.order_film(number, order),
            Order::SetDisplayActive(is_active) => {
                self.lease(
                    if is_active {
                        "display on"
                    } else {
                        "display off"
                    },
                    |leases| &mut leases.is_display_active,
                    is_active,
                );
            }
            Order::TakeResources => self.lease("take resources", |l| &mut l.has_resources, true),
            Order::EndResources => self.lease("end resources", |l| &mut l.has_resources, false),
            Order::MediaStarts => self.lease("media starts", |l| &mut l.media_plays, true),
            Order::MediaEnds => self.lease("media ends", |l| &mut l.media_plays, false),
            Order::RunClock(true) => self.lease("clock on", |l| &mut l.clock_runs, true),
            // A page that was left before it was loaded has none.
            Order::RunClock(false) => {
                self.leases.clock_runs = false;
                self.note("clock off");
            }
            Order::ReleaseIdleMemory => self.end("release idle".into()),
            Order::FinishLeave(leave) => self.end(format!("finish leave {leave:?}")),
            Order::ShowError(text) => {
                assert!(!self.has_ended, "an error after the end");
                self.note(format!("error {text}"));
            }
            Order::AskForServer => self.note("ask whether the server is there"),
            Order::Reply(_, status, body) => self.note(format!("reply {status} {body}")),
            Order::BeginNextHeadStart(number) => {
                self.next_starts.insert(number, false);
                self.note(format!("{order:?}"));
            }
            Order::OpenNext(next, start) => {
                if let Some(number) = start {
                    assert_eq!(self.next_starts.insert(number, true), Some(false));
                }
                self.note(format!("next {} {start:?}", next.title.content_id))
            }
            Order::Controls(request) => self.note(format!("carry {request:?}")),
            // Every second, or every tick.
            Order::NotePlace(place) => self.note(format!("note {}", place.position)),
            Order::ReadFigures { .. } | Order::LogReads(_) => {}
            other => self.note(format!("{other:?}")),
        }
        self.may_panic();
    }

    fn new_film(&mut self) -> u64 {
        let number = self.films.len() as u64 + 1;
        self.films.insert(number, Film::default());
        number
    }

    fn film(&self, mount: u64) -> FilmNow {
        self.films
            .get(&mount)
            .map(|film| film.now)
            .unwrap_or_default()
    }

    fn reads(&self, mount: u64) -> Reads {
        self.films
            .get(&mount)
            .map(|film| film.reads)
            .unwrap_or_default()
    }

    fn run_film(&mut self, mount: u64, plays: bool) -> bool {
        self.note(format!(
            "film {mount} {}",
            if plays { "play" } else { "pause" }
        ));
        let film = self.films.get_mut(&mount).expect("a film of ours");
        assert!(!film.is_closing, "film {mount} is closed");
        let media = if plays { Media::Playing } else { Media::Paused };
        self.obeys && std::mem::replace(&mut film.now.media, media) != media
    }

    fn ask_opening(&mut self, question: OpeningQuestion<'_>) -> Opens {
        if let Some(film) = self.films.get_mut(&question.mount) {
            film.stream = Some(question.stream);
        }
        let mut words = format!("route {} at {}", question.mount, question.place);
        for (is_so, word) in [
            (question.resumes, " resumes"),
            (question.is_paused, " paused"),
            (question.downscale_declined, " no downscale"),
            (question.rav1g_withdrawn, " no rav1g"),
        ] {
            words += if is_so { word } else { "" };
        }
        self.note(words);
        let mut opens = self.opens.clone();
        opens.route.console_downscale &= !question.downscale_declined;
        opens.is_rav1g &= !question.rav1g_withdrawn;
        opens
    }

    fn take_plan(&mut self, _play: Number, answer: Number) -> Result<Asked, Trouble> {
        self.note("take plan");
        if self.refuses_plans {
            return Err(Trouble::impossible("Another question took its place."));
        }
        match self.questions.get(&answer) {
            Some(NewPlan::Tracks {
                audio, subtitle, ..
            }) => {
                self.asked.audio_track_index = audio.or(self.asked.audio_track_index);
                self.asked.subtitle_track_index = subtitle.or(self.asked.subtitle_track_index);
            }
            Some(NewPlan::AudioReport { audio, .. }) => self.asked.audio_track_index = Some(*audio),
            _ => {}
        }
        Ok(self.asked.clone())
    }

    fn switches_audio(&mut self, _play: Number, _audio: i32) -> bool {
        self.switches_audio
    }

    fn switched_audio(
        &mut self,
        _play: Number,
        audio: i32,
    ) -> Result<(PlaybackPlan, Asked), Trouble> {
        self.note(format!("switched audio {audio}"));
        self.asked.audio_track_index = Some(audio);
        let decision = plans::Offer::default().plan_at(0.0, audio);
        Ok((decision.playback_plan.unwrap(), self.asked.clone()))
    }

    fn pick_track(
        &mut self,
        _play: Number,
        kind: PlayerTrackKind,
        index: i32,
    ) -> Option<TrackPick> {
        let number = self.trace.len() as Number + 1;
        self.note(format!("pick {kind:?} {index}"));
        self.picks.push(PickedTrack {
            number,
            kind,
            index,
        });
        let is_playing = self.plays(kind, index);
        Some(TrackPick { number, is_playing })
    }

    fn refuse_track(&mut self, _play: Number, pick: Number) {
        self.note("forget pick");
        self.picks.retain(|picked| picked.number != pick);
    }

    fn played_tracks(&mut self, _play: Number) -> Vec<PlayerTrackPlayed> {
        let (plays, waits): (Vec<_>, _) = std::mem::take(&mut self.picks)
            .into_iter()
            .partition(|picked| self.plays(picked.kind, picked.index));
        self.picks = waits;
        let write = |picked: PickedTrack| PlayerTrackPlayed {
            kind: picked.kind,
            write: Some(TrackPreferenceWrite {
                owner_id: "film".to_owned(),
                kind: picked.kind,
                body: TrackChoice::Audio(AudioPreferenceUpdate::default()),
            }),
        };
        plays.into_iter().map(write).collect()
    }

    fn remember_plan(&mut self, play: Number) -> Option<RememberedPlan> {
        Some(RememberedPlan {
            number: play,
            is_wanted: self.wants_summaries,
        })
    }

    fn forget_play(&mut self, _play: Number) {
        self.note("forget play");
    }

    fn controls(&mut self, facts: Facts, news: ControlsNews) -> (bool, Vec<Request>) {
        self.facts = Some(facts);
        let name = name_of(&news);
        if !matches!(name, "Tick" | "WaitChanged" | "QualityPill") {
            self.note(match news {
                ControlsNews::BeginAttempt(attempt) => format!("controls BeginAttempt {attempt}"),
                ControlsNews::QualityNotice(notice) => format!("controls {notice:?}"),
                _ => format!("controls {name}"),
            });
        }
        self.may_panic();
        let asks = self
            .controls_ask
            .get_mut(name)
            .and_then(VecDeque::pop_front);
        let takes = match name {
            "Back" | "FilmEnds" => self.controls_take,
            "SystemToggle" => !self.controls_take,
            _ => false,
        };
        (takes, asks.unwrap_or_default())
    }

    fn shows_wait(&self) -> bool {
        self.shows_wait
    }

    fn shows_figures(&self) -> bool {
        self.shows_figures
    }

    fn subtitles(&mut self, call: SubtitleCall, now: Moment) -> SubtitleAnswer {
        self.moment = Some(now);
        if !matches!(
            call,
            SubtitleCall::Clock { is_forced: false }
                | SubtitleCall::Captions
                | SubtitleCall::Layout
        ) {
            let words = format!("{call:?}");
            let name = words.split([' ', '(']).next().unwrap_or_default();
            self.note(match call {
                SubtitleCall::DropLayer { keeps_file: true } => {
                    "subtitles DropLayer but file".into()
                }
                SubtitleCall::Pick(row) => format!("subtitles Pick {row}"),
                _ => format!("subtitles {name}"),
            });
        }
        match call {
            SubtitleCall::Start(_) => SubtitleAnswer::Started(Started {
                pictures: None,
                needs_new_plan: false,
            }),
            SubtitleCall::Change(_) => SubtitleAnswer::Started(Started {
                pictures: None,
                needs_new_plan: self.subtitle_fails,
            }),
            SubtitleCall::OpenCaptions { mount, .. } => SubtitleAnswer::Token(mount),
            SubtitleCall::Opened { has_recovered, .. } => {
                SubtitleAnswer::Is(self.subtitle_fails && !has_recovered)
            }
            SubtitleCall::Clock { .. } => {
                SubtitleAnswer::Is(std::mem::take(&mut self.finds_captions))
            }
            SubtitleCall::Pick(_) => SubtitleAnswer::Picks(self.pick),
            SubtitleCall::Captions => SubtitleAnswer::Captions(self.captions),
            _ => SubtitleAnswer::Nothing,
        }
    }

    fn lowering_mode(&self) -> Mode {
        self.mode
    }

    fn network_changes(&self) -> u32 {
        self.network_changes
    }
}

impl DebugWorld for Pretended {
    fn debug(&self) -> Switches {
        self.switches
    }

    fn take_hang(&mut self) -> Option<Hang> {
        self.hang.take()
    }

    fn take_seek_hang(&mut self) -> bool {
        std::mem::take(&mut self.seek_hangs)
    }

    fn take_debug_title(&mut self, title: Arc<Title>) {
        self.debug_title = Some(title);
    }

    fn rav1g_trouble(&self) -> Option<String> {
        None
    }

    fn describe_captions(&self, film: Option<String>) -> String {
        format!("film={}", film.unwrap_or_default())
    }
}

impl Pretended {
    fn plays(&self, kind: PlayerTrackKind, index: i32) -> bool {
        match kind {
            PlayerTrackKind::Audio => self.asked.audio_track_index == Some(index),
            PlayerTrackKind::Subtitle => self.asked.subtitle_track_index == Some(index),
        }
    }
}
