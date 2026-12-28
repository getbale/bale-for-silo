//! One play as the server knows it, and the film that is open for it.

use bale_core::film_media::Media;
use bale_core::film_opening::StreamKind;
use bale_core::playback_plan::PlaybackPlan;
use bale_core::player_session::attempt::Asked;
use bale_core::reanchor;
use bale_core::route::RouteDecision;
use bale_core::seek_watchdog::SeekWatchdog;
use bale_core::start_budget::StartBudget;

use super::order::Number;
use super::request::PlayRequest;
use super::timeline::Timeline;

/// What the server lets play: from the moment it does, until the attempt is over.
#[derive(Clone)]
pub struct Play {
    pub number: Number,
    pub plan: PlaybackPlan,
    pub asked: Asked,
    pub server_features: Vec<String>,
    /// How many plans it has had.
    pub plans: u32,
}

pub struct Attempt {
    pub number: u64,
    pub request: PlayRequest,
    /// Nothing it asked for counts any more.
    pub is_cancelled: bool,
    /// The file that the start names, known before the server lets it play.
    pub file: Option<String>,
    pub play: Option<Play>,
    pub session: Option<String>,
    pub is_attached: bool,
    /// The server made the session, and hears next that it plays.
    pub is_attaching: bool,
    /// The one new plan for a failure was asked for.
    pub has_replanned: bool,
    /// The server lost the session, and another attempt replaces this one.
    pub is_renewing: bool,
    /// The console's downscale failed once: later mounts go without it.
    pub downscale_declined: bool,
    /// rav1g failed once: later mounts stay on dav1d.
    pub rav1g_withdrawn: bool,
    pub position: f64,
    /// The viewer has seen a picture of it.
    pub has_played: bool,
    /// The player's second at which the film goes on where the viewer left it, less the step back.
    pub resumes_at: Option<f64>,
    /// A skip reached the film's end. Every place that is read is this one from then on.
    pub ended_at: Option<f64>,
    pub early_film: Option<EarlyFilm>,
    pub media: Option<Mount>,
    pub reconnects: u32,
    pub reconnected_at: i64,
    pub stall_remounts: u32,
    pub stall_remounted_at: i64,
    /// The subtitles' look was read, or can't be.
    pub is_look_read: bool,
    /// The mount whose start budget ran out while a lowering has its recovery.
    pub held_start: Option<u64>,
    /// Its one remount counts for every seek of the attempt.
    pub seek_watchdog: SeekWatchdog,
    /// Where the seek went whose failure is being recovered from.
    pub stuck_seek: Option<f64>,
    /// Hears when the server ends or loses the session.
    pub watch: Option<Watch>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Watch {
    pub number: Number,
    pub renews: bool,
}

/// A film whose reader opens before its mount, which takes it over.
pub struct EarlyFilm {
    pub number: u64,
    /// The play's plans so far, as it was asked for.
    pub plan: u32,
    pub player_start: f64,
    pub reader_opened: Option<Result<f64, OpenFailure>>,
}

/// One opened film, by a number that is never 0 and never used twice.
pub struct Mount {
    pub number: u64,
    pub stream: StreamKind,
    /// The plan's word for how the film comes.
    pub delivery: Option<String>,
    pub duration: Option<f64>,
    pub timeline: Timeline,
    pub route: RouteDecision,
    /// The route in words for the log.
    pub route_words: &'static str,
    /// It was to be decoded by rav1g.
    pub is_rav1g_route: bool,
    /// FFmpeg opens it, so that its packets can be had.
    pub has_source: bool,
    /// Its waits are over.
    pub is_cancelled: bool,
    /// Its reader was asked to open.
    pub is_reading: bool,
    pub reader_opened: Option<Result<f64, OpenFailure>>,
    /// Everything after the reader was asked to open, so that the player can be told to play.
    pub has_player: bool,
    /// The film's own answer to that.
    pub film_opened: Option<Result<(), OpenFailure>>,
    /// The source itself opens where the mount plays: nobody has to seek there.
    pub opens_at_start: bool,
    pub starts_paused: bool,
    /// The film said that it has its picture.
    pub has_opened: bool,
    /// The mount as a whole: whether it can be used. None: not known yet.
    pub is_usable: Option<bool>,
    pub is_open: bool,
    /// It has shown its first picture.
    pub has_started: bool,
    pub playing_from: Option<f64>,
    /// A failure was taken up, or the film ended without one. Nothing else that happens to it counts.
    pub has_failed: bool,
    pub start_budget: StartBudget,
    pub start_budget_ran_out: bool,
    /// The flow that opens it isn't done yet.
    pub is_mounting: bool,
    pub is_reconnecting: bool,
    pub paused_at: Option<i64>,
    /// The stream of the film whose pictures are its subtitle, and by which token.
    pub pictures: Option<(i32, u64)>,
    /// The engine refused it, for a debug file's error.
    pub engine_refused: bool,
    /// A debug switch keeps it from opening.
    pub hangs: Option<super::debug::Hang>,
    /// What became of the last seek or pick of a track.
    pub seek: Option<Result<(), i32>>,
    pub audio: Option<super::films::AudioPick>,
}

/// Why a film didn't open.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OpenFailure {
    pub failure: bale_core::film_order::Failure,
    pub was_engine: bool,
}

impl Attempt {
    pub fn new(number: u64, request: PlayRequest) -> Self {
        Self {
            number,
            request,
            is_cancelled: false,
            file: None,
            play: None,
            session: None,
            is_attached: false,
            is_attaching: false,
            has_replanned: false,
            is_renewing: false,
            downscale_declined: false,
            rav1g_withdrawn: false,
            position: 0.0,
            has_played: false,
            resumes_at: None,
            ended_at: None,
            early_film: None,
            media: None,
            reconnects: 0,
            reconnected_at: 0,
            stall_remounts: 0,
            stall_remounted_at: 0,
            is_look_read: false,
            held_start: None,
            seek_watchdog: SeekWatchdog::new(),
            stuck_seek: None,
            watch: None,
        }
    }

    pub fn plan(&self) -> Option<&PlaybackPlan> {
        self.play.as_ref().map(|play| &play.plan)
    }

    pub fn timeline(&self) -> Timeline {
        self.plan().map(Timeline::of).unwrap_or_default()
    }

    pub fn has_feature(&self, feature: &str) -> bool {
        let features = self.play.as_ref().map(|play| &play.server_features);
        features.is_some_and(|features| features.iter().any(|name| name == feature))
    }

    /// The server gives a new plan for another place.
    pub fn can_reanchor(&self) -> bool {
        self.has_feature(reanchor::FEATURE)
    }

    /// The film's stream as the plan has it. None: not one that Bale plays.
    pub fn stream(&self, server: &str) -> Option<Media> {
        Media::of(self.plan()?, server)
    }

    pub fn early_number(&self) -> Option<u64> {
        self.early_film.as_ref().map(|early| early.number)
    }

    /// The film in the mount of this number, unless another one took its place.
    pub fn mount(&self, number: u64) -> Option<&Mount> {
        self.media.as_ref().filter(|media| media.number == number)
    }

    /// The place that the server is told. Until the first picture that is 0, for which it saves nothing: a film that is left
    /// during its start stays where it was. The start itself is the rewound place, so that each such visit would move a
    /// resumed film back. What goes on from an earlier attempt has the viewer's exact place.
    pub fn place_to_report(&self, position: f64) -> f64 {
        if self.has_played || self.request.keeps_place {
            position
        } else {
            0.0
        }
    }

    /// The start budget's lowering has the recovery of the mount that is there.
    pub fn is_held_by_lowering(&self) -> bool {
        let media = self.media.as_ref().map(|media| media.number);
        self.held_start.is_some() && self.held_start == media
    }
}

impl Mount {
    /// It can play and pause.
    pub fn has_picture(&self) -> bool {
        self.has_opened
    }

    /// It plays or could: nothing that happened to it is still to be dealt with.
    pub fn is_sound(&self) -> bool {
        self.is_open && self.has_player && !self.has_failed
    }

    pub fn is_shown(&self) -> bool {
        self.is_sound() && self.has_started
    }

    pub fn is_forward_only(&self) -> bool {
        self.stream.is_forward_only()
    }
}
