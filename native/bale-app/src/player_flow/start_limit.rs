//! Every mount has to show its first picture in time (`bale_core::start_budget`). If it doesn't, a lower quality is asked for
//! where a slow line can be the reason. That lowering then has the recovery. Else the film has failed.

use bale_core::start_budget::Facts;

use super::errors;
use super::order::{FilmOrder, Order};
use super::pipeline::Flow;
use super::recovering::{Failed, Recover};
use super::{PlayerFlow, Turn, capital};

impl PlayerFlow {
    pub(super) fn update_start_budget(&mut self, turn: &mut Turn<'_>) {
        let media = self.attempt.as_ref().and_then(|a| a.media.as_ref());
        let Some(film) = media.map(|media| media.number) else {
            return;
        };
        if !self.is_current(film) {
            return;
        }
        let is_busy = self.pipeline.is_busy();
        let forward = turn.world.reads(film).forward.unwrap_or_default();
        let (now, offline) = (turn.ms, turn.is_offline);
        let Some(media) = self.mount_mut(film) else {
            return;
        };
        let waits = !media.has_started && !media.is_mounting && !media.has_failed;
        // What opened with nothing in it never starts.
        if waits && forward.has_no_media {
            return self.film_is_empty(turn, film);
        }
        let facts = Facts {
            started: media.has_started,
            ended: media.has_failed,
            opened: media.is_open,
            // Nobody can pause a film that hasn't started. What it says of itself while it opens doesn't hold its time.
            paused: false,
            offline,
            // Another flow decides what replaces this film. Its own opening holds up nothing.
            deferred: is_busy && !media.is_mounting,
        };
        if media.start_budget.update(now, facts) {
            self.start_budget_ran_out(turn, film);
        }
    }

    fn start_budget_ran_out(&mut self, turn: &mut Turn<'_>, film: u64) {
        let Some(media) = self.mount_mut(film) else {
            return;
        };
        media.start_budget_ran_out = true;
        let (is_open, is_mounting) = (media.is_open, media.is_mounting);
        let (route, opened, mounting) = (media.route_words, capital(is_open), capital(is_mounting));
        // An opening that is still at work lets go of the pipeline, so that whoever recovers can take over.
        media.is_cancelled |= is_mounting;
        let line = format!(
            "player: start budget ran out route={route} opened={opened} mounting={mounting}"
        );
        self.say(turn, line);
        if is_mounting {
            (turn.world).order(Order::Film(film, FilmOrder::Interrupt));
        }
        // Before the question: a lowering starts at once, and may be refused at once.
        self.hold_start(Some(film));
        if self.lower_for_start(turn) {
            let line = "player: start budget: lowering instead of failure recovery";
            return self.say(turn, line);
        }
        if (self.attempt.as_ref()).is_some_and(|a| a.held_start == Some(film)) {
            self.hold_start(None);
        }
        self.queue_failure(turn, film, Failed::because(errors::start_budget()));
    }

    pub(super) fn hold_start(&mut self, film: Option<u64>) {
        if let Some(attempt) = self.attempt.as_mut() {
            attempt.held_start = film;
        }
    }

    /// The lowering that had the recovery came to nothing: the film that ran out of time has failed after all, if it is still
    /// there and has shown no picture since.
    pub(super) fn recover_held_start(
        &mut self,
        turn: &mut Turn<'_>,
        attempt: Option<u64>,
    ) -> Option<Box<dyn Flow>> {
        let held = (self.attempt.as_mut()).filter(|a| Some(a.number) == attempt)?;
        let film = held.held_start.take()?;
        if !self.is_current(film) {
            return None;
        }
        let media = self.mount_mut(film)?;
        if media.has_failed || media.has_started {
            return None;
        }
        media.has_failed = true;
        media.is_usable.get_or_insert(false);
        self.say(
            turn,
            "player: start budget lowering not adopted; failure recovery",
        );
        Some(Recover::from(Failed::because(errors::start_budget())))
    }

    /// `bale-debug.sh start-budget`
    pub fn describe_start_budget(&self, ms: i64) -> String {
        let media = self.attempt.as_ref().and_then(|a| a.media.as_ref());
        let Some(media) = media else {
            return "mount: none\n".to_owned();
        };
        let left = media.start_budget.remaining_ms(ms);
        let [started, ran_out, mounting] = [
            media.has_started,
            media.start_budget_ran_out,
            media.is_mounting,
        ]
        .map(capital);
        format!(
            "mount: remaining={left} ms started={started} ran_out={ran_out} mounting={mounting}\n"
        )
    }
}
