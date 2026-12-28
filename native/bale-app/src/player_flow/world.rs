//! What the flows see of the player at once: the film, the play, the controls and the subtitles. The owner of a visit has all of
//! them; in the tests they are pretended.

use std::sync::Arc;

use bale_core::buffering::{Mode, Notice, Pill};
use bale_core::catalog::title::Title;
use bale_core::film_opening::StreamKind;
use bale_core::playback_closed_captions::ClosedCaptionsState;
use bale_core::playback_plan::PlaybackPlan;
use bale_core::player_session::attempt::Asked;
use bale_core::player_subtitles::captions::Pick;
use bale_core::player_subtitles::{Moment, Started};
use bale_core::route::RouteDecision;
use bale_core::track_preferences::{PlayerTrackKind, PlayerTrackPlayed};

use super::debug::DebugRoute;
use super::errors::Trouble;
use super::films::{FilmNow, Reads};
use super::order::{Number, Order};
use crate::player_face::facts::Facts;
use crate::player_face::request::Request;

/// Everything here answers at once and never calls back.
pub trait World {
    /// Does one thing, after everything it was told before.
    fn order(&mut self, order: Order);

    // The film.

    /// A film that nothing is known of yet, by its number.
    fn new_film(&mut self) -> u64;
    fn film(&self, mount: u64) -> FilmNow;
    fn reads(&self, mount: u64) -> Reads;
    /// Plays or pauses an open film. True: its state changed with that, and [`Self::film`] says so already.
    fn run_film(&mut self, mount: u64, plays: bool) -> bool;
    /// How this console plays the attempt's film. The film keeps it for its opening.
    fn ask_opening(&mut self, question: OpeningQuestion<'_>) -> Opens;

    // The play, which the session keeps.

    fn take_plan(&mut self, play: Number, answer: Number) -> Result<Asked, Trouble>;
    /// The film's original can switch to this audio track by itself.
    fn switches_audio(&mut self, play: Number, audio: i32) -> bool;
    fn switched_audio(
        &mut self,
        play: Number,
        audio: i32,
    ) -> Result<(PlaybackPlan, Asked), Trouble>;
    fn pick_track(&mut self, play: Number, kind: PlayerTrackKind, index: i32) -> Option<TrackPick>;
    fn refuse_track(&mut self, play: Number, pick: Number);
    /// The picks that play now, once each.
    fn played_tracks(&mut self, play: Number) -> Vec<PlayerTrackPlayed>;
    /// The plan that plays now, for its summary. `is_wanted`: the server takes one.
    fn remember_plan(&mut self, play: Number) -> Option<RememberedPlan>;
    fn forget_play(&mut self, play: Number);

    // The controls. What they ask for comes back and is done by the flows.

    fn controls(&mut self, facts: Facts, news: ControlsNews) -> (bool, Vec<Request>);
    /// The sign of a wait is up, which an error waits for.
    fn shows_wait(&self) -> bool;
    fn shows_figures(&self) -> bool;

    // The subtitles.

    fn subtitles(&mut self, call: SubtitleCall, now: Moment) -> SubtitleAnswer;

    // The console and its settings.

    /// Whether the quality may be lowered. Never, while a debug build ignores the server's limits.
    fn lowering_mode(&self) -> Mode;
    /// How often the console changed its network.
    fn network_changes(&self) -> u32;
    /// What the debug server has set. An attempt keeps those that it began with.
    fn debug(&self) -> super::debug::Switches;
    /// A hang that the debug server asked for once.
    fn take_hang(&mut self) -> Option<super::debug::Hang>;
    /// The next seek never lands, once.
    fn take_seek_hang(&mut self) -> bool;
    /// A debug file has told what it is.
    fn take_debug_title(&mut self, title: Arc<Title>);
    /// `; rav1g=…` for a debug file in AV1.
    fn rav1g_trouble(&self) -> Option<String>;
    /// The closed captions' readout.
    fn describe_captions(&self, film: Option<String>) -> String;
}

pub struct OpeningQuestion<'a> {
    pub mount: u64,
    pub plan: &'a PlaybackPlan,
    pub asked: &'a Asked,
    pub file: Option<&'a str>,
    pub stream: StreamKind,
    pub place: f64,
    /// The film goes on where the viewer left it: a place near by will do.
    pub resumes: bool,
    pub is_paused: bool,
    pub downscale_declined: bool,
    pub rav1g_withdrawn: bool,
}

/// How a film is played, as far as the flows go by it.
#[derive(Clone, Debug, Default)]
pub struct Opens {
    pub route: RouteDecision,
    pub route_words: &'static str,
    /// Why it can't be.
    pub refused: Option<&'static str>,
    /// FFmpeg opens it, so that its packets can be had.
    pub has_source: bool,
    /// rav1g is to decode it.
    pub is_rav1g: bool,
    /// The source itself opens where the film plays.
    pub opens_at_start: bool,
    /// A debug file's own answer.
    pub debug: Option<DebugRoute>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TrackPick {
    pub number: Number,
    /// It plays already.
    pub is_playing: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RememberedPlan {
    pub number: Number,
    pub is_wanted: bool,
}

/// What the controls hear.
#[derive(Clone, Debug)]
pub enum ControlsNews {
    Tick,
    /// The film loads, waits or runs, or a start began.
    WaitChanged,
    /// The visit's first picture.
    FilmBegan,
    /// Answers whether they go on from here.
    FilmEnds,
    /// Answers whether they closed something of theirs.
    Back,
    RecordReturn,
    HideSkipFeedback,
    SystemSkip {
        forward: bool,
    },
    /// Answers whether the button counts: a key of the same press may have been heard already.
    SystemToggle,
    BeginAttempt(u64),
    TakePlan(Box<NewsOfPlan>),
    ShowTracks(ClosedCaptionsState),
    PickEnded,
    QualityPill {
        pill: Option<Pill>,
        has_come: bool,
    },
    QualityNotice(Notice),
}

#[derive(Clone)]
pub struct NewsOfPlan {
    pub file: Option<String>,
    pub plan: PlaybackPlan,
    pub asked: Asked,
}

// A plan holds stream grants.
impl std::fmt::Debug for NewsOfPlan {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "NewsOfPlan({:?})", self.plan.plan_id)
    }
}

/// What the subtitles do. Each has its own answer.
#[derive(Clone, Debug, PartialEq)]
pub enum SubtitleCall {
    BeginPlay,
    /// `Started`
    Start(SubtitleStart),
    /// The same film goes on with the subtitle of the plan that the play took. `Started`
    Change(SubtitleStart),
    /// `Token`: who takes the video's packets. No codec: nobody hands them over.
    OpenCaptions {
        mount: u64,
        codec: Option<String>,
    },
    FoundStreams {
        mount: u64,
        streams: Vec<i32>,
    },
    /// `Is`: they need another plan.
    Opened {
        mount: u64,
        has_recovered: bool,
    },
    CloseMount,
    /// `Is`: closed captions were found.
    Clock {
        is_forced: bool,
    },
    Clear,
    /// What draws goes. `keeps_file`: the text stays for the mount that follows.
    DropLayer {
        keeps_file: bool,
    },
    /// They are drawn to the film's size and the page's.
    Layout,
    /// The look that the settings have now.
    Style,
    /// `Picks`
    Pick(i32),
    SettlePick,
    /// `Captions`
    Captions,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SubtitleStart {
    pub mount: u64,
    pub play: Number,
    pub is_ffmpeg: bool,
    pub has_recovered: bool,
    pub is_look_read: bool,
}

#[derive(Clone, Copy, Debug)]
pub enum SubtitleAnswer {
    Nothing,
    Is(bool),
    Token(u64),
    Started(Started),
    Picks(Pick),
    Captions(ClosedCaptionsState),
}

impl SubtitleAnswer {
    pub fn is(self) -> bool {
        matches!(self, Self::Is(true))
    }
}
