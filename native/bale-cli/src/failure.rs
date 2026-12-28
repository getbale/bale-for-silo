//! Why a command didn't do what it was asked for.

use std::io;

use bale_app::player_flow::errors::Trouble;
use bale_core::api::{ApiError, Refusal};
use bale_core::film_order;
use bale_core::player_session::error::SessionError;
use bale_core::problem_log::{ProblemErrorFacts, ProblemFacts, describe};
use bale_core::sign_in::{NoLogin, Unanswered};

#[derive(Debug)]
pub enum Failure {
    /// The words of the command aren't ones it knows.
    Usage,
    /// The same, with what is wrong about them.
    Misused(&'static str),
    /// One line for whoever typed the command.
    Said(String),
}

pub type Done<T = ()> = Result<T, Failure>;

impl Failure {
    pub fn said(line: impl Into<String>) -> Self {
        Self::Said(line.into())
    }

    /// A step of a play. The server's own sentences and a request's address can contain grants: only known codes are said.
    pub fn of_play(step: &str, error: &SessionError) -> Self {
        Self::said(format!("{step} failed: {}", in_codes(error)))
    }

    pub fn of_film(step: &str, failure: &film_order::Failure) -> Self {
        Self::said(format!("{step} failed: {failure:?}"))
    }

    pub fn of_trouble(step: &str, trouble: &Trouble) -> Self {
        Self::said(trouble.line(step))
    }
}

fn in_codes(error: &SessionError) -> String {
    match error {
        SessionError::Api(ApiError::Refused(refusal)) => describe(&facts(refusal)),
        SessionError::Api(ApiError::NoAnswer(failure)) => format!("no answer ({failure:?})"),
        SessionError::Api(ApiError::Stopped) => "canceled".to_owned(),
        SessionError::Api(ApiError::Unreadable) => "the answer can't be read".to_owned(),
        SessionError::Api(ApiError::OtherQuery) => "another query's page".to_owned(),
        SessionError::Api(ApiError::Invalid(why))
        | SessionError::Impossible(why)
        | SessionError::Broken(why) => (*why).to_owned(),
        SessionError::Journal(_) | SessionError::DamagedJournal => "the journal".to_owned(),
        SessionError::Position => "no place in a film".to_owned(),
    }
}

fn facts(refusal: &Refusal) -> ProblemFacts {
    let errors = refusal.errors.iter();
    ProblemFacts {
        kind: refusal.problem.kind.clone(),
        title: refusal.problem.title.clone(),
        response_status_code: refusal.status.into(),
        status: None,
        errors: errors
            .map(|error| ProblemErrorFacts {
                location: error.location.clone(),
                code: error.code.clone(),
            })
            .collect(),
    }
}

impl From<ApiError> for Failure {
    fn from(error: ApiError) -> Self {
        Self::Said(match error {
            ApiError::Refused(refusal) => refused(&refusal),
            ApiError::NoAnswer(failure) => format!("The server didn't answer: {failure:?}."),
            ApiError::Stopped => "Canceled.".to_owned(),
            ApiError::Unreadable => "The server's answer can't be read.".to_owned(),
            ApiError::OtherQuery => "That page belongs to another query.".to_owned(),
            ApiError::Invalid(why) => why.to_owned(),
        })
    }
}

/// What the server said, or only its status when that was no problem document, such as a proxy's page.
fn refused(refusal: &Refusal) -> String {
    let (title, detail) = (&refusal.problem.title, &refusal.problem.detail);
    let said = [title, detail].into_iter().flatten();
    let said: Vec<&str> = said.map(|text| text.trim_end_matches('.')).collect();
    match said.is_empty() {
        true => format!("Server said {}.", refusal.status),
        false => format!("Server said {}: {}.", refusal.status, said.join(". ")),
    }
}

impl From<NoLogin> for Failure {
    fn from(why: NoLogin) -> Self {
        match why {
            NoLogin::Failed(error) => error.into(),
            NoLogin::Stopped => ApiError::Stopped.into(),
            NoLogin::Over | NoLogin::Empty | NoLogin::OtherViewer => {
                Self::said("The server doesn't take the saved sign-in any more.")
            }
        }
    }
}

impl From<Unanswered<ApiError>> for Failure {
    fn from(why: Unanswered<ApiError>) -> Self {
        why.for_page().into()
    }
}

/// The output's reader is gone, or a file can't be written.
impl From<io::Error> for Failure {
    fn from(error: io::Error) -> Self {
        Self::Said(error.to_string())
    }
}

#[cfg(test)]
mod tests {
    use bale_core::api::Problem;

    use super::*;

    fn refusal(title: Option<&str>, detail: Option<&str>) -> Refusal {
        Refusal {
            status: 409,
            login_rejected: false,
            unreadable: false,
            problem: Problem {
                kind: Some("https://example.test/secret".to_owned()),
                title: title.map(str::to_owned),
                detail: detail.map(str::to_owned),
                reason: None,
            },
            errors: Vec::new(),
        }
    }

    #[test]
    fn a_refusal_is_what_the_server_said() {
        let said = |title, detail| refused(&refusal(title, detail));
        assert_eq!(
            said(Some("Conflict"), Some("Try again.")),
            "Server said 409: Conflict. Try again."
        );
        assert_eq!(said(None, None), "Server said 409.");
    }

    #[test]
    fn a_play_says_known_codes_only() {
        let refusal = refusal(Some("a grant"), Some("another grant"));
        let error = SessionError::Api(ApiError::Refused(refusal));
        let Failure::Said(line) = Failure::of_play("play-plan", &error) else {
            panic!("it has a line");
        };
        assert!(line.starts_with("play-plan failed: http=409"), "{line}");
        assert!(
            !line.contains("grant") && !line.contains("secret"),
            "{line}"
        );
    }
}
