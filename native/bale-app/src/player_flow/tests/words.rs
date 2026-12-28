//! The questions and the controls' news in a few words, for the trace.

use bale_core::player_session::attempt::NewPlan;

use crate::player_flow::order::Question;
use crate::player_flow::world::ControlsNews;

pub fn words_of(question: &Question) -> String {
    match question {
        Question::Settled => "settled".into(),
        Question::FreeMemory => "memory".into(),
        Question::PrepareStart(_) => "prepare".into(),
        Question::Claims(_) => "claims".into(),
        Question::Probe(_) => "probe".into(),
        Question::Start(start) => match start.place {
            Some(place) => format!("start {place}"),
            None => "start".into(),
        },
        Question::NewPlan {
            wanted, lowered, ..
        } => {
            let estimate = lowered.as_ref().and_then(|l| l.bandwidth_estimate_kbps);
            let lowered = estimate.map(|kbps| format!(" lowered {kbps}"));
            format!("{}{}", words_of_plan(wanted), lowered.unwrap_or_default())
        }
        Question::Attach(place) => format!("attach {} {}", place.session, place.position),
        Question::Post(place) if place.is_paused => format!("post {} paused", place.position),
        Question::Post(place) => format!("post {}", place.position),
        Question::Watch { renews: true, .. } => "watch".into(),
        Question::Watch { .. } => "watch only".into(),
        Question::Abandon(session) => format!("abandon {session}"),
        Question::Stop(place) => format!("stop {} {}", place.session, place.position),
        Question::Summary(_) => "summary".into(),
        Question::SaveTrack(_) => "save".into(),
        Question::ReadAppearance => "look".into(),
        Question::EnableHdr => "hdr".into(),
        Question::MatchDisplay(_) => "match".into(),
        Question::RestoreDisplay => "restore".into(),
    }
}

fn words_of_plan(wanted: &NewPlan) -> String {
    let at = |place: &Option<f64>| place.map_or("-".to_owned(), |place| place.to_string());
    match wanted {
        NewPlan::Seek { position } => format!("plan seek {}", at(position)),
        NewPlan::Tracks {
            position,
            audio,
            subtitle,
        } => format!("plan tracks {} {audio:?} {subtitle:?}", at(position)),
        NewPlan::AudioReport { position, audio } => {
            format!("plan audio report {} {audio}", at(position))
        }
        NewPlan::Quality { position, step } => {
            let estimate = step.bandwidth_estimate_kbps;
            format!("plan quality {} {estimate:?}", at(position))
        }
        NewPlan::Failure {
            position, failure, ..
        } => {
            let class = failure.as_ref().map_or("-", |f| &*f.classification);
            format!("plan failure {} {class}", at(position))
        }
        NewPlan::HdrOutput { position } => format!("plan hdr output {}", at(position)),
        _ => "plan again".into(),
    }
}

pub fn name_of(news: &ControlsNews) -> &'static str {
    match news {
        ControlsNews::Tick => "Tick",
        ControlsNews::WaitChanged => "WaitChanged",
        ControlsNews::FilmBegan => "FilmBegan",
        ControlsNews::FilmEnds => "FilmEnds",
        ControlsNews::Back => "Back",
        ControlsNews::RecordReturn => "RecordReturn",
        ControlsNews::HideSkipFeedback => "HideSkipFeedback",
        ControlsNews::SystemSkip { .. } => "SystemSkip",
        ControlsNews::SystemToggle => "SystemToggle",
        ControlsNews::BeginAttempt(_) => "BeginAttempt",
        ControlsNews::TakePlan(_) => "TakePlan",
        ControlsNews::ShowTracks(_) => "ShowTracks",
        ControlsNews::PickEnded => "PickEnded",
        ControlsNews::QualityPill { .. } => "QualityPill",
        ControlsNews::QualityNotice(_) => "QualityNotice",
    }
}
