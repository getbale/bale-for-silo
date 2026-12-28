//! The film's end: its own, one that a skip reached, and one of which there was nothing left behind the place.

use super::world::ControlsNews;
use super::{Later, PlayerFlow, Turn};

impl PlayerFlow {
    /// The film is over: the controls have the next episode, or the player goes back.
    pub(super) fn end_film(&mut self, turn: &mut Turn<'_>) {
        // Its end is no stall, and its plan is done.
        self.end_quality_of_film(turn);
        if !self.tell(turn, ControlsNews::FilmEnds) && !self.is_leaving {
            self.leave(turn);
        }
    }

    /// A skip to the end ends the film there and then, as its own end does: the console's fast seek would land on the keyframe
    /// before it and play the last seconds first. From here on every place that is read is the end.
    pub(super) fn end_at(&mut self, turn: &mut Turn<'_>, place: f64) {
        if !self.is_here() {
            return;
        }
        let Some(attempt) = self.attempt.as_mut() else {
            return;
        };
        if !(attempt.media.as_ref()).is_some_and(|media| media.is_shown()) {
            return;
        }
        attempt.ended_at = Some(place);
        // One that is under way lands paused.
        self.skips.pending = None;
        self.pause(turn);
        let position = self.read_position(turn);
        self.post_position(turn, position, true);
        self.end_quality_of_film(turn);
    }

    /// A transcode's list goes to the file's stored length, and Silo answers what lies past the film's real end without media:
    /// a place there has nothing to open or play. The film has ended there, without an error screen, another plan or a wait
    /// for the start budget.
    pub(super) fn film_is_empty(&mut self, turn: &mut Turn<'_>, film: u64) {
        if !self.is_current(film) {
            return;
        }
        let Some(media) = self.mount_mut(film) else {
            return;
        };
        if media.has_failed || media.has_started {
            return;
        }
        // No failure, budget or watchdog has anything to do with it any more.
        media.has_failed = true;
        media.is_usable.get_or_insert(false);
        self.say(
            turn,
            "player: HLS mount opened past the media's end (no media to the playlist's end); ending playback",
        );
        self.later.push_back(Later::EndsEmpty(film));
    }

    pub(super) fn end_empty_film(&mut self, turn: &mut Turn<'_>, film: u64) {
        if self.is_here() && self.mount(film).is_some() {
            self.set_loading(turn, false);
            self.end_film(turn);
        }
    }
}
