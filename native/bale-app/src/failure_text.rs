//! What a page says when a request failed, as Android's UiText.kt errorText: the server's own words, the fixed network
//! text, else the page's own. Never a technical message, which tells a viewer nothing and may name an address.

use bale_core::api::ApiError;
use bale_core::dotnet::is_blank;

const NETWORK: &str = "Network error. Check your connection.";
pub const PROFILE_NETWORK: &str = "Network error. Please try again.";
/// A press whose dialog, menu or page doesn't come (behavior-spec.md ST-7).
pub const COULDNT_OPEN: &str = "This couldn't open";
const PASSWORD_CHANGE_REQUIRED: &str = "Your password needs to be reset. Use the Silo mobile app or website to set a new one, then come back.";

pub fn failure_text(error: &ApiError, own: &str) -> String {
    match error {
        ApiError::Refused(refusal) => {
            let words = [&refusal.problem.detail, &refusal.problem.title];
            let mut words = words.into_iter().flatten();
            let said = words.find(|words| !is_blank(Some(words)));
            said.cloned().unwrap_or_else(|| own.to_owned())
        }
        ApiError::NoAnswer(_) | ApiError::Stopped => NETWORK.to_owned(),
        ApiError::Unreadable | ApiError::Invalid(_) | ApiError::OtherQuery => own.to_owned(),
    }
}

/// Why there is no answer, for the log: without what the server or the address says.
pub fn failure_kind(error: &ApiError) -> String {
    match error {
        ApiError::Stopped => "stopped".to_owned(),
        ApiError::NoAnswer(failure) => format!("no answer ({failure:?})"),
        ApiError::Refused(refusal) => format!("refused with {}", refusal.status),
        ApiError::Unreadable | ApiError::Invalid(_) | ApiError::OtherQuery => {
            "an answer that can't be read".to_owned()
        }
    }
}

/// [`failure_text`] for the account's profiles (ProfileRepository.kt errorMessage): other words for the network, and where to go
/// with a password that has to be changed first.
pub fn profile_failure_text(error: &ApiError, own: &str) -> String {
    let ApiError::Refused(refusal) = error else {
        return match error {
            ApiError::NoAnswer(_) => PROFILE_NETWORK.to_owned(),
            _ => own.to_owned(),
        };
    };
    let problem = &refusal.problem;
    let kind = problem.kind.as_deref().unwrap_or_default();
    if kind.ends_with("/password_change_required") {
        return PASSWORD_CHANGE_REQUIRED.to_owned();
    }
    let mut words = [&problem.detail, &problem.title].into_iter().flatten();
    let said = words.find(|words| !refusal.unreadable && !words.is_empty());
    said.cloned().unwrap_or_else(|| own.to_owned())
}

#[cfg(test)]
pub(crate) fn refused(status: u16, title: Option<&str>, detail: Option<&str>) -> ApiError {
    use bale_core::api::{Problem, Refusal};
    ApiError::Refused(Refusal {
        status,
        login_rejected: false,
        unreadable: false,
        problem: Problem {
            title: title.map(str::to_owned),
            detail: detail.map(str::to_owned),
            ..Problem::default()
        },
        errors: Vec::new(),
    })
}

#[cfg(test)]
mod tests {
    use bale_core::http_request::Failure;

    use super::*;

    #[test]
    fn the_servers_own_words_come_first() {
        let text = |title, detail| failure_text(&refused(500, title, detail), "Own");
        assert_eq!(text(Some("Title"), Some("Detail")), "Detail");
        assert_eq!(text(Some("Title"), Some(" ")), "Title");
        assert_eq!(text(Some("Title"), None), "Title");
        assert_eq!(text(None, None), "Own");
    }

    #[test]
    fn a_request_without_an_answer_blames_the_network() {
        for error in [ApiError::NoAnswer(Failure::Timeout), ApiError::Stopped] {
            assert_eq!(failure_text(&error, "Own"), NETWORK);
        }
    }

    #[test]
    fn a_profiles_failure_says_what_to_do() {
        let text = |error| profile_failure_text(&error, "Own");
        assert_eq!(text(refused(409, Some("Title"), Some("Taken"))), "Taken");
        assert_eq!(text(refused(409, Some("Title"), Some(""))), "Title");
        assert_eq!(text(refused(409, None, None)), "Own");
        // The server's words as they are, even blank ones.
        assert_eq!(text(refused(500, Some(""), Some(" "))), " ");
        let network = ApiError::NoAnswer(Failure::Timeout);
        assert_eq!(text(network), "Network error. Please try again.");
        assert_eq!(text(ApiError::Unreadable), "Own");
        let change = |edit: fn(&mut bale_core::api::Refusal)| {
            let mut error = refused(403, Some("Title"), None);
            if let ApiError::Refused(refusal) = &mut error {
                edit(refusal);
            }
            text(error)
        };
        assert_eq!(change(|refusal| refusal.unreadable = true), "Own");
        assert_eq!(
            change(|refusal| {
                refusal.problem.kind = Some("https://silo.example/password_change_required".into());
            }),
            "Your password needs to be reset. Use the Silo mobile app or website to set a new one, then come back."
        );
    }

    #[test]
    fn nothing_technical_reaches_the_viewer() {
        let errors = [
            ApiError::Unreadable,
            ApiError::OtherQuery,
            ApiError::Invalid("cursor"),
        ];
        for error in errors {
            assert_eq!(failure_text(&error, "Own"), "Own");
        }
    }
}
