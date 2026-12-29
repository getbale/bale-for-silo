//! Why something the flows asked for didn't happen: what the log, the server and the viewer are told of it. The names and
//! numbers are those of .NET, in which the app began: the readers of the log and the server know them.

use bale_core::api::{ApiError, Refusal};
use bale_core::film_order::Failure as FilmFailure;
use bale_core::player_session::contract::Failure;
use bale_core::player_session::ended::{ServerEnd, is_lost, server_end};
use bale_core::player_session::error::SessionError;
use bale_core::problem_log::{ProblemErrorFacts, ProblemFacts, describe};

const fn hresult(code: u32) -> i32 {
    code.cast_signed()
}

const EXCEPTION: i32 = hresult(0x8013_1500);
const INVALID_DATA: i32 = hresult(0x8013_1501);
const OUT_OF_RANGE: i32 = hresult(0x8013_1502);
const INVALID_OPERATION: i32 = hresult(0x8013_1509);
const INVALID_ARGUMENT: i32 = hresult(0x8007_0057);
const CANCELLED: i32 = hresult(0x8013_153B);
const INPUT_OUTPUT: i32 = hresult(0x8013_1620);

const DEBUG_REFUSAL: &str = "DebugPlayUrlException";

/// A longer text isn't one of Bale's own sentences.
const LONGEST_REASON: usize = 120;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SessionOver {
    Ended(ServerEnd),
    Lost,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Trouble {
    /// Its name for the log and the server.
    pub name: &'static str,
    pub hresult: i32,
    /// What the log may say of a server's refusal: known codes only.
    pub problem: Option<String>,
    /// Bale's own sentence about it, for a debug build's log.
    pub reason: Option<&'static str>,
    pub is_network: bool,
    /// The server gave no answer, or can't at the moment: the next time it may.
    pub can_pass: bool,
    /// Whoever asked no longer wants it, or didn't wait any longer.
    pub is_cancelled: bool,
    pub session: Option<SessionOver>,
    /// What the server is told of a film that failed so.
    pub failure: Option<Box<Failure>>,
}

impl Trouble {
    pub fn new(name: &'static str, hresult: i32) -> Self {
        Self {
            name,
            hresult,
            problem: None,
            reason: None,
            is_network: false,
            can_pass: false,
            is_cancelled: false,
            session: None,
            failure: None,
        }
    }

    /// A wait that was called off, or took too long.
    pub fn cancelled() -> Self {
        Self {
            is_cancelled: true,
            ..Self::new("TaskCanceledException", CANCELLED)
        }
    }

    /// Whoever is asked to go on finds that it was called off meanwhile.
    pub fn stopped() -> Self {
        Self {
            is_cancelled: true,
            ..Self::new("OperationCanceledException", CANCELLED)
        }
    }

    /// What a number that Windows gives is called. A number that says nothing failed is Bale's own mistake.
    pub fn of_hresult(number: i32) -> Self {
        let name = match number.cast_unsigned() {
            0..0x8000_0000 => return Self::new("InvalidOperationException", INVALID_OPERATION),
            0x8000_4001 => "NotImplementedException",
            0x8000_4002 => "InvalidCastException",
            0x8000_4003 => "NullReferenceException",
            0x8007_0005 => "UnauthorizedAccessException",
            0x8007_000E => "OutOfMemoryException",
            0x8007_0057 => "ArgumentException",
            0x8013_1502 => "ArgumentOutOfRangeException",
            0x8013_1509 => "InvalidOperationException",
            _ => "COMException",
        };
        Self::new(name, number)
    }

    pub fn impossible(reason: &'static str) -> Self {
        Self {
            reason: Some(reason),
            ..Self::new("InvalidOperationException", INVALID_OPERATION)
        }
    }

    /// Something that was picked isn't there any more.
    pub fn gone(reason: &'static str) -> Self {
        Self {
            reason: Some(reason),
            ..Self::new("ArgumentException", INVALID_ARGUMENT)
        }
    }

    pub fn invalid(reason: &'static str) -> Self {
        Self {
            reason: Some(reason),
            ..Self::new("InvalidDataException", INVALID_DATA)
        }
    }

    /// Bale's own mistake.
    pub fn broken(reason: &'static str) -> Self {
        Self {
            reason: Some(reason),
            ..Self::new("BaleCoreException", EXCEPTION)
        }
    }

    /// A film that didn't open. What the engine says of its sound is told to the server as such.
    pub fn of_film(failure: FilmFailure) -> Self {
        match failure {
            FilmFailure::Unplayable(reason) => Self::invalid(reason),
            FilmFailure::Audio {
                decoder_unsupported,
            } => Self::of_audio(decoder_unsupported),
            FilmFailure::Cancelled => Self::new("FilmFailedException", CANCELLED),
            _ => Self {
                is_network: failure.is_network(),
                can_pass: failure.is_lost_connection(),
                ..Self::new("FilmFailedException", failure.hresult())
            },
        }
    }

    fn of_audio(decoder_unsupported: bool) -> Self {
        // silo-android's AudioReconcile.kt has this name for it.
        let mut failure = Failure::new(
            "audio_track_selection_failed",
            "The requested source audio track could not be mounted and selected.",
        );
        failure.audio_decoder_unsupported = decoder_unsupported;
        Self {
            failure: Some(Box::new(failure)),
            ..Self::new("PlaybackAudioSelectionException", EXCEPTION)
        }
    }

    /// A debug file that this console can't play. Its own words are kept beside it.
    pub fn refused_by_debug() -> Self {
        Self::new(DEBUG_REFUSAL, EXCEPTION)
    }

    pub fn is_debug_refusal(&self) -> bool {
        self.name == DEBUG_REFUSAL
    }

    pub fn server_end(&self) -> Option<ServerEnd> {
        match self.session {
            Some(SessionOver::Ended(end)) => Some(end),
            _ => None,
        }
    }

    pub fn is_lost(&self) -> bool {
        self.session == Some(SessionOver::Lost)
    }

    /// The log's line about it.
    pub fn line(&self, operation: &str) -> String {
        let (name, number) = (self.name, self.hresult);
        let mut line = format!("player: {operation} type={name} hr=0x{number:08X}");
        if let Some(problem) = &self.problem {
            line.push(' ');
            line.push_str(problem);
        }
        // Which of the checks refused an open can't be told otherwise.
        let reason = self.reason.filter(|reason| {
            cfg!(any(test, feature = "debug-probes"))
                && name == "InvalidDataException"
                && (1..LONGEST_REASON).contains(&reason.len())
                && !reason.contains("://")
        });
        if let Some(reason) = reason {
            line.push_str(&format!(" reason=\"{reason}\""));
        }
        line
    }
}

impl From<SessionError> for Trouble {
    fn from(error: SessionError) -> Self {
        let session = server_end(&error).map(SessionOver::Ended);
        let session = session.or_else(|| is_lost(&error).then_some(SessionOver::Lost));
        let trouble = match error {
            SessionError::Api(error) => error.into(),
            SessionError::Journal(error) => {
                // The name of the system's error.
                let system = error.raw_os_error().map(|code| hresult(0x8007_0000) | code);
                Self {
                    is_network: true,
                    ..Self::new("IOException", system.unwrap_or(INPUT_OUTPUT))
                }
            }
            SessionError::DamagedJournal => Self::new("JsonException", EXCEPTION),
            SessionError::Impossible(reason) => Self::impossible(reason),
            SessionError::Position => Self::new("ArgumentOutOfRangeException", OUT_OF_RANGE),
            SessionError::Broken(reason) => Self::broken(reason),
        };
        Self { session, ..trouble }
    }
}

impl From<ApiError> for Trouble {
    fn from(error: ApiError) -> Self {
        let can_pass = error.can_pass();
        let trouble = match error {
            ApiError::Stopped => Self::stopped(),
            ApiError::NoAnswer(_) => Self {
                is_network: true,
                ..Self::new("HttpRequestException", EXCEPTION)
            },
            ApiError::Refused(refusal) => Self::refused(refusal),
            ApiError::Unreadable => Self::new("JsonException", EXCEPTION),
            ApiError::Invalid(reason) => Self::invalid(reason),
            ApiError::OtherQuery => Self::new("InvalidOperationException", INVALID_OPERATION),
        };
        Self {
            can_pass,
            ..trouble
        }
    }
}

impl Trouble {
    fn refused(refusal: Refusal) -> Self {
        let Refusal {
            status,
            unreadable,
            problem,
            errors,
            ..
        } = refusal;
        if unreadable {
            return Self::new("JsonException", EXCEPTION);
        }
        let says = problem.title.as_ref().or(problem.detail.as_ref());
        if says.or(problem.kind.as_ref()).is_none() {
            return Self::new("ApiException", EXCEPTION);
        }
        let errors = errors.into_iter().map(|error| ProblemErrorFacts {
            location: error.location,
            code: error.code,
        });
        let facts = ProblemFacts {
            kind: problem.kind,
            title: problem.title,
            response_status_code: status.into(),
            status: Some(status.into()),
            errors: errors.collect(),
        };
        Self {
            problem: Some(describe(&facts)),
            ..Self::new("Problem", EXCEPTION)
        }
    }
}

/// Nothing played within the time a start has.
pub fn start_budget() -> Failure {
    Failure::new(
        "noPlayableTrackWithinBudget",
        "Playback didn't start within 45 seconds.",
    )
}

/// The film's reader gave up after its outage.
pub fn transport_stall() -> Failure {
    Failure::new(
        "transport_stall",
        "The media connection failed after its retries.",
    )
}

/// The film's own subtitle can't be drawn.
pub fn embedded_subtitle() -> Failure {
    Failure::new(
        "subtitle_embedded_failed",
        "The selected embedded subtitle could not be mounted.",
    )
}

/// A seek never landed.
pub fn stuck_seek(is_ffmpeg: bool) -> Failure {
    let pipeline = if is_ffmpeg {
        "softwarePipelineFailed"
    } else {
        "nativeItemFailed"
    };
    Failure::new(pipeline, "Playback source could not reposition.")
}

/// What a recovery knows a failure by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FailureKind {
    StartBudget,
    TransportStall,
    EmbeddedSubtitle,
    StuckSeek,
    Other,
}

pub fn kind_of(failure: Option<&Failure>) -> FailureKind {
    let Some(failure) = failure else {
        return FailureKind::Other;
    };
    let is = |other: Failure| {
        other.classification == failure.classification && other.message == failure.message
    };
    if is(stuck_seek(true)) || is(stuck_seek(false)) {
        return FailureKind::StuckSeek;
    }
    match failure.classification.as_str() {
        "noPlayableTrackWithinBudget" => FailureKind::StartBudget,
        "transport_stall" => FailureKind::TransportStall,
        "subtitle_embedded_failed" => FailureKind::EmbeddedSubtitle,
        _ => FailureKind::Other,
    }
}
