//! What is looked at every 100 ms while the page is there.

use super::order::Order;
use super::world::ControlsNews;
use super::{PlayerFlow, Turn, is_debug_build};
use crate::player_face::facts::Media;

/// How often the place goes to the reporter, whose next report carries it.
const SAMPLES_EVERY: i64 = 1_000;
const LOGS_READS_EVERY: i64 = 5_000;

impl PlayerFlow {
    pub(super) fn tick(&mut self, turn: &mut Turn<'_>) {
        let media = self.attempt.as_ref().and_then(|a| a.media.as_ref());
        let opening = media.filter(|media| media.is_sound() && !media.has_started);
        if let Some(film) = opening
            .map(|m| m.number)
            .filter(|film| self.is_current(*film))
        {
            self.update_playback(turn, film);
        }
        // Before the quality's pill, which what they show outranks.
        let is_outranked = self.tell(turn, ControlsNews::Tick);
        self.update_quality(turn, is_outranked);
        self.update_start_budget(turn);
        self.update_seek_watchdog(turn);
        self.tell_subtitles_clock(turn, false);
        if !self.is_seeking {
            self.sample(turn);
        }
    }

    fn sample(&mut self, turn: &mut Turn<'_>) {
        let attempt = self.attempt.as_ref().filter(|a| a.is_attached);
        let media = attempt.and_then(|a| a.media.as_ref());
        let Some(film) = media.filter(|m| m.is_sound()).map(|m| m.number) else {
            return;
        };
        if !self.is_here() || turn.ms - self.sampled_at < SAMPLES_EVERY {
            return;
        }
        self.sampled_at = turn.ms;
        self.read_figures(turn, film);
        let position = self.read_position(turn);
        let is_paused = turn.world.film(film).media == Media::Paused;
        if let Some(place) = self
            .place_of(position, is_paused)
            .filter(|_| !self.is_debug_file())
        {
            turn.world.order(Order::NotePlace(place));
        }
    }

    /// The debug server's scripts read them every second, a viewer only while the shelf shows them.
    fn read_figures(&mut self, turn: &mut Turn<'_>, film: u64) {
        let shows = turn.world.shows_figures();
        if is_debug_build() || shows {
            let samples = true;
            turn.world.order(Order::ReadFigures { samples, shows });
        }
        let reads_ranges = turn.world.reads(film).forward.is_none();
        if is_debug_build() && reads_ranges && turn.ms - self.ranges_logged_at >= LOGS_READS_EVERY {
            self.ranges_logged_at = turn.ms;
            turn.world.order(Order::LogReads(film));
        }
    }
}
