//! One play and what it has with the server: what it asked for, the plan that plays, and the newest question for another
//! plan. An answer changes nothing until the player takes it, because the play may be over by the time it comes.

use serde::ser::Error;
use serde::{Deserialize, Serialize, Serializer};
use serde_json::Value;

use super::adoption;
use super::connection::Connection;
use super::contract::{Failure, ReplanBody, StartBody, VideoDecoder};
use super::error::SessionError;
use super::features::{Limits, Negotiated, negotiate_replan};
use super::plan_summary::PlanIdentity;
use super::replan_body::{self, InvalidReplan, Playing, QualityStep};
use super::track_picks::{Picked, TrackPicks};
use super::withdraw::FailedRoute;
use crate::api::{ApiError, Stop};
use crate::home_layout::new_id;
use crate::playback_calls::session::{self, SessionArguments};
use crate::playback_plan::{PlaybackDecision, PlaybackPlan};
use crate::player_subtitles::drawn::Drawn;
use crate::reanchor;
use crate::sign_in::Renewal;
use crate::tone_map;
use crate::track_preferences::{PlayedTitle, PlayerTrackKind, PlayerTrackPick, PlayerTrackPlayed};

pub struct Attempt {
    start: StartBody,
    installation: String,
    /// The features that the start agreed on with the server.
    added: Vec<String>,
    session: String,
    plan: PlaybackPlan,
    /// This plan's use of its route, by Bale's own name.
    plan_attempt_id: String,
    server_features: Vec<Option<String>>,
    /// The keys of the plans that failed.
    attempted_keys: Vec<String>,
    /// One failure is recovered from. The server hears how many plans were opened.
    has_recovered: bool,
    question: Option<Question>,
    track_picks: TrackPicks,
}

/// A new plan that was asked for.
struct Question {
    number: u64,
    /// Before what the start agreed on is added, which each request does anew.
    body: ReplanBody,
    keeps: Keeps,
    answer: Option<PlaybackDecision>,
}

/// What the play keeps of a question once it takes the answer. The plan and the server's features always change.
#[derive(Clone, Debug, PartialEq)]
enum Keeps {
    /// The plan stays the same use of its route.
    Place,
    Tracks,
    Quality(String),
    /// What the console no longer offers, and the plan that failed.
    Withdrawals,
}

/// Which new plan the player wants. `position` is a second of the film; without one it is no number.
#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum NewPlan {
    /// The same route from another place.
    Seek { position: Option<f64> },
    /// Tracks as `for_tracks` takes them.
    Tracks {
        position: Option<f64>,
        audio: Option<i32>,
        subtitle: Option<i32>,
    },
    /// The player switched the audio itself, and only says so.
    AudioReport { position: Option<f64>, audio: i32 },
    Quality {
        position: Option<f64>,
        step: QualityStep,
    },
    /// Something failed: what the player says of it, or else what Windows' player reported.
    Failure {
        position: Option<f64>,
        failure: Option<Failure>,
        hresult: Option<i32>,
        is_decoder: bool,
        is_network: bool,
        route: Option<FailedRoute>,
    },
    /// The display didn't switch to HDR.
    HdrOutput { position: Option<f64> },
    /// The last question once more, word for word: the server then repeats its answer, should it have one.
    Again {},
    /// For the .NET tests, which have bodies of their own.
    #[cfg(feature = "debug-probes")]
    Body { body: Box<ReplanBody> },
}

/// What the player has to know of the play's requests: C# keeps a copy, and gets a new one with every change.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Asked {
    pub file_id: String,
    pub audio_track_id: Option<String>,
    pub audio_track_index: Option<i32>,
    pub subtitle_track_index: Option<i32>,
    pub quality_preference: String,
    /// The display takes HDR, as far as the play still offers it.
    pub has_hdr_output: bool,
    /// The decoders that the play still offers.
    #[serde(serialize_with = "with_nulls")]
    pub video_decode: Vec<VideoDecoder>,
}

/// C# wants every field, where the server wants only those that say something.
fn with_nulls<S: Serializer>(decoders: &[VideoDecoder], serializer: S) -> Result<S::Ok, S::Error> {
    let optional = [
        "decoder_name",
        "max_width",
        "max_height",
        "max_frame_rate",
        "max_bitrate_kbps",
    ];
    let mut decoders = serde_json::to_value(decoders).map_err(S::Error::custom)?;
    for decoder in decoders.as_array_mut().into_iter().flatten() {
        for field in optional {
            if decoder.get(field).is_none() {
                decoder[field] = Value::Null;
            }
        }
    }
    decoders.serialize(serializer)
}

/// The server's answer to a question for a new plan.
#[derive(Serialize)]
pub struct NewPlanAnswer {
    /// The question's, by which the player takes the plan.
    pub number: u64,
    pub decision: PlaybackDecision,
    /// How many plans were opened, as the server heard it.
    pub attempt_count: i32,
    /// The first thing that the plan changes about the stream, by its name in the log. `None`: the stream can go on.
    pub change: Option<&'static str>,
    /// The plan's subtitle can't come to a stream that is open already.
    pub subtitle_opens_source: bool,
    /// A seek's plan is the same route.
    pub keeps_route: bool,
}

/// What goes to the server for a question.
pub struct Sending {
    number: u64,
    arguments: SessionArguments,
    attempt_count: i32,
    only_reports_audio: bool,
}

impl Attempt {
    /// `answer` must be playable: only that starts a play.
    pub fn new(
        start: StartBody,
        installation: String,
        negotiated: Negotiated,
        answer: PlaybackDecision,
    ) -> Option<Self> {
        Some(Attempt {
            start,
            installation,
            added: negotiated.added,
            session: answer.session_id?,
            plan: answer.playback_plan?,
            plan_attempt_id: new_id(),
            server_features: answer.server_features.unwrap_or_default(),
            attempted_keys: Vec::new(),
            has_recovered: false,
            question: None,
            track_picks: TrackPicks::default(),
        })
    }

    pub fn asked(&self) -> Asked {
        let start = &self.start;
        Asked {
            file_id: start.file_id.clone(),
            audio_track_id: start.audio_track_id.clone(),
            audio_track_index: start.audio_track_index,
            subtitle_track_index: start.subtitle_track_index,
            quality_preference: start.quality_preference.clone(),
            has_hdr_output: tone_map::has_hdr_output(
                &start.client_playback_context.output.hdr_details,
            ),
            video_decode: start.client_capabilities.video_decode.clone(),
        }
    }

    pub fn plan(&self) -> &PlaybackPlan {
        &self.plan
    }

    pub fn plan_identity(&self) -> PlanIdentity {
        let identity = PlanIdentity {
            installation: self.installation.clone(),
            playback_attempt_id: self.start.playback_attempt_id.clone(),
            session: self.session.clone(),
            plan_attempt_id: self.plan_attempt_id.clone(),
            ..PlanIdentity::default()
        };
        identity.with_plan(&self.plan, &self.server_features)
    }

    /// Makes the request for `wanted`. `lowered`: the quality that a new plan keeps after the play was lowered.
    pub fn question(
        &mut self,
        number: u64,
        wanted: NewPlan,
        lowered: Option<&QualityStep>,
        limits: Limits,
    ) -> Result<Sending, SessionError> {
        let is_again = matches!(wanted, NewPlan::Again {});
        let only_reports_audio = matches!(wanted, NewPlan::AudioReport { .. });
        if is_again {
            let unasked = SessionError::Impossible("no new plan was asked for");
            self.question.as_mut().ok_or(unasked)?.number = number;
        } else {
            let (body, keeps) = self.body(wanted, lowered)?;
            let answer = None;
            self.question = Some(Question {
                number,
                body,
                keeps,
                answer,
            });
        }
        let unasked = SessionError::Impossible("no new plan was asked for");
        let body = &self.question.as_ref().ok_or(unasked)?.body;
        let sent = negotiate_replan(body.clone(), &self.installation, &self.added, limits);
        let json = serde_json::to_string(&sent);
        let json = json.map_err(|_| SessionError::Broken("a new plan's question is not JSON"))?;
        Ok(Sending {
            number,
            arguments: SessionArguments::new(self.session.clone(), json),
            attempt_count: sent.attempt_count,
            only_reports_audio,
        })
    }

    fn body(
        &mut self,
        wanted: NewPlan,
        lowered: Option<&QualityStep>,
    ) -> Result<(ReplanBody, Keeps), InvalidReplan> {
        let keep_lowered = |mut body: ReplanBody| {
            if let Some(step) = lowered {
                replan_body::keep_lowered(&mut body, step);
            }
            body
        };
        Ok(match wanted {
            NewPlan::Seek { position } => {
                let body = replan_body::for_seek(&self.playing(position))?;
                (keep_lowered(body), Keeps::Place)
            }
            NewPlan::Tracks {
                position,
                audio,
                subtitle,
            } => {
                let body = replan_body::for_tracks(&self.playing(position), audio, subtitle)?;
                (keep_lowered(body), Keeps::Tracks)
            }
            NewPlan::AudioReport { position, audio } => {
                let playing = self.playing(position);
                let body = replan_body::for_tracks(&playing, Some(audio), None)?;
                let mut body = keep_lowered(body);
                replan_body::only_report(&mut body);
                (body, Keeps::Tracks)
            }
            NewPlan::Quality { position, step } => {
                let body = replan_body::for_quality(&self.playing(position), &step)?;
                (body, Keeps::Quality(step.quality_preference))
            }
            NewPlan::Failure {
                position,
                failure,
                hresult,
                is_decoder,
                is_network,
                route,
            } => {
                let reported = || replan_body::classify(hresult, is_decoder, is_network);
                let failure = failure.unwrap_or_else(reported);
                let failed = self.failed(position);
                let body = replan_body::after_failure(&failed, failure, route.as_ref())?;
                self.has_recovered = true;
                (keep_lowered(body), Keeps::Withdrawals)
            }
            NewPlan::HdrOutput { position } => {
                let body = replan_body::after_hdr_output_failure(&self.failed(position))?;
                self.has_recovered = true;
                (keep_lowered(body), Keeps::Withdrawals)
            }
            // The question that is there already.
            NewPlan::Again {} => return Err(InvalidReplan::NoIdentity),
            #[cfg(feature = "debug-probes")]
            NewPlan::Body { body } => (*body, Keeps::Place),
        })
    }

    fn playing(&self, position: Option<f64>) -> Playing<'_> {
        Playing {
            start: &self.start,
            plan: &self.plan,
            plan_attempt_id: &self.plan_attempt_id,
            attempted_keys: &self.attempted_keys,
            count: if self.has_recovered { 2 } else { 1 },
            position: position.unwrap_or(f64::NAN),
        }
    }

    /// The only recovery comes first, so nothing failed before it.
    fn failed(&self, position: Option<f64>) -> Playing<'_> {
        Playing {
            attempted_keys: &[],
            count: 1,
            ..self.playing(position)
        }
    }

    /// Keeps the server's answer until the player takes it. An older question's is of no use anymore. `server`: its address.
    pub fn answered(
        &mut self,
        sent: &Sending,
        decision: PlaybackDecision,
        server: &str,
    ) -> Result<NewPlanAnswer, SessionError> {
        let keeps_route =
            reanchor::keeps_route(&self.plan, &decision, &self.session, &self.start.file_id);
        let changed = |plan| match sent.only_reports_audio {
            true => adoption::audio_report_change(&self.plan, plan),
            false => adoption::transport_change(&self.plan, plan),
        };
        let plan = decision.playback_plan.as_ref();
        let change = plan.and_then(changed);
        let subtitle_opens_source =
            plan.is_some_and(|plan| Drawn::of(plan, server).needs_new_source());
        let question = self.question.as_mut();
        if let Some(question) = question.filter(|question| question.number == sent.number) {
            question.answer = Some(decision.clone());
        }
        Ok(NewPlanAnswer {
            number: sent.number,
            decision,
            attempt_count: sent.attempt_count,
            change,
            subtitle_opens_source,
            keeps_route,
        })
    }

    /// The player goes on with the answer to its question `number`.
    pub fn take(&mut self, number: u64) -> Result<Asked, SessionError> {
        let question = self.question.take_if(|question| question.number == number);
        let answered = question.and_then(|question| {
            let answer = question.answer.filter(PlaybackDecision::is_playable)?;
            let plan = answer.playback_plan?;
            Some((
                question.body,
                question.keeps,
                answer.session_id?,
                plan,
                answer.server_features,
            ))
        });
        let Some((body, keeps, session, plan, server_features)) = answered else {
            return Err(SessionError::Impossible("there is no such plan to take"));
        };
        self.session = session;
        self.plan = plan;
        self.server_features = server_features.unwrap_or_default();
        if keeps != Keeps::Place {
            self.plan_attempt_id = new_id();
        }
        match keeps {
            Keeps::Place => {}
            Keeps::Tracks => adoption::take_tracks(&mut self.start, &body.selected_tracks),
            Keeps::Quality(quality) => self.start.quality_preference = quality,
            Keeps::Withdrawals => {
                self.attempted_keys = body.attempted_plan_keys;
                self.start.client_features = body.client_features;
                self.start.client_capabilities = body.client_capabilities;
                self.start.client_playback_context = body.client_playback_context;
            }
        }
        Ok(self.asked())
    }

    /// Whether the player finds this audio track in the stream it plays.
    pub fn switches_audio_itself(&self, audio: i32) -> bool {
        adoption::switches_audio_itself(&self.plan, audio)
    }

    pub fn take_switched_audio(&mut self, audio: i32) -> Result<Asked, SessionError> {
        adoption::take_switched_audio(&mut self.start, &mut self.plan, audio)?;
        Ok(self.asked())
    }

    /// The viewer picked a track of the file. The indices are the catalog's, and subtitle -1 is Off.
    pub fn pick_track(&mut self, kind: PlayerTrackKind, index: i32) -> Picked {
        let file_id = self.start.file_id.clone();
        let pick = PlayerTrackPick {
            kind,
            index,
            file_id,
        };
        self.track_picks.pick(pick, &self.plan)
    }

    pub fn refuse_track(&mut self, pick: u64) {
        self.track_picks.refuse(pick);
    }

    pub fn take_played_tracks(&mut self, title: &PlayedTitle) -> Vec<PlayerTrackPlayed> {
        self.track_picks
            .take_played(title, &self.plan, &self.start.file_id)
    }
}

impl Sending {
    /// Once: whatever becomes of the request, a refused login included, only the player may ask again (silo-android's
    /// PlaybackV2Api.kt, `singleAttempt`).
    pub fn send(&self, server: &Connection, stop: &Stop) -> Result<PlaybackDecision, SessionError> {
        let answer = server.ask(stop, Renewal::Never, |api| {
            session::replan(api, &self.arguments)
        });
        answer?.ok_or(NO_DECISION)
    }
}

pub const NO_DECISION: SessionError = SessionError::Api(ApiError::Invalid(
    "The server returned no playback decision.",
));

impl From<InvalidReplan> for SessionError {
    fn from(invalid: InvalidReplan) -> Self {
        match invalid {
            InvalidReplan::NoIdentity => {
                let message = "The playback plan has no recovery identity.";
                SessionError::Api(ApiError::Invalid(message))
            }
            InvalidReplan::Count => SessionError::Impossible("too many plans were opened"),
            InvalidReplan::Position => SessionError::Position,
            InvalidReplan::Tracks => SessionError::Impossible("there is no such track"),
        }
    }
}
