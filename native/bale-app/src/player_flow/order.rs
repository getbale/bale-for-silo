//! What the flows have done, and what they are told: orders out, events in. An order that has a number is answered with it.

use bale_core::playback_plan::PlaybackDecision;
use bale_core::player_session::attempt::{Asked, NewPlan};
use bale_core::player_session::replan_body::QualityStep;
use bale_core::track_preferences::TrackPreferenceWrite;

use super::errors::Trouble;
use super::films::{FilmNews, FilmStart};
use super::request::PlayRequest;
use crate::player_face::request::{NextPlay, Request};

/// Names an order whose answer is waited for. 0 is none.
pub type Number = u64;

/// How the viewer left the app. The visit ends the same way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Leave {
    /// Windows suspends it, and waits for the player.
    Suspended,
    /// It goes to the background: this one waits, by the window's number for it.
    Background(u64),
}

/// Something to be done. The owner does each at once, in this order, and calls back only with a later [`Event`].
#[derive(Debug)]
pub enum Order {
    Log(String),
    Ask(Number, Box<Question>),
    /// Nobody waits for this answer any more, so that whatever it asks may stop. It may still come.
    CallOff(Number),
    Film(u64, FilmOrder),
    /// A new attempt: its settings and debug switches are read once, now.
    BeginAttempt,
    /// The attempt is over.
    EndAttempt,
    /// Another start will come: its first question goes out, and its connections open.
    BeginHeadStart(Number),
    /// The same for the next episode, whose tracks are chosen for the outputs of now.
    BeginNextHeadStart(Number),
    /// Where the play is, for the server's next report. Nothing waits for it.
    NotePlace(Place),
    /// A connection for the film that a seek opens.
    WarmConnection,
    SetDisplayActive(bool),
    /// The display and the memory belong to the film from now on, until the lease ends.
    TakeResources,
    EndResources,
    /// The connection check has to wait, or may go on.
    MediaStarts,
    MediaEnds,
    /// What the player keeps while it is idle goes back to the system, at the visit's end.
    ReleaseIdleMemory,
    ShowError(String),
    HideError,
    /// The connection was lost: whether the server is there is asked at once, and [`Event::ServerBack`] says when it is.
    AskForServer,
    /// What Narrator has to say of the page besides the error.
    ClearPageName,
    /// The clock begins or ends.
    RunClock(bool),
    CloseControls,
    CloseSubtitles,
    HideVersionNotice,
    /// What the figures said of the last film doesn't count for the next.
    ForgetFigures,
    /// A debug build says which HDR output it leaves out.
    #[cfg(any(test, feature = "debug-probes"))]
    LogPretendedHdr,
    /// The attempt's later films are opened by FFmpeg's demuxer alone.
    RefusePackets,
    Toast(&'static str),
    /// The title's page hears what was played.
    TitleChanged,
    /// Its page reads its tracks again on the way back.
    TracksSaved(TrackPreferenceWrite),
    /// The page behind comes back.
    LeaveWindow,
    /// The next episode's player takes the place of this one, with what went out for it already.
    OpenNext(Box<NextPlay>, Option<Number>),
    /// The visit's end is done, and what waits for it may go on.
    FinishLeave(Leave),
    /// Something of the controls that concerns only what is drawn.
    Controls(Request),
    /// The figures of the shelf are read, with one more look at the network if it `samples`, and handed to the controls if
    /// they `show`.
    ReadFigures {
        samples: bool,
        shows: bool,
    },
    /// A debug build's log has what the film's reader fetched.
    #[cfg(any(test, feature = "debug-probes"))]
    LogReads(u64),
    /// A seek runs in this film, or is over: a debug build's frame log leaves out what it does to the picture.
    #[cfg(any(test, feature = "debug-probes"))]
    NoteSeek {
        film: u64,
        runs: bool,
    },
    /// A debug command has its answer.
    #[cfg(any(test, feature = "debug-probes"))]
    Reply(Number, String, String),
}

/// What a film's worker does (`bale_core::film_order`). Playing and pausing answer at once, see `World::run_film`.
#[derive(Clone, Debug, PartialEq)]
pub enum FilmOrder {
    Read(FilmStart),
    Open(FilmParts),
    Seek(f64),
    ChooseAudio(i32),
    /// It gives up what it waits for.
    Interrupt,
    Close,
}

/// What a film's opening needs beside its route.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FilmParts {
    /// The subtitle stream whose pictures come from the film itself, and by which token.
    pub pictures: Option<(i32, u64)>,
    /// Who takes the video's packets for closed captions. 0: nobody.
    pub captions: u64,
    /// The film's second at which the player's clock reads 0.
    pub begins_at: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub session: String,
    pub position: f64,
    pub is_paused: bool,
}

/// What takes a while. Each is answered once, whatever happens.
#[derive(Debug)]
pub enum Question {
    /// The window has settled and shows nothing but the player.
    Settled,
    /// The menus' and the last film's memory is freed. True: within the time a start waits for it.
    FreeMemory,
    /// The viewer's journal and what else a start needs.
    PrepareStart(Option<Number>),
    /// What the console can play, and which file that makes it.
    Claims(PlayRequest),
    /// What a file is that no server knows. Its reader is open.
    #[cfg(any(test, feature = "debug-probes"))]
    Probe(u64),
    Start(StartQuestion),
    NewPlan {
        play: Number,
        wanted: NewPlan,
        /// The quality that the play was lowered to and goes on asking for.
        lowered: Option<QualityStep>,
    },
    Attach(Place),
    /// Tells the server now. While one is on its way only the newest of the others follows.
    Post(Place),
    /// Answers when the server ended the session or lost it. `renews`: a lost one is worth an answer.
    Watch {
        session: String,
        renews: bool,
    },
    Abandon(String),
    Stop(Place),
    Summary(PlanSummary),
    SaveTrack(TrackPreferenceWrite),
    /// The subtitles' look, as the server has it now.
    ReadAppearance,
    /// HDMI switches to HDR10 for this film.
    EnableHdr,
    /// A debug build has HDMI go by the film's frame rate too.
    #[cfg(any(test, feature = "debug-probes"))]
    MatchDisplay(crate::player_host::DisplayWish),
    RestoreDisplay,
}

#[derive(Clone, Debug)]
pub struct StartQuestion {
    pub place: Option<f64>,
    pub head_start: Option<Number>,
}

/// How one plan went.
#[derive(Clone, Debug, PartialEq)]
pub struct PlanSummary {
    pub plan: Number,
    pub figures: bale_core::buffering::Summary,
    pub throughput_kbps: Option<i32>,
}

#[derive(Debug)]
pub enum Answer {
    Done,
    /// A question that asks for yes or no.
    Is(bool),
    Claims {
        /// The file that the start will name.
        file: String,
        /// What a play has asked for that has no server.
        #[cfg(any(test, feature = "debug-probes"))]
        without_server: Option<Box<Asked>>,
    },
    /// Or why a debug file can't be played.
    #[cfg(any(test, feature = "debug-probes"))]
    Probed(Result<Box<super::debug_file::ProbedFile>, String>),
    Started(Box<Started>),
    NewPlan(Box<NewPlanAnswer>),
    /// The server's reason, or None for a lost session.
    SessionOver(Option<bale_core::player_session::ended::ServerEnd>),
    Failed(Trouble),
}

pub struct Started {
    pub decision: PlaybackDecision,
    /// The play's number and what it asked for, if there is one.
    pub play: Option<(Number, Asked)>,
    pub estimate_kbps: Option<i32>,
    /// `capabilities=12ms (early=yes) start=34ms`
    pub times: String,
}

pub struct NewPlanAnswer {
    /// The question's.
    pub number: Number,
    pub decision: PlaybackDecision,
    /// The first thing that it changes about the stream.
    pub change: Option<&'static str>,
    pub subtitle_opens_source: bool,
    pub keeps_route: bool,
}

// A plan holds stream grants.
impl std::fmt::Debug for Started {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Started({:?})", self.decision.outcome)
    }
}

impl std::fmt::Debug for NewPlanAnswer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "NewPlanAnswer({:?})", self.decision.outcome)
    }
}

/// Something happened. The state hears one after the other.
#[derive(Debug)]
pub enum Event {
    /// The page is on screen.
    Loaded,
    /// Every 100 ms while the clock runs.
    Tick,
    /// A wait is over: see [`super::PlayerFlow::next_wake`].
    Woke,
    Answered(Number, Answer),
    Film(u64, FilmNews),
    /// A film that was told to close is gone.
    FilmClosed(u64),
    /// What the controls ask for after a key, an answer or a picture.
    Controls(Vec<Request>),
    Back,
    /// The app goes to the background, or Windows suspends it.
    Suspend(Leave),
    Resume {
        is_in_background: bool,
    },
    /// Another page takes the screen, or the player's own page went.
    LeaveScreen,
    /// The server answers, and nobody knew that it does.
    ServerBack,
    #[cfg(any(test, feature = "debug-probes"))]
    Debug(Number, super::debug::Command),
}
