//! The controls over the film: a bar and a row of buttons (TvPlayerScreen.kt TvPlayerIdleOverlay). They hide after 5 s
//! without a key, also while paused, but not while the bar shows where a scrub would go.

use std::sync::Arc;

use bale_core::playback_input::{
    CONTROLS_HIDE_AFTER_MS, ControlsState, ScrubState, chapter_target,
};
use bale_core::playback_seek::skip_target;
use ui::player::At;
use ui::player_content::{Button, Content, Event, Progress};

use super::facts::{Facts, Media};
use super::feedback::Label;
use super::focus::Focus;
use super::request::Request;
use super::shelf::Tab;
use super::texts::Clocks;
use super::{Cx, PlayerFace, texts};

const REDRAW_MS: i64 = 250;
/// How long the subtitles take to make room.
const LIFT_MS: u32 = 160;

/// What the bar shows, in numbers: it is written and sent only when one of them changed.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Shown {
    clocks: Clocks,
    has_hours: bool,
    is_playing: bool,
    is_scrubbing: bool,
}

#[derive(Debug)]
pub struct Controls {
    state: ControlsState,
    scrub: ScrubState,
    updated_at: i64,
    offers_up_next: bool,
    sent: Option<Content>,
    sent_progress: Option<Shown>,
    are_subtitles_covered: bool,
    are_subtitles_hidden: bool,
}

impl Default for Controls {
    fn default() -> Self {
        Self {
            state: ControlsState::new(CONTROLS_HIDE_AFTER_MS),
            scrub: ScrubState::default(),
            updated_at: 0,
            offers_up_next: false,
            sent: None,
            sent_progress: None,
            are_subtitles_covered: false,
            are_subtitles_hidden: false,
        }
    }
}

impl Controls {
    pub fn is_visible(&self) -> bool {
        self.state.is_visible()
    }

    pub fn is_scrubbing(&self) -> bool {
        self.scrub.preview().is_some()
    }

    /// Any key keeps them up.
    pub fn keep_up(&mut self, now_ms: i64) {
        self.state.input(now_ms);
    }

    /// Their state alone; what is drawn is the caller's.
    pub fn put_away(&mut self) {
        self.scrub.cancel();
        self.state.hide();
    }

    /// Nothing of them is on the layer that comes next.
    pub fn forget_sent(&mut self) {
        self.sent = None;
        self.sent_progress = None;
    }
}

/// What a button does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Does {
    SkipBack,
    Toggle,
    SkipForward,
    OpenCard,
    Open(Tab),
    Close,
}

impl PlayerFace {
    fn buttons(&self) -> Vec<(Does, Button)> {
        let icon = |glyph: &str, name: &str| Button {
            glyph: glyph.to_owned(),
            name: name.to_owned(),
            ..Button::default()
        };
        let named = |glyph, name, label: &str, value: &str| Button {
            label: label.to_owned(),
            value: value.to_owned(),
            right: true,
            ..icon(glyph, name)
        };
        let mut row = vec![
            (Does::SkipBack, icon("skip-back", "Skip back 10 seconds")),
            (Does::Toggle, icon("play-pause", "Play")),
            (
                Does::SkipForward,
                icon("skip-forward", "Skip forward 30 seconds"),
            ),
        ];
        if self.controls.offers_up_next {
            let button = named("up-next", "Up Next", "Up next", "");
            row.push((Does::OpenCard, button));
        }
        let tracks = &self.tracks;
        if tracks.has_audio_choice {
            let button = named("audio", "Audio", "Audio", &tracks.audio);
            row.push((Does::Open(Tab::Audio), button));
        }
        let subtitles = named("subtitles", "Subtitles", "Subtitles", &tracks.subtitles);
        row.push((Does::Open(Tab::Subtitles), subtitles));
        let options = named("options", "Options", "Options", "");
        row.push((Does::Open(Tab::Info), options));
        row.push((Does::Close, named("close", "Close", "Close", "")));
        row
    }

    /// Sends what the controls show, when it is something else.
    pub(super) fn send_controls(&mut self, cx: &mut Cx) {
        if !cx.drawing.is_open() || self.attempt.is_none() || !cx.facts.has_attempt() {
            return;
        }
        let title = &self.opened.title;
        let content = Content {
            eyebrow: texts::eyebrow(title, self.opened.episode_number_end),
            title: texts::headline(title).to_owned(),
            buttons: self
                .buttons()
                .into_iter()
                .map(|(_, button)| button)
                .collect(),
            chapters: self.chapter_gaps(&cx.facts),
        };
        if self.controls.sent.as_ref() != Some(&content) {
            self.controls.sent = Some(content.clone());
            cx.drawing.set_controls(content);
        }
    }

    /// Where the bar is broken, as shares of it: none at its start or its end.
    fn chapter_gaps(&self, facts: &Facts) -> Vec<f32> {
        let Some(length) = facts.length() else {
            return Vec::new();
        };
        let starts = self.playing_file().and_then(|file| file.chapters.as_ref());
        let starts = starts.into_iter().flatten().filter_map(|c| c.start_seconds);
        let inside = starts.filter(|start| *start > 1.0 && *start < length - 1.0);
        inside.map(|start| (start / length) as f32).collect()
    }

    pub(super) fn update_up_next_button(&mut self, cx: &mut Cx) {
        let is_offered = self.up_next.is_offered();
        if self.controls.offers_up_next != is_offered {
            self.controls.offers_up_next = is_offered;
            self.send_controls(cx);
        }
    }

    /// `focus`: a button's glyph, or the bar for anything that is none.
    pub(super) fn show_controls(&mut self, focus: &str, cx: &mut Cx) {
        if !cx.facts.is_open() || !cx.facts.has_attempt() || !self.ensure_layer(false, cx) {
            return;
        }
        self.controls.state.show(cx.facts.now_ms);
        self.feedback.hide();
        self.update_track_values();
        self.update_up_next_button(cx);
        self.show_host(true, cx);
        self.let_host_focus(true, cx);
        self.send_controls(cx);
        self.update_controls(true, cx);
        cx.drawing.show_controls(true);
        self.focus_control(focus, cx);
    }

    pub(super) fn hide_controls(&mut self, cx: &mut Cx) {
        if !self.controls.is_visible() {
            return;
        }
        self.controls.put_away();
        self.take_controls_down(cx);
        // A pill that has the focus keeps it, and one that is there takes it back.
        if self.focus != Focus::SkipPill && !self.focus_quality_pill(cx) {
            cx.ask(Request::FocusPage);
        }
    }

    /// The drawing's half of it. What lies over the film stays on the same layer.
    pub(super) fn take_controls_down(&mut self, cx: &mut Cx) {
        if cx.drawing.is_open() {
            cx.drawing.show_controls(false);
        }
        self.let_host_focus(self.focus != Focus::None, cx);
        if !self.overlay.is_shown() {
            self.show_host(false, cx);
        }
    }

    pub(super) fn focus_control(&mut self, glyph: &str, cx: &mut Cx) {
        if !cx.drawing.is_open() {
            return;
        }
        self.focus = Focus::None;
        cx.drawing.set_active(true);
        let row = self.buttons();
        let place = row.iter().position(|(_, button)| button.glyph == glyph);
        cx.drawing.focus(place.map_or(At::Bar, At::Button));
        cx.ask(Request::FocusHost);
    }

    /// The lines that the controls would cover rise clear of them (behavior-spec PL-9). Nothing is read through the shelf
    /// or the start screen: the subtitles hide under those.
    pub(super) fn update_subtitles(&mut self, cx: &mut Cx) {
        let is_hidden = !self.layer_has_failed && (self.shelf.is_open() || self.start.is_visible());
        if std::mem::replace(&mut self.controls.are_subtitles_hidden, is_hidden) != is_hidden {
            cx.ask(Request::HideSubtitles(is_hidden));
        }
        let is_covered =
            self.controls.is_visible() && !self.shelf.is_open() && !self.up_next.is_visible;
        let was_covered = &mut self.controls.are_subtitles_covered;
        if std::mem::replace(was_covered, is_covered) != is_covered {
            let milliseconds = if cx.facts.animates() { LIFT_MS } else { 0 };
            cx.ask(Request::CoverSubtitles {
                is_covered,
                milliseconds,
            });
        }
    }

    /// The bar and its clocks, some times a second, and the end of the controls' time. They go on under the shelf.
    pub(super) fn update_controls(&mut self, is_forced: bool, cx: &mut Cx) {
        self.update_subtitles(cx);
        let facts = cx.facts;
        let is_shelf_open = self.shelf.is_open();
        if !self.controls.is_visible() && !is_shelf_open {
            return;
        }
        let is_held = self.controls.is_scrubbing() || is_shelf_open;
        if self.controls.state.should_hide(facts.now_ms, is_held) {
            return self.hide_controls(cx);
        }
        if !is_forced && facts.now_ms - self.controls.updated_at < REDRAW_MS {
            return;
        }
        self.controls.updated_at = facts.now_ms;
        if !facts.has_attempt() || !cx.drawing.is_open() {
            return;
        }
        let is_scrubbing = self.controls.is_scrubbing();
        let position = self
            .hold
            .target()
            .or(self.controls.scrub.preview())
            .unwrap_or(facts.heading());
        let shown = Shown {
            clocks: Clocks::at(position, &facts, !is_scrubbing),
            has_hours: facts.length().is_some_and(|length| length >= 3600.0),
            is_playing: matches!(
                facts.media,
                Media::Playing | Media::Buffering | Media::Opening
            ),
            is_scrubbing,
        };
        if self.controls.sent_progress.replace(shown) != Some(shown) {
            cx.drawing.set_progress(Progress {
                fraction: shown.clocks.fraction as f32,
                elapsed: texts::clock(shown.clocks.elapsed, shown.has_hours),
                remaining: shown.clocks.remaining(&self.console.clock),
                playing: shown.is_playing,
                scrubbing: is_scrubbing,
            });
        }
    }

    /// What the drawn controls tell.
    pub(super) fn control_event(&mut self, event: Event, cx: &mut Cx) {
        let has_input =
            self.controls.is_visible() && !self.shelf.is_open() && self.focus == Focus::None;
        if !cx.facts.is_open() || !cx.drawing.is_open() || !has_input {
            return;
        }
        match event {
            Event::Focus(at, name) => {
                // Leaving the bar ends a scrub.
                if at != At::Bar && self.controls.is_scrubbing() {
                    self.cancel_scrub(cx);
                }
                self.announce(name, cx);
            }
            Event::Nudge(forward) if cx.facts.has_attempt() => {
                let (from, length) = (cx.facts.heading(), cx.facts.raw_length());
                self.controls.scrub.nudge(from, length, forward);
                self.update_controls(true, cx);
            }
            Event::Nudge(_) => {}
            Event::Chosen(At::Bar) => {
                match self.controls.scrub.commit() {
                    Some(target) => self.seek_to(target, cx),
                    None => cx.ask(Request::Toggle("scrubber")),
                }
                self.update_controls(true, cx);
            }
            Event::Chosen(At::Button(index)) => {
                let does = self.buttons().get(index).map(|(does, _)| *does);
                if let Some(does) = does {
                    self.press_button(does, cx);
                }
            }
        }
    }

    fn press_button(&mut self, does: Does, cx: &mut Cx) {
        match does {
            Does::SkipBack => self.skip(false, cx),
            Does::SkipForward => self.skip(true, cx),
            Does::Toggle => {
                cx.ask(Request::Toggle("button"));
                self.update_controls(true, cx);
            }
            Does::OpenCard => self.open_card(cx),
            Does::Open(tab) => self.open_shelf(tab, cx),
            Does::Close => self.leave(cx),
        }
    }

    pub(super) fn cancel_scrub(&mut self, cx: &mut Cx) {
        self.controls.scrub.cancel();
        self.update_controls(true, cx);
    }

    /// Presses during a seek build on where that goes, not on the film's clock: none is lost.
    pub(super) fn skip(&mut self, forward: bool, cx: &mut Cx) {
        if !cx.facts.can_seek() {
            return;
        }
        let target = skip_target(cx.facts.heading(), cx.facts.raw_length(), forward);
        self.feedback.label = None;
        self.seek_away(target, cx);
        self.show_feedback(if forward { 30 } else { -10 }, target, cx);
    }

    /// Without a word over the film. One that is there stays until its time is up: a scan's never becomes a change of nothing.
    pub(super) fn seek_to(&mut self, target: f64, cx: &mut Cx) {
        if cx.facts.can_seek() {
            self.seek_away(target, cx);
        }
    }

    fn seek_away(&mut self, target: f64, cx: &mut Cx) {
        self.up_next.film_goes_on();
        cx.seek(target);
    }

    /// The previous or the next chapter of the file that plays.
    pub(super) fn go_to_chapter(&mut self, forward: bool, cx: &mut Cx) {
        if !cx.facts.can_seek() {
            return;
        }
        let chapters = self
            .playing_file()
            .and_then(|file| file.chapters.as_deref());
        let chapters = chapters.unwrap_or_default();
        let start = |chapter: &Chapter| chapter.start_seconds.unwrap_or(f64::NAN);
        let starts: Vec<f64> = chapters.iter().map(start).collect();
        let from = cx.facts.heading();
        let Some(target) = chapter_target(&starts, from, forward) else {
            return;
        };
        let target = cx.facts.length().map_or(target, |end| target.min(end));
        let label = chapter_label(chapters, target);
        self.feedback.label = Some(label);
        self.seek_away(target, cx);
        let seconds = (target - from).round_ties_even() as i32;
        self.show_feedback(seconds, target, cx);
    }

    pub(super) fn show_feedback(&mut self, seconds: i32, target: f64, cx: &mut Cx) {
        self.feedback.show(seconds, target, cx.facts.now_ms);
        self.update_feedback(cx);
    }

    pub(super) fn update_feedback(&mut self, cx: &mut Cx) {
        let position = self.hold.target().unwrap_or(cx.facts.heading());
        let is_covered = self.controls.is_visible();
        self.feedback.update(&cx.facts, position, is_covered);
    }
}

type Chapter = bale_core::models::VersionChapter;

fn chapter_label(chapters: &[Chapter], target: f64) -> Label {
    let is_there = |start: f64| (start - target).abs() < 0.001;
    let found = chapters
        .iter()
        .find(|chapter| chapter.start_seconds.is_some_and(is_there));
    let name = found.and_then(|chapter| chapter.title.as_deref());
    if let Some(name) = name.map(str::trim).filter(|name| !name.is_empty()) {
        return Label::Chapter(name.into());
    }
    let mut starts: Vec<f64> = chapters.iter().filter_map(|c| c.start_seconds).collect();
    starts.sort_by(f64::total_cmp);
    match starts.into_iter().position(is_there) {
        Some(index) => Label::Chapter(Arc::from(format!("Chapter {}", index + 1))),
        None => Label::Fixed("Start"),
    }
}
