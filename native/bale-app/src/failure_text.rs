//! What a page says when a request failed, as Android's UiText.kt errorText: the server's own words, the fixed network
//! text, else the page's own. Never a technical message, which tells a viewer nothing and may name an address.

use bale_core::api::ApiError;
use bale_core::dotnet::is_blank;

const NETWORK: &str = "Network error. Check your connection.";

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
