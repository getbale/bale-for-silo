//! Up Next for episodes: which one comes next is found in the background once the film plays. The card rises some seconds
//! before the end (`playback.next_up_prompt_seconds`), or at the end, and its countdown plays the next episode. Bale-core's
//! playback_up_next.rs has the rules.

use std::path::Path;
use std::sync::Arc;

use bale_core::catalog::episodes::{Episode, episode_code};
use bale_core::catalog::title::Title;
use bale_core::playback_up_next::{UpNextEnd, UpNextState};
use bale_core::title_choice::{AutoSettings, Viewer};
use bale_core::viewer_settings::NextEpisodeMode;

use super::calls::{Call, NextEpisode};
use super::focus::{Focus, Move};
use super::pieces::CardLook;
use super::request::{NextPlay, Picture, Request, Step};
use super::{Cx, PlayerFace};
use crate::host::PlayedSeries;

pub const PLAY: &str = "Play Next Up";
pub const HIDE: &str = "Hide";

/// Where the server counts a title as watched, by default (silo-server userstore/threshold.go WatchedFraction).
const WATCHED: f64 = 0.9;

struct Next {
    episode: Episode,
    /// "S02E05 · Its name"
    title: Arc<str>,
    still: Option<Arc<Path>>,
}

pub struct UpNext {
    pub rules: UpNextState,
    next: Option<Next>,
    /// It was asked for once in this visit to the player. Not again for a later attempt.
    was_asked: bool,
    /// The next episode is on its way, and nothing else happens here.
    pub is_advancing: bool,
    /// Counts how often one was chosen, so that an answer for one that was stopped does nothing.
    advance: u32,
    /// Where the film stood as it ended, until a seek leads away from there.
    ended_at: Option<f64>,
    /// The title of the next episode, until it is known which tracks it starts with.
    title: Option<Arc<Title>>,
    last_position: Option<f64>,
    pub is_visible: bool,
    /// Counts the cards, so that a picture for an earlier one does nothing.
    card: u32,
}

impl Default for UpNext {
    fn default() -> Self {
        Self {
            rules: UpNextState::new(true),
            next: None,
            was_asked: false,
            is_advancing: false,
            advance: 0,
            ended_at: None,
            title: None,
            last_position: None,
            is_visible: false,
            card: 0,
        }
    }
}

impl UpNext {
    /// The controls have a button for it.
    pub fn is_offered(&self) -> bool {
        self.next.is_some() && !self.is_advancing && !self.rules.is_visible()
    }

    pub fn plays_by_itself(&self) -> bool {
        self.rules.auto_play()
    }

    pub fn has_film_ended(&self) -> bool {
        self.rules.has_video_ended()
    }

    /// Whether an answer is for the one that is on its way now.
    pub fn waits_for(&self, advance: u32) -> bool {
        self.is_advancing && self.advance == advance
    }

    /// The film goes somewhere else, or starts again.
    pub fn film_goes_on(&mut self) {
        self.ended_at = None;
    }

    /// Nothing is left to play. The place counts too: a seek can come from elsewhere.
    fn is_film_over(&self, position: f64) -> bool {
        self.has_film_ended() || self.ended_at.is_some_and(|end| position >= end - 1.0)
    }

    pub fn look(&self, focus: Focus) -> Option<CardLook> {
        let next = self.next.as_ref().filter(|_| self.is_visible)?;
        Some(CardLook {
            title: next.title.clone(),
            still: next.still.clone(),
            countdown: self.rules.countdown(),
            focus,
        })
    }
}

impl PlayerFace {
    /// Of the tick: finds the next episode, raises the card, and lets its time run.
    pub(super) fn update_up_next(&mut self, cx: &mut Cx) {
        let facts = cx.facts;
        let is_playing = facts.is_open() && facts.has_attempt() && facts.is_started();
        if !is_playing || self.up_next.is_advancing || self.opened.is_debug_url {
            return;
        }
        if !std::mem::replace(&mut self.up_next.was_asked, true) {
            self.apply_next_episode(self.next_episode_mode(), cx);
            self.ask_for_next_episode(cx);
        }
        if self.opened.title.kind != "episode" {
            return;
        }
        self.find_markers(cx);
        let credits = self.skip.markers.timeline.final_credits_start();
        let is_moving = facts.is_seeking() || facts.is_skipping();
        let up_next = &mut self.up_next;
        if up_next.next.is_none() {
            if !is_moving {
                up_next.rules.note_credits(facts.position, credits);
            }
            return;
        }
        let length = facts.raw_length();
        // Read every time: another device may change it while the episode plays.
        let prompt = self.settings.playback.next_up_prompt_seconds.value;
        let last = up_next.last_position.replace(facts.position);
        let is_due = last.is_some_and(|last| {
            let rules = &mut up_next.rules;
            rules.on_position(last, facts.position, length, credits, prompt, is_moving)
        });
        if is_due {
            self.show_card(cx);
        }
        let rules = &mut self.up_next.rules;
        if rules.tick(facts.now_ms, facts.position, length) {
            self.advance(cx);
        }
    }

    fn ask_for_next_episode(&mut self, cx: &mut Cx) {
        let Some(attempt) = self.attempt.as_ref().map(|attempt| attempt.number) else {
            return;
        };
        let title = &self.opened.title;
        let series = title.series_id.clone().filter(|id| !id.is_empty());
        if title.kind == "episode"
            && let Some(series) = series
            && let Some((season, episode)) = title.season_number.zip(title.episode_number)
        {
            cx.step(Step::Call(Call::NextEpisode(NextEpisode {
                attempt,
                series,
                season,
                episode,
                id: title.content_id.clone(),
                library: self.opened.library.clone(),
            })));
        }
        cx.step(Step::Call(Call::ReadSettings {
            attempt,
            viewer: self.settings.viewer,
        }));
    }

    pub(super) fn take_next_episode(&mut self, episode: Option<Episode>, cx: &mut Cx) {
        if !cx.facts.is_open() {
            return;
        }
        self.up_next.next = episode.map(|episode| {
            let (season, number) = (episode.season_number, episode.episode_number);
            let code = episode_code(Some(season), number, episode.episode_number_end);
            Next {
                title: format!("{code} · {}", episode.title).into(),
                still: None,
                episode,
            }
        });
        self.update_up_next_button(cx);
    }

    pub(super) fn next_episode_mode(&self) -> NextEpisodeMode {
        let playback = &self.settings.playback;
        if !playback.next_up_enabled.value {
            NextEpisodeMode::Off
        } else if playback.auto_play_next.value {
            NextEpisodeMode::AutoPlay
        } else {
            NextEpisodeMode::Ask
        }
    }

    /// Ask: the card waits without a countdown. Off: none comes by itself, and one that did goes.
    pub(super) fn apply_next_episode(&mut self, mode: NextEpisodeMode, cx: &mut Cx) {
        let facts = cx.facts;
        let position = if facts.has_attempt() {
            facts.position
        } else {
            0.0
        };
        let rules = &mut self.up_next.rules;
        let closes = rules.set_enabled(mode != NextEpisodeMode::Off);
        let plays = mode == NextEpisodeMode::AutoPlay;
        rules.set_auto_play(plays, facts.now_ms, position, facts.raw_length());
        // The shelf has a row for it.
        self.shelf.outdate();
        if closes {
            self.close_card(cx);
        }
    }

    /// The film's end, or a skip to it: Up Next, or back to where the player was opened from.
    pub(super) fn film_ended(&mut self, cx: &mut Cx) {
        self.up_next.rules.note_ended();
        self.up_next.ended_at = Some(cx.facts.position);
        // On its way to the next episode already, which can wait for the server.
        if self.up_next.is_advancing {
            return;
        }
        if self.up_next.next.is_none() {
            return cx.ask(Request::Leave);
        }
        match self.up_next.rules.on_ended(cx.facts.now_ms) {
            UpNextEnd::Advance => self.advance(cx),
            UpNextEnd::Show => self.show_card(cx),
            UpNextEnd::Leave => cx.ask(Request::Leave),
        }
    }

    /// The controls' button.
    pub(super) fn open_card(&mut self, cx: &mut Cx) {
        let up_next = &mut self.up_next;
        if !cx.facts.is_open()
            || up_next.is_advancing
            || up_next.next.is_none()
            || !up_next.rules.show_now()
        {
            return;
        }
        cx.log("player: up next requested");
        self.show_card(cx);
        self.update_up_next_button(cx);
    }

    fn show_card(&mut self, cx: &mut Cx) {
        let up_next = &mut self.up_next;
        let Some(next) = &mut up_next.next else {
            return;
        };
        up_next.card += 1;
        if next.still.is_none()
            && let Some(still) = &next.episode.still_url
        {
            let picture = Picture::Still { card: up_next.card };
            cx.step(Step::Picture(picture, still.clone()));
        }
        cx.log("player: up next shown");
        self.hide_controls(cx);
        self.up_next.is_visible = true;
        self.focus_over_film(Focus::PlayNext, cx);
    }

    pub(super) fn show_still(&mut self, card: u32, file: Option<std::path::PathBuf>) {
        let up_next = &mut self.up_next;
        if up_next.card == card
            && let Some(next) = &mut up_next.next
        {
            next.still = file.map(Into::into);
        }
    }

    pub(super) fn hide_card(&mut self) {
        self.up_next.is_visible = false;
        if self.focus.is_on_card() {
            self.focus = Focus::None;
        }
    }

    /// Hide, or Back: no countdown, and nothing plays by itself after this episode. One that is on its way stops.
    pub(super) fn dismiss_card(&mut self, cx: &mut Cx) {
        if self.up_next.is_advancing {
            return self.stop_advance(cx);
        }
        self.up_next.rules.dismiss();
        self.close_card(cx);
    }

    /// What is under way for the next episode is dropped, and this one plays on, unless it has ended.
    pub(super) fn stop_advance(&mut self, cx: &mut Cx) {
        let up_next = &mut self.up_next;
        up_next.is_advancing = false;
        up_next.title = None;
        up_next.rules.dismiss();
        let is_over = up_next.is_film_over(cx.facts.position);
        cx.log("player: up next stopped");
        cx.ask(Request::DropStart);
        self.hide_card();
        if is_over {
            return self.leave(cx);
        }
        if self.shelf.is_open() {
            self.close_shelf(cx);
        } else if self.controls.is_visible() {
            self.update_up_next_button(cx);
        } else {
            cx.ask(Request::FocusPage);
        }
    }

    fn close_card(&mut self, cx: &mut Cx) {
        self.hide_card();
        cx.ask(Request::FocusPage);
        // One that came at the end has nothing left to play.
        if self.up_next.has_film_ended() {
            self.leave(cx);
        }
    }

    pub(super) fn card_key(&mut self, key: Move, cx: &mut Cx) -> bool {
        match key {
            Move::Left => self.focus_over_film(Focus::PlayNext, cx),
            Move::Right => self.focus_over_film(Focus::Hide, cx),
            _ => return false,
        }
        true
    }

    /// A player of its own plays the next episode in place of this one. The writes of tracks that were picked during this
    /// one end first, so that the server starts the next with them.
    pub(super) fn advance(&mut self, cx: &mut Cx) {
        let up_next = &mut self.up_next;
        let Some(next) = up_next.next.as_ref().filter(|_| !up_next.is_advancing) else {
            return;
        };
        if !cx.facts.has_attempt() {
            return;
        }
        up_next.is_advancing = true;
        up_next.advance += 1;
        let advance = up_next.advance;
        cx.log("player: up next advance");
        cx.ask(Request::BeginStart);
        cx.step(Step::Call(Call::NextTitle {
            advance,
            id: next.episode.content_id.clone(),
            library: self.opened.library.clone(),
        }));
    }

    pub(super) fn take_next_title(&mut self, title: Option<Arc<Title>>, cx: &mut Cx) {
        if title.is_none() {
            return cx.ask(Request::GiveUp);
        }
        self.up_next.title = title;
        cx.step(Step::Call(Call::Auto {
            advance: self.up_next.advance,
            audio_language: self.settings.playback.known_audio_language(),
        }));
    }

    /// It starts with the tracks that its own page would show for Auto. Settings that can't be read leave the console's.
    pub(super) fn take_auto(&mut self, auto: AutoSettings, cx: &mut Cx) {
        let up_next = &mut self.up_next;
        let (Some(title), Some(next)) = (up_next.title.take(), &up_next.next) else {
            return;
        };
        let viewer = Viewer {
            display_match: self.console.display.clone(),
            auto: Some(auto.on(self.console.audio.clone())),
        };
        let launch = title.launch(viewer, None);
        // Fixed words only, never a track's name or language.
        cx.log(format!(
            "player: up next subtitle={}",
            match launch.subtitle_index {
                None => "unresolved",
                Some(index) if index < 0 => "off",
                Some(_) => "track",
            }
        ));
        // The viewer left the app meanwhile: nothing plays by itself on a return (behavior-spec PL-8).
        if cx.facts.is_suspended() {
            return;
        }
        let episode_number_end = next.episode.episode_number_end;
        let played = self.series_return(cx);
        self.hide_card();
        cx.ask(Request::PlayNext(Box::new(NextPlay {
            title,
            launch,
            episode_number_end,
            played,
        })));
    }

    /// The episode that the series' page goes on with: this one, or the next one once this is finished. None: no episode.
    pub(super) fn series_return(&self, cx: &Cx) -> Option<PlayedSeries> {
        let title = &self.opened.title;
        if title.kind != "episode" {
            return None;
        }
        let said = |id: &str| (!id.trim().is_empty()).then(|| id.to_owned());
        let series_id = said(title.series_id.as_deref()?)?;
        let episode_id = said(&title.content_id)?;
        let facts = &cx.facts;
        let is_watched = facts.has_attempt()
            && facts.duration > 0.0
            && facts.position / facts.duration > WATCHED;
        let is_finished = self.up_next.rules.is_finished() || is_watched;
        let next = self.up_next.next.as_ref().map(|next| &next.episode);
        Some(
            match next.filter(|next| is_finished && next.season_number > 0) {
                Some(next) => PlayedSeries {
                    series_id,
                    episode_id: next.content_id.clone(),
                    season: Some(next.season_number),
                    finished: None,
                },
                None => PlayedSeries {
                    series_id,
                    episode_id,
                    season: title.season_number,
                    finished: title.episode_number.filter(|_| is_finished),
                },
            },
        )
    }
}
