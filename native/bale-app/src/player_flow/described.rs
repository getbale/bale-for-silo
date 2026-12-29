//! What the debug server reads of the player.

use bale_core::playback_stats::labels::trimmed_number;

use super::{PlayerFlow, Shows, Turn, capital};

/// How far a play that the debug server asked for has come.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Comes {
    NotYet,
    /// It plays, or is paused, and the server knows.
    IsThere,
    /// See [`PlayerFlow::debug_start_failure`].
    Failed,
}

impl PlayerFlow {
    pub fn comes(&self) -> Comes {
        let attempt = self.attempt.as_ref().filter(|attempt| attempt.is_attached);
        let media = attempt.and_then(|attempt| attempt.media.as_ref());
        let is_sound = media.is_some_and(|m| m.is_open && m.has_started && !m.has_failed);
        match self.shows {
            Shows::Error => Comes::Failed,
            Shows::Playing | Shows::Paused if is_sound && self.is_here() => Comes::IsThere,
            _ => Comes::NotYet,
        }
    }

    /// `where`'s line about the film.
    pub fn describe_playback(&mut self, turn: &Turn<'_>) -> String {
        let state = match self.shows {
            Shows::Loading => "loading",
            Shows::Playing => "playing",
            Shows::Paused => "paused",
            Shows::Buffering => "buffering",
            Shows::Error => "error",
        };
        let source = trimmed_number(self.read_position(turn));
        let duration = self
            .duration
            .map_or_else(|| "unknown".to_owned(), trimmed_number);
        let spinner = if turn.world.shows_wait() {
            "visible"
        } else {
            "hidden"
        };
        let delivery = self.delivery.as_deref().unwrap_or("none");
        format!(
            "state={state} delivery={delivery} source={source}s duration={duration}s spinner={spinner}"
        )
    }

    /// How the server delivers the film, in its own word: of the plan that plays, or else of the last one.
    pub fn delivery(&self) -> Option<&str> {
        let play = self
            .attempt
            .as_ref()
            .and_then(|attempt| attempt.play.as_ref());
        let of_plan = play.and_then(|play| play.plan.delivery.as_deref());
        of_plan.or(self.delivery.as_deref())
    }

    /// What there is to know of a file that plays without a server.
    pub fn debug_diagnostics(&self) -> &str {
        &self.debug.diagnostics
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

    /// `bale-debug.sh seek-watchdog`
    pub fn describe_seek_watchdog(&self, ms: i64) -> String {
        let Some(dog) = self.attempt.as_ref().map(|attempt| &attempt.seek_watchdog) else {
            return "seek: none remount_spent=False\n".to_owned();
        };
        let spent = capital(dog.remount_spent());
        match (dog.remaining_ms(ms), &self.watched_seek) {
            (Some(left), Some(watched)) => {
                let target = trimmed_number(watched.target);
                format!("seek: remaining={left} ms target={target} remount_spent={spent}\n")
            }
            _ => format!("seek: none remount_spent={spent}\n"),
        }
    }
}
