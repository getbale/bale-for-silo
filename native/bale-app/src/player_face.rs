//! The player's face: what the viewer sees over the film and what their keys do there. That is the controls and their bar,
//! the Options shelf, the skip pill, the buffering pill, the Up Next card, the feedback of a skip, the start screen, the bar
//! of a wait and the notices.
//!
//! There is one for each visit to the player, and it is told when another attempt at the film begins. It is a state: every
//! call into it brings the [`Facts`] of the film, goes on without waiting for anything, and leaves [`Step`]s, to be done in
//! their order. It draws through [`Drawing`]. The film itself, seeking and the session with the server are the host's.

mod back;
mod buffering_pill;
pub mod calls;
mod controls;
#[cfg(any(test, feature = "debug-probes"))]
pub mod debug;
pub mod drawing;
pub mod facts;
mod feedback;
mod focus;
pub mod guarded;
mod hold_scan;
mod keys;
mod layer;
mod next_search;
mod notice;
mod overlay;
mod pieces;
pub mod request;
mod shelf;
mod skip_pill;
mod spinner;
mod start_screen;
#[cfg(test)]
mod tests;
mod texts;
pub use texts::headline;
mod tracks;
mod up_next;

use std::path::PathBuf;
use std::sync::Arc;

use bale_core::api::ApiError;
use bale_core::buffering::{Notice, Pill};
use bale_core::calendar_calls::clock::Region;
use bale_core::catalog::title::Title;
use bale_core::formatting::DisplayMatch;
use bale_core::models::{DecodeClaim, PlaybackPlan};
use bale_core::playback_closed_captions::ClosedCaptionsState;
use bale_core::playback_stats::rows::ShelfArgs;
use bale_core::title_choice::{AudioCapabilities, AutoSettings};
use bale_core::viewer_settings::{KnownSettings, ViewerSettings};
use ui::player_content::Event;

use calls::{Answer, Call};
use controls::Controls;
use drawing::Drawing;
use facts::Facts;
use feedback::Feedback;
use focus::Focus;
use hold_scan::HoldScan;
use keys::Keys;
pub use keys::Press;
use overlay::Overlay;
use request::{Picture, Request, Step, Timer};
use shelf::OptionsShelf;
use skip_pill::SkipPill;
use start_screen::StartScreen;
use tracks::Tracks;
use up_next::UpNext;

/// What the player was opened with.
#[derive(Clone, Debug)]
pub struct Opened {
    pub title: Arc<Title>,
    /// The one it was opened from.
    pub library: Option<String>,
    /// The file that the viewer picked. None: Auto.
    pub file: Option<String>,
    /// The second that the viewer asked for.
    pub override_position: Option<f64>,
    /// It goes on exactly there, without a step back.
    pub keeps_place: bool,
    /// The last episode its file plays, when the page it comes from knows that.
    pub episode_number_end: Option<i64>,
    /// A film of the debug server's, of which no server knows anything.
    pub is_debug_url: bool,
}

/// What doesn't change during a visit.
#[derive(Clone, Debug, Default)]
pub struct Console {
    pub clock: Region,
    /// The server's address, for the pictures that a title names without one.
    pub server: String,
    pub display: Option<DisplayMatch>,
    pub audio: AudioCapabilities,
}

/// What plays, as the server has decided it.
#[derive(Clone)]
pub struct Playing {
    pub plan: PlaybackPlan,
    /// The tracks that were asked for, where the plan names none.
    pub audio_index: Option<i32>,
    pub subtitle_index: Option<i32>,
    pub decoders: Vec<DecodeClaim>,
    /// Tells a plan from the one before.
    number: u32,
}

impl Playing {
    pub fn new(plan: PlaybackPlan, (audio, subtitle): (Option<i32>, Option<i32>)) -> Self {
        Self {
            plan,
            audio_index: audio,
            subtitle_index: subtitle,
            decoders: Vec::new(),
            number: 0,
        }
    }
}

struct Attempt {
    number: u64,
    /// The file that the start named.
    file: Option<String>,
    playing: Option<Playing>,
    plans: u32,
    notice: notice::VersionNotice,
}

impl Attempt {
    fn source_file(&self) -> Option<&str> {
        let source = self.playing.as_ref()?.plan.source.as_ref()?;
        source.media_file_id.as_deref()
    }

    fn playing_file(&self) -> Option<&str> {
        let effective = || {
            let playing = self.playing.as_ref()?;
            playing.plan.effective_media_file_id.as_deref()
        };
        let file = self.source_file().or_else(effective);
        file.or(self.file.as_deref())
    }

    /// Whose marks count.
    fn marked_file(&self) -> Option<&str> {
        self.source_file().or(self.file.as_deref())
    }
}

/// The host's element with the drawing, as the host was last told.
#[derive(Debug, Default)]
struct Host {
    is_shown: bool,
    takes_focus: bool,
}

pub struct PlayerFace {
    opened: Opened,
    console: Console,
    viewer_settings: ViewerSettings,
    /// As they were at the last call into the face.
    settings: KnownSettings,
    settings_version: u64,
    attempt: Option<Attempt>,
    keys: Keys,
    controls: Controls,
    hold: HoldScan,
    feedback: Feedback,
    focus: Focus,
    shelf: OptionsShelf,
    tracks: Tracks,
    skip: SkipPill,
    quality: buffering_pill::QualityPill,
    up_next: UpNext,
    start: StartScreen,
    told: notice::Told,
    overlay: Overlay,
    host: Host,
    /// What Narrator said last.
    announced: String,
    layer_has_failed: bool,
    #[cfg(any(test, feature = "debug-probes"))]
    pane: pieces::stats::Pane,
}

impl PlayerFace {
    #[cfg(any(test, feature = "debug-probes"))]
    fn pane_number(&self) -> u32 {
        self.pane.number()
    }

    #[cfg(not(any(test, feature = "debug-probes")))]
    fn pane_number(&self) -> u32 {
        0
    }
}

/// One call into the face.
struct Cx<'a> {
    facts: Facts,
    drawing: &'a mut dyn Drawing,
    steps: Vec<Step>,
}

impl Cx<'_> {
    fn step(&mut self, step: Step) {
        self.steps.push(step);
    }

    fn ask(&mut self, request: Request) {
        self.step(Step::Ask(request));
    }

    fn log(&mut self, line: impl Into<String>) {
        self.ask(Request::Log(line.into()));
    }

    /// The place counts from now on, as it does once the host has the request.
    fn seek(&mut self, target: f64) {
        self.facts.skip_target = target;
        self.ask(Request::SeekTo(target));
    }
}

/// Every call has these: what the host knows of the film, and what the face draws on.
pub type Now<'a> = (Facts, &'a mut dyn Drawing);

impl PlayerFace {
    pub fn new(opened: Opened, console: Console, viewer_settings: ViewerSettings) -> Self {
        Self {
            opened,
            console,
            settings: viewer_settings.known(),
            viewer_settings,
            settings_version: 0,
            attempt: None,
            keys: Keys::default(),
            controls: Controls::default(),
            hold: HoldScan::default(),
            feedback: Feedback::default(),
            focus: Focus::None,
            shelf: OptionsShelf::default(),
            tracks: Tracks::default(),
            skip: SkipPill::default(),
            quality: buffering_pill::QualityPill::default(),
            up_next: UpNext::default(),
            start: StartScreen::default(),
            told: notice::Told::default(),
            overlay: Overlay::default(),
            host: Host::default(),
            announced: String::new(),
            layer_has_failed: false,
            #[cfg(any(test, feature = "debug-probes"))]
            pane: pieces::stats::Pane::default(),
        }
    }

    /// Does `work`, and then draws once what looks different.
    fn enter<T>(
        &mut self,
        (facts, drawing): Now,
        work: impl FnOnce(&mut Self, &mut Cx) -> T,
    ) -> (T, Vec<Step>) {
        if let Some((version, known)) = self.viewer_settings.changed_since(self.settings_version) {
            (self.settings_version, self.settings) = (version, known);
        }
        let mut cx = Cx {
            facts,
            drawing,
            steps: Vec::new(),
        };
        let answer = work(self, &mut cx);
        self.draw_shelf(&mut cx);
        self.draw_overlay(&mut cx);
        if cx.drawing.has_failed() && !self.layer_has_failed {
            self.fail_layer(&mut cx);
        }
        (answer, cx.steps)
    }

    /// The film is started, again or for the first time. What is known of the visit stays.
    pub fn begin_attempt(&mut self, number: u64, now: Now) -> Vec<Step> {
        self.note_attempt(number);
        self.enter(now, Self::reset_skip_pill).1
    }

    fn note_attempt(&mut self, number: u64) {
        self.up_next.film_goes_on();
        self.attempt = Some(Attempt {
            number,
            file: None,
            playing: None,
            plans: 0,
            notice: notice::VersionNotice::default(),
        });
    }

    /// The server's decision on the file `file`, the first one or a new one.
    pub fn take_plan(&mut self, file: Option<String>, mut playing: Playing) {
        if let Some(attempt) = &mut self.attempt {
            attempt.plans += 1;
            playing.number = attempt.plans;
            attempt.file = file;
            attempt.playing = Some(playing);
        }
    }

    /// The console's outputs as they are now, which decide the tracks of the next episode.
    pub fn outputs_changed(&mut self, audio: AudioCapabilities, display: Option<DisplayMatch>) {
        (self.console.audio, self.console.display) = (audio, display);
    }

    /// Ten times a second. True: something of the face stands before the buffering pill.
    pub fn tick(&mut self, now: Now) -> (bool, Vec<Step>) {
        self.enter(now, |face, cx| {
            face.update_wait(cx);
            face.update_hold_scan(cx);
            face.update_up_next(cx);
            face.update_feedback(cx);
            face.update_controls(false, cx);
            // It goes before the buffering pill, so that has to know of it.
            face.update_skip_pill(cx);
            face.update_version_notice(cx);
            face.shelf.is_open()
                || face.up_next.is_visible
                || cx.facts.has_error()
                || face.skip.is_visible
        })
    }

    /// The host began or ended to wait for the film.
    pub fn wait_changed(&mut self, now: Now) -> Vec<Step> {
        self.enter(now, Self::update_wait).1
    }

    /// The film's first picture is there.
    pub fn film_began(&mut self, now: Now) -> Vec<Step> {
        self.enter(now, Self::begin_film).1
    }

    pub fn film_ends(&mut self, now: Now) -> Vec<Step> {
        self.enter(now, Self::film_ended).1
    }

    /// Any key, before whatever has the focus gets it. True: it goes no further.
    pub fn key(&mut self, press: Press, now: Now) -> (bool, Vec<Step>) {
        self.enter(now, |face, cx| face.player_key(press, cx))
    }

    /// A key that comes to the host's element with the drawing.
    /// `sent`: the key that the device sent, which the system may have changed into `press`'s.
    pub fn key_in_layer(&mut self, press: Press, sent: i32, now: Now) -> (bool, Vec<Step>) {
        self.enter(now, |face, cx| face.layer_key(press, sent, cx))
    }

    pub fn back(&mut self, now: Now) -> Vec<Step> {
        self.enter(now, Self::go_back).1
    }

    /// The host's element got the keyboard focus or lost it.
    pub fn host_focus(&mut self, has_focus: bool, now: Now) -> Vec<Step> {
        let set = |face: &mut Self, cx: &mut Cx| {
            let is_active = has_focus && face.focus == Focus::None;
            cx.drawing.set_active(is_active);
        };
        self.enter(now, set).1
    }

    /// From the drawn controls.
    pub fn drawn(&mut self, event: Event, now: Now) -> Vec<Step> {
        self.enter(now, |face, cx| face.control_event(event, cx)).1
    }

    /// The layer has another size.
    pub fn resized(&mut self, now: Now) -> Vec<Step> {
        self.enter(now, |_, _| ()).1
    }

    /// A press on the system's own controls, a remote's too.
    pub fn system_skip(&mut self, forward: bool, now: Now) -> Vec<Step> {
        self.enter(now, |face, cx| face.skip(forward, cx)).1
    }

    /// The system's Play or Pause. False: the key of the same press was here already.
    pub fn accepts_system_toggle(&mut self, now_ms: i64) -> bool {
        self.keys.accepts_system_toggle(now_ms)
    }

    /// The film is taken from the screen, or a skip came to nothing: nothing says where it went.
    pub fn hide_skip_feedback(&mut self, now: Now) -> Vec<Step> {
        self.enter(now, |face, _| face.feedback.hide()).1
    }

    pub fn quality_pill(&mut self, pill: Option<Pill>, now: Now) -> Vec<Step> {
        self.enter(now, |face, cx| face.take_quality_pill(pill, cx))
            .1
    }

    pub fn quality_pill_came(&mut self, pill: Option<Pill>, now: Now) -> Vec<Step> {
        self.enter(now, |face, cx| face.quality_pill_appeared(pill, cx))
            .1
    }

    pub fn quality_changed(&mut self, notice: Notice, now: Now) -> Vec<Step> {
        self.enter(now, |face, cx| face.quality_notice(notice, cx))
            .1
    }

    /// Another track plays, or the closed captions stand differently.
    pub fn tracks(&mut self, captions: ClosedCaptionsState, now: Now) -> Vec<Step> {
        self.enter(now, |face, cx| face.take_tracks(captions, cx)).1
    }

    /// A pick from the shelf has ended, whatever became of it.
    pub fn pick_ended(&mut self, now: Now) -> Vec<Step> {
        self.enter(now, |face, _| {
            if face.shelf.is_open() {
                face.fill_track_rows();
            }
        })
        .1
    }

    /// The host asks for them, as [`Request::ReadFigures`] did, once a second while this is true.
    pub fn shows_figures(&self) -> bool {
        self.shelf.is_open()
    }

    pub fn figures(&mut self, figures: Option<&ShelfArgs>, now: Now) -> Vec<Step> {
        self.enter(now, |face, _| face.take_figures(figures)).1
    }

    /// The spinner's least time isn't over yet: an error waits for it.
    pub fn shows_wait(&self) -> bool {
        self.start.is_spinner_visible()
    }

    pub fn answered(
        &mut self,
        call: Call,
        answer: Result<Answer, ApiError>,
        now: Now,
    ) -> Vec<Step> {
        self.enter(now, |face, cx| face.take_answer(call, answer, cx))
            .1
    }

    pub fn picture(&mut self, picture: Picture, file: Option<PathBuf>, now: Now) -> Vec<Step> {
        self.enter(now, |face, cx| match picture {
            Picture::Backdrop { start } => face.show_backdrop(start, file),
            Picture::Logo { start } => face.show_logo(start, file),
            Picture::Still { card } => face.show_still(card, file),
            Picture::Chapter { shelf, index } => face.show_chapter_picture(shelf, index, file, cx),
        })
        .1
    }

    pub fn waited(&mut self, timer: Timer, now: Now) -> Vec<Step> {
        let Timer::StartFaded { start } = timer;
        self.enter(now, |face, cx| face.end_start_fade(start, cx)).1
    }

    /// The viewer leaves the player or the app: the page that it was opened from goes on with what played.
    pub fn record_return(&mut self, now: Now) -> Vec<Step> {
        self.enter(now, |face, cx| {
            let played = face.series_return(cx);
            cx.ask(Request::RecordReturn(played));
        })
        .1
    }

    /// The host is no longer active: everything goes, and nothing comes any more.
    pub fn shut_down(&mut self, now: Now) -> Vec<Step> {
        self.enter(now, |face, cx| {
            face.feedback.hide();
            face.start.waits = false;
            face.start.look = None;
            face.close_layer(cx);
        })
        .1
    }

    fn take_answer(&mut self, call: Call, answer: Result<Answer, ApiError>, cx: &mut Cx) {
        let number = self.attempt.as_ref().map(|attempt| attempt.number);
        let is_current = |attempt: u64| number == Some(attempt) && cx.facts.has_attempt();
        let answer = match answer {
            Ok(answer) => answer,
            Err(error) => return self.call_failed(&call, &error, cx),
        };
        match (call, answer) {
            (Call::SeriesLogo { start, .. }, Answer::Logo(logo)) => self.read_logo(start, logo, cx),
            (Call::Markers { attempt, file }, Answer::Markers(Some(markers)))
                if is_current(attempt) =>
            {
                self.take_markers(attempt, file, markers, cx);
            }
            (Call::NextEpisode(next), Answer::NextEpisode(episode)) => {
                let answer = is_current(next.attempt).then_some(episode);
                self.take_next_episode(next.attempt, answer, cx);
            }
            (Call::ReadSettings { attempt, .. }, _)
                if is_current(attempt) && cx.facts.is_open() =>
            {
                self.apply_next_episode(self.next_episode_mode(), cx);
            }
            (Call::NextTitle { advance, .. }, Answer::NextTitle(title))
                if self.up_next.waits_for(advance) =>
            {
                self.take_next_title(Some(title), cx);
            }
            (Call::Auto { advance, .. }, Answer::Auto(auto)) if self.up_next.waits_for(advance) => {
                self.take_auto(auto, cx);
            }
            _ => {}
        }
    }

    /// The film plays on whatever fails here. Who makes the calls logs the reason.
    fn call_failed(&mut self, call: &Call, error: &ApiError, cx: &mut Cx) {
        // The viewer has gone, and with them whoever asked.
        if matches!(error, ApiError::Stopped) {
            return;
        }
        match call {
            Call::SeriesLogo { start, .. } => self.show_title(*start),
            // What is known is what counts, not what was wanted.
            Call::SaveMode { attempt, .. } => {
                let number = self.attempt.as_ref().map(|attempt| attempt.number);
                if number == Some(*attempt) && cx.facts.is_active() {
                    self.apply_next_episode(self.next_episode_mode(), cx);
                }
            }
            Call::NextEpisode(next) => self.take_next_episode(next.attempt, None, cx),
            Call::NextTitle { advance, .. } if self.up_next.waits_for(*advance) => {
                self.take_next_title(None, cx);
            }
            Call::Auto { advance, .. } if self.up_next.waits_for(*advance) => {
                self.take_auto(AutoSettings::default(), cx);
            }
            _ => {}
        }
    }
}
