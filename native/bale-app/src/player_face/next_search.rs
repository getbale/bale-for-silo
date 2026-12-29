//! Which episode follows. It is asked in the background once the film plays. An episode that ends before that is known stays
//! on its last picture for a moment, with the mark of a wait (behavior-spec PL-11).

use bale_core::catalog::episodes::Episode;
use bale_core::viewer_settings::NextEpisodeMode;

use super::calls::{Call, NextEpisode};
use super::request::Step;
use super::{Cx, PlayerFace};

const LONGEST_WAIT_MS: i64 = 5_000;

#[derive(Debug, Default, PartialEq)]
enum State {
    #[default]
    NotAsked,
    /// Asked during this attempt.
    UnderWay(u64),
    /// Not for a later attempt either, unless the episode ends without it.
    Failed,
    /// There may be none.
    Known,
}

#[derive(Default)]
pub struct NextSearch {
    state: State,
    /// The episode has ended, and waits for the answer until then.
    waits_until: Option<i64>,
    /// It failed before, and this end has asked again.
    was_repeated: bool,
}

impl NextSearch {
    pub fn is_waiting(&self) -> bool {
        self.waits_until.is_some()
    }

    pub fn stop_waiting(&mut self) {
        self.waits_until = None;
    }
}

impl PlayerFace {
    /// Once in this visit to the player, with the settings that decide what becomes of it.
    pub(super) fn begin_next_search(&mut self, cx: &mut Cx) {
        if self.up_next.search.state != State::NotAsked {
            return;
        }
        self.apply_next_episode(self.next_episode_mode(), cx);
        self.ask_for_next_episode(cx);
        if let Some(attempt) = &self.attempt {
            cx.step(Step::Call(Call::ReadSettings {
                attempt: attempt.number,
                viewer: self.settings.viewer,
            }));
        }
    }

    fn ask_for_next_episode(&mut self, cx: &mut Cx) {
        let title = &self.opened.title;
        let series = title.series_id.clone().filter(|id| !id.is_empty());
        let numbers = title.season_number.zip(title.episode_number);
        self.up_next.search.state = match (&self.attempt, series, numbers) {
            (Some(attempt), Some(series), Some((season, episode))) if title.kind == "episode" => {
                cx.step(Step::Call(Call::NextEpisode(NextEpisode {
                    attempt: attempt.number,
                    series,
                    season,
                    episode,
                    id: title.content_id.clone(),
                    library: self.opened.library.clone(),
                })));
                State::UnderWay(attempt.number)
            }
            // Nothing follows a film.
            _ => State::Known,
        };
    }

    /// The episode has ended, and the next one isn't known. True: it stays, as the answer can still come.
    pub(super) fn wait_for_next_episode(&mut self, cx: &mut Cx) -> bool {
        if self.up_next.search.is_waiting() {
            return true;
        }
        let facts = cx.facts;
        let has_played = facts.is_open() && facts.has_attempt() && facts.is_started();
        if !has_played || self.opened.is_debug_url {
            return false;
        }
        self.begin_next_search(cx);
        if self.up_next.rules.closes_at_end() {
            return false;
        }
        self.up_next.search.was_repeated = false;
        if !self.asks_next_again(cx) {
            return false;
        }
        cx.log("player: up next not known at the end; waiting");
        self.up_next.search.waits_until = Some(facts.now_ms + LONGEST_WAIT_MS);
        true
    }

    /// One that failed is asked for again, once for each end. False: no answer comes any more.
    fn asks_next_again(&mut self, cx: &mut Cx) -> bool {
        let search = &mut self.up_next.search;
        if search.state == State::Failed && !std::mem::replace(&mut search.was_repeated, true) {
            self.ask_for_next_episode(cx);
        }
        matches!(self.up_next.search.state, State::UnderWay(_))
    }

    /// Of the tick, while the ended episode waits.
    pub(super) fn update_end_wait(&mut self, cx: &mut Cx) {
        if !self.up_next.is_film_over(&cx.facts) {
            // It plays on from somewhere else, and will end again.
            return self.up_next.film_goes_on();
        }
        let until = self.up_next.search.waits_until;
        if until.is_some_and(|until| cx.facts.now_ms >= until) {
            self.leave_end_wait(cx);
        }
    }

    pub(super) fn leave_end_wait(&mut self, cx: &mut Cx) {
        self.up_next.search.stop_waiting();
        self.leave(cx);
    }

    /// None: the question failed, or its answer is for an earlier attempt.
    pub(super) fn take_next_episode(
        &mut self,
        attempt: u64,
        answer: Option<Option<Episode>>,
        cx: &mut Cx,
    ) {
        let search = &mut self.up_next.search;
        if search.state != State::UnderWay(attempt) {
            return;
        }
        let is_open = cx.facts.is_open();
        let Some(episode) = answer.filter(|_| is_open) else {
            search.state = State::Failed;
            if search.is_waiting() && !self.asks_next_again(cx) {
                self.leave_end_wait(cx);
            }
            return;
        };
        search.state = State::Known;
        let was_waiting = search.waits_until.take().is_some();
        self.up_next.set_next(episode);
        self.update_up_next_button(cx);
        if was_waiting && self.up_next.is_film_over(&cx.facts) {
            self.start.end_wait_at_once();
            self.go_on_at_the_end(cx);
        }
    }

    /// Off: an ended episode has nothing to wait for any more.
    pub(super) fn end_wait_by_mode(&mut self, mode: NextEpisodeMode, cx: &mut Cx) {
        if mode == NextEpisodeMode::Off && self.up_next.search.is_waiting() {
            self.leave_end_wait(cx);
        }
    }
}
