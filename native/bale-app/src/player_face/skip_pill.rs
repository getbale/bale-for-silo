//! Skip Intro, Skip Recap and Skip Credits: one pill at the bottom right (bale-core's skip_markers.rs decides which and
//! when). It shows for 10 s and takes focus as it appears, unless a scrub or a held trigger has the input. An offer whose
//! time ran out is back while the controls are up, as a plain button. The shelf, the Up Next card and the error page cover
//! it. When it hides with the focus, that goes to the bar while the controls are up, else to the page.

use bale_core::playback_stats::labels::trimmed_number;
use bale_core::skip_markers::{
    IntroSkipMode, MarkerKind, MarkerTimeline, PAUSE_GRACE_MS, PROMPT_MS, PlaybackSkipMarkers,
    PromptActivity, SkipFacts, SkipMarkerSeek, SkipPillKind, SkipPillState, ends_playback,
};
use bale_core::viewer_settings::AskMode;

use super::calls::Call;
use super::facts::Media;
use super::focus::{Focus, Move};
use super::pieces::{FillRun, SkipLook};
use super::request::{Request, Step};
use super::{Cx, PlayerFace};

pub fn label(kind: SkipPillKind) -> &'static str {
    match kind {
        SkipPillKind::SkipIntro => "Skip Intro",
        SkipPillKind::WatchIntro => "Watch Intro",
        SkipPillKind::SkipRecap => "Skip Recap",
        SkipPillKind::SkipCredits => "Skip Credits",
    }
}

/// The small line over it.
pub fn caption(kind: SkipPillKind) -> Option<&'static str> {
    (kind == SkipPillKind::WatchIntro).then_some("Intro skipped")
}

/// As the log and the debug server have it.
fn word(kind: SkipPillKind) -> &'static str {
    match kind {
        SkipPillKind::SkipIntro => "SkipIntro",
        SkipPillKind::WatchIntro => "WatchIntro",
        SkipPillKind::SkipRecap => "SkipRecap",
        SkipPillKind::SkipCredits => "SkipCredits",
    }
}

fn intro_mode(setting: AskMode) -> IntroSkipMode {
    match setting {
        AskMode::Never => IntroSkipMode::Never,
        AskMode::Ask => IntroSkipMode::Ask,
        AskMode::Always => IntroSkipMode::Always,
    }
}

/// The marks of the file that plays: the title's at once (the first of each kind), then the file's own (all of them, and
/// those that the server fills in online for the file it is asked for).
#[derive(Debug)]
pub struct Markers {
    /// The attempt and the file; None: nobody asked yet.
    of: Option<(u64, Option<String>)>,
    /// The file, as the rules take it.
    file_key: Option<Vec<u16>>,
    pub timeline: MarkerTimeline,
    source: &'static str,
}

impl Default for Markers {
    fn default() -> Self {
        Self {
            of: None,
            file_key: None,
            timeline: MarkerTimeline::empty(),
            source: "none",
        }
    }
}

/// The countdown as it was sent: it is sent again when it stops or goes on.
#[derive(Clone, Copy, Debug)]
struct Sampled {
    run: i32,
    from: f64,
    is_running: bool,
    seen: f64,
}

pub struct SkipPill {
    rules: PlaybackSkipMarkers,
    pub markers: Markers,
    /// The one that was shown last, by which a new one is known.
    last: Option<(SkipPillKind, i32, bool)>,
    pub is_visible: bool,
    fill: Option<Sampled>,
}

impl Default for SkipPill {
    fn default() -> Self {
        Self {
            rules: PlaybackSkipMarkers::new(PROMPT_MS, PAUSE_GRACE_MS),
            markers: Markers::default(),
            last: None,
            is_visible: false,
            fill: None,
        }
    }
}

impl SkipPill {
    pub fn pill(&self) -> Option<SkipPillState> {
        self.rules.pill()
    }

    /// The rules say only how far the countdown is; one that moved since the last look runs.
    fn sample(&mut self, pill: &SkipPillState) {
        if !pill.timed {
            self.fill = None;
            return;
        }
        let last = self.fill.filter(|last| last.run == pill.run);
        let is_running = match last {
            Some(last) => pill.progress != last.seen,
            None => pill.progress < 1.0,
        };
        self.fill = Some(match last {
            Some(last) if last.is_running == is_running => Sampled {
                seen: pill.progress,
                ..last
            },
            _ => Sampled {
                run: pill.run,
                from: pill.progress,
                is_running,
                seen: pill.progress,
            },
        });
    }

    pub fn look(&self, is_focused: bool, is_lifted: bool, animates: bool) -> Option<SkipLook> {
        let pill = self.pill().filter(|_| self.is_visible)?;
        let run = |fill: Sampled| FillRun {
            from: fill.from,
            ms: if fill.is_running {
                (1.0 - fill.from) * PROMPT_MS as f64
            } else {
                0.0
            },
        };
        Some(SkipLook {
            kind: pill.kind,
            fill: self.fill.map(run),
            is_focused,
            is_lifted,
            animates,
        })
    }
}

impl PlayerFace {
    /// A new attempt decides everything again, and reads the marks again.
    pub(super) fn reset_skip_pill(&mut self, cx: &mut Cx) {
        self.skip.rules.reset();
        self.skip.markers = Markers::default();
        self.hide_skip_pill(cx);
    }

    /// The marks of the file that plays are in `self.skip.markers` afterwards.
    pub(super) fn find_markers(&mut self, cx: &mut Cx) {
        let Some(attempt) = &self.attempt else {
            return;
        };
        let (number, file) = (attempt.number, attempt.marked_file());
        let known = self.skip.markers.of.as_ref();
        if known.is_some_and(|(of, known)| *of == number && known.as_deref() == file) {
            return;
        }
        let file = file.map(str::to_owned);
        if let Some(file) = file.clone().filter(|file| !file.is_empty()) {
            let attempt = number;
            cx.step(Step::Call(Call::Markers { attempt, file }));
        }
        self.skip.markers = Markers {
            timeline: self.opened.title.markers(file.as_deref()),
            file_key: file.as_ref().map(|file| file.encode_utf16().collect()),
            of: Some((number, file)),
            source: "detail",
        };
    }

    pub(super) fn take_markers(
        &mut self,
        attempt: u64,
        file: String,
        timeline: MarkerTimeline,
        cx: &mut Cx,
    ) {
        let asked = Some((attempt, Some(file)));
        if self.skip.markers.of != asked {
            return;
        }
        // Counts only, never times or titles.
        let count = |kind| timeline.count(kind);
        cx.log(format!(
            "player: markers intro={} recap={} credits={}",
            count(MarkerKind::Intro),
            count(MarkerKind::Recap),
            count(MarkerKind::Credits)
        ));
        self.skip.markers.timeline = timeline;
        self.skip.markers.source = "file";
    }

    /// Of the tick: a skip that happens by itself, and the pill.
    pub(super) fn update_skip_pill(&mut self, cx: &mut Cx) {
        let facts = cx.facts;
        let can_offer = facts.is_open() && !facts.is_suspended() && facts.has_attempt();
        if !can_offer || self.attempt.is_none() || self.opened.is_debug_url {
            self.hide_skip_pill(cx);
            return;
        }
        self.find_markers(cx);
        let playback = &self.settings.playback;
        let mode = intro_mode(playback.intro_skip_mode.value);
        let skips_credits = playback.auto_skip_credits.value;
        let is_presented = facts.is_shown() && !facts.has_error();
        let media = if is_presented {
            facts.media()
        } else {
            Media::None
        };
        // The viewer's pause, and the end, stop the countdown at once. A seek, a reload or a wait for the network do after a
        // moment, and none of them begins an offer.
        let activity = if facts.has_ended() || media == Media::Paused {
            PromptActivity::Paused
        } else if media == Media::Playing && !facts.is_seeking() && !facts.is_skipping() {
            PromptActivity::Playing
        } else {
            PromptActivity::Stalled
        };
        let covered = self.up_next.is_visible;
        let markers = &self.skip.markers;
        let due = self.skip.rules.update(&SkipFacts {
            markers: &markers.timeline,
            position: facts.heading(),
            file_key: markers.file_key.as_deref(),
            mode,
            auto_skip_credits: skips_credits,
            activity,
            presented: is_presented,
            loading: facts.is_loading(),
            covered,
            controls_up: self.controls.is_visible()
                && !self.shelf.is_open()
                && !covered
                && !self.controls.is_scrubbing(),
            now_ms: facts.now_ms,
        });
        if let Some(skip) = due {
            self.skip_to(&skip, cx);
        }
        self.show_skip_pill(cx);
    }

    /// A seek without a word. One to the film's end ends playback there: Up Next at once, or the player closes. A real seek
    /// would land some seconds before the end and play those first.
    fn skip_to(&mut self, skip: &SkipMarkerSeek, cx: &mut Cx) {
        let length = cx.facts.length();
        let target = length.map_or(skip.target, |end| skip.target.min(end));
        cx.log(format!(
            "player: skip {}{} target={}",
            word(skip.kind),
            if skip.automatic { " auto" } else { "" },
            trimmed_number(target)
        ));
        if !ends_playback(target, cx.facts.raw_length()) {
            self.seek_to(target, cx);
        } else if cx.facts.is_open() && !cx.facts.is_suspended() && cx.facts.is_shown() {
            cx.log("player: skip reached the end of the file; ending playback");
            cx.ask(Request::EndAt(target));
            cx.facts.position = target;
            self.film_ended(cx);
        }
    }

    fn show_skip_pill(&mut self, cx: &mut Cx) {
        let is_covered = self.shelf.is_open() || self.up_next.is_visible || cx.facts.has_error();
        let Some(pill) = self.skip.pill().filter(|_| !is_covered) else {
            // One that comes back from under a cover is a new one, and takes focus again.
            self.hide_skip_pill(cx);
            return;
        };
        let shown = Some((pill.kind, pill.run, pill.timed));
        let has_appeared = std::mem::replace(&mut self.skip.last, shown) != shown;
        self.skip.is_visible = true;
        self.skip.sample(&pill);
        if !has_appeared {
            return;
        }
        if pill.takes_focus {
            if !self.controls.is_scrubbing() && !self.hold.is_held() {
                self.focus_over_film(Focus::SkipPill, cx);
            }
        } else if self.focus == Focus::SkipPill {
            self.refocus_after_skip_pill(cx);
        }
    }

    pub(super) fn hide_skip_pill(&mut self, cx: &mut Cx) {
        self.skip.last = None;
        self.skip.fill = None;
        let was_visible = std::mem::take(&mut self.skip.is_visible);
        if was_visible && self.focus == Focus::SkipPill {
            self.focus = Focus::None;
            self.refocus_after_skip_pill(cx);
        }
    }

    /// The shelf, the card and the error page place their own focus.
    fn refocus_after_skip_pill(&mut self, cx: &mut Cx) {
        if self.shelf.is_open() || self.up_next.is_visible || cx.facts.has_error() {
            return;
        }
        if self.controls.is_visible() {
            self.focus_control("bar", cx);
        } else if !self.focus_quality_pill(cx) {
            cx.ask(Request::FocusPage);
        }
    }

    /// Select on it: on to the end of what it names, or back to the start of an intro that was skipped. False: no pill took
    /// the press.
    pub(super) fn choose_skip_pill(&mut self, cx: &mut Cx) -> bool {
        if !self.skip.is_visible || !cx.facts.is_open() || !cx.facts.has_attempt() {
            return false;
        }
        let Some(skip) = self.skip.rules.select(cx.facts.heading()) else {
            return false;
        };
        self.skip_to(&skip, cx);
        self.hide_skip_pill(cx);
        true
    }

    /// Back on one whose time runs: it goes, and the film plays on as it is.
    pub(super) fn dismiss_skip_pill(&mut self, cx: &mut Cx) -> bool {
        let Some(pill) = self.skip.pill().filter(|_| self.skip.is_visible) else {
            return false;
        };
        if !self.skip.rules.dismiss() {
            return false;
        }
        cx.log(format!("player: {} dismissed", word(pill.kind)));
        self.hide_skip_pill(cx);
        true
    }

    /// Down goes to the bar. The others stay: the triggers still skip, so the pill is never in the way of a seek.
    pub(super) fn skip_pill_key(&mut self, key: Move, cx: &mut Cx) {
        if key != Move::Down {
            return;
        }
        if self.controls.is_visible() {
            self.focus_control("bar", cx);
        } else {
            self.show_controls("play-pause", cx);
        }
    }

    /// Counts and kinds only, for the debug server's `where`.
    #[cfg(any(test, feature = "debug-probes"))]
    pub fn describe_skip_markers(&self) -> String {
        let markers = &self.skip.markers;
        let count = |kind| markers.timeline.count(kind);
        let playback = &self.settings.playback;
        let mode = match intro_mode(playback.intro_skip_mode.value) {
            IntroSkipMode::Always => "always",
            IntroSkipMode::Ask => "ask",
            IntroSkipMode::Never => "never",
        };
        let pill = self.skip.pill().map_or("none".to_owned(), |pill| {
            let timed = if pill.timed { "" } else { " (untimed)" };
            let covered = if self.skip.is_visible {
                ""
            } else {
                " (covered)"
            };
            format!("{}{timed}{covered}", word(pill.kind))
        });
        let on = |is_on: bool, yes, no| if is_on { yes } else { no };
        format!(
            "source={} intro={} recap={} credits={} mode={mode} auto_credits={} pill={pill} focused={}",
            markers.source,
            count(MarkerKind::Intro),
            count(MarkerKind::Recap),
            count(MarkerKind::Credits),
            on(playback.auto_skip_credits.value, "on", "off"),
            on(self.focus == Focus::SkipPill, "yes", "no"),
        )
    }
}
