//! What the controls are told, and what they ask for: done at once and in their order, before anything else happens.

use super::order::Order;
use super::playback_control::Control;
use super::world::{ControlsNews, SubtitleAnswer, SubtitleCall};
use super::{PlayerFlow, Turn};
use crate::player_face::request::Request;

impl PlayerFlow {
    /// Tells the controls, and does what they ask for. False also from controls that are gone.
    pub(super) fn tell(&mut self, turn: &mut Turn<'_>, news: ControlsNews) -> bool {
        if !self.has_controls {
            return false;
        }
        let facts = self.facts(turn);
        let (is_so, requests) = turn.world.controls(facts, news);
        self.carry_all(turn, requests);
        is_so
    }

    pub(super) fn carry_all(&mut self, turn: &mut Turn<'_>, requests: Vec<Request>) {
        for request in requests {
            self.carry(turn, request);
        }
    }

    fn carry(&mut self, turn: &mut Turn<'_>, request: Request) {
        match request {
            Request::Log(line) => self.say(turn, line),
            Request::SeekTo(place) => self.queue_seek(turn, place),
            Request::EndAt(place) => self.end_at(turn, place),
            Request::Toggle(route) => self.control_playback(turn, Control::Toggle, route),
            Request::PickAudio(track) => self.pick_audio(turn, track),
            Request::PickSubtitle(track) => self.pick_subtitle(turn, track, None),
            Request::AnswerPill(answer) => self.answer_quality_pill(turn, answer),
            Request::Retry => self.retry(turn),
            Request::Leave => self.leave(turn),
            // One that the controls asked for before the visit's end can come after it.
            Request::BeginStart if !self.is_active => {}
            Request::BeginStart => {
                let earlier = self.next_head_start.take();
                Self::call_off_next(turn, earlier);
                let number = self.next_number();
                self.next_head_start = Some(number);
                turn.world.order(Order::BeginNextHeadStart(number));
            }
            Request::DropStart => {
                let head_start = self.next_head_start.take();
                Self::call_off_next(turn, head_start);
            }
            Request::ReadFigures => {
                let samples = false;
                turn.world.order(Order::ReadFigures {
                    samples,
                    shows: true,
                });
            }
            Request::PlayNext(next) => self.play_next(turn, *next),
            Request::GiveUp => self.leave_window(turn),
            other => turn.world.order(Order::Controls(other)),
        }
    }

    /// The controls name the tracks that play now.
    pub(super) fn show_tracks(&mut self, turn: &mut Turn<'_>) {
        if let SubtitleAnswer::Captions(captions) = self.subtitles(turn, SubtitleCall::Captions) {
            self.tell(turn, ControlsNews::ShowTracks(captions));
        }
    }

    /// The debug server's figures, which are read after everything that changes them.
    pub(super) fn read_debug_figures(&mut self, turn: &mut Turn<'_>) {
        if super::is_debug_build() && self.attempt.is_some() {
            let (samples, shows) = (true, false);
            turn.world.order(Order::ReadFigures { samples, shows });
        }
    }
}
