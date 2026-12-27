//! What the pages of Requests say of a change and of a failure, in the words of the official app
//! (RequestPresentation.kt, RequestMutations.kt).

use bale_core::api::ApiError;
use bale_core::dotnet::is_blank;
use bale_core::http_request::Failure;
use bale_core::request_calls::{Outcome, is_uncertain};

use crate::host::{Request, ToastKind};

const NETWORK: &str = "Network error. Check your connection.";
const TIMEOUT: &str = "The server took too long to respond. Try again.";
pub const NO_LIST: &str = "Failed to load requests";

/// The end of a change the viewer asked for.
#[derive(Clone, Debug, PartialEq)]
pub struct Result {
    pub is_done: bool,
    /// The server may have made the change all the same.
    pub is_unconfirmed: bool,
    /// None: there is nothing to say.
    pub message: Option<String>,
}

/// What a kind of change says.
pub struct Texts {
    pub done: Option<&'static str>,
    /// The server may have made the change; None: it does no harm to make it twice, so this is a failure like any other.
    pub unconfirmed: Option<&'static str>,
    /// The server refused without a word.
    pub failed: &'static str,
}

pub const CANCEL: Texts = Texts {
    done: None,
    unconfirmed: Some("We couldn't confirm the cancellation. Refresh your requests to check it."),
    failed: "Couldn't cancel the request",
};

pub const SUBMIT: Texts = Texts {
    done: None,
    unconfirmed: Some("We couldn't confirm the request. Check My Requests before trying again."),
    failed: "Failed to submit request",
};

pub const FOLLOW: Texts = Texts {
    done: Some("We'll let you know when it's available"),
    ..UNFOLLOW
};

pub const UNFOLLOW: Texts = Texts {
    done: Some("Notification turned off"),
    unconfirmed: None,
    failed: "Failed to update notification",
};

pub const REMOVED: &str = "Request removed";

pub const REMOVE: Texts = Texts {
    done: Some(REMOVED),
    unconfirmed: Some("We couldn't confirm the removal. Refresh your requests to check it."),
    failed: "Couldn't remove the request",
};

/// How a change ended. None: another viewer came meanwhile, and it isn't theirs.
pub fn result(texts: &Texts, answer: core::result::Result<Outcome, ApiError>) -> Option<Result> {
    let said = |text: &str| Some(text.to_owned());
    let unconfirmed = |text: &str| (false, true, said(text));
    let (is_done, is_unconfirmed, message) = match (answer, texts.unconfirmed) {
        (Err(ApiError::Stopped), _) => return None,
        (Ok(Outcome::Done), _) => (true, false, texts.done.and_then(said)),
        // Another device had removed it.
        (Ok(Outcome::Gone), _) => (true, false, None),
        (Ok(Outcome::Changed), _) => {
            let changed = "This request changed since the list loaded, so it wasn't removed.";
            (false, false, said(changed))
        }
        (Ok(Outcome::Unconfirmed), Some(text)) => unconfirmed(text),
        (Ok(Outcome::NotSent | Outcome::Unconfirmed), _) => (false, false, None),
        (Err(error), Some(text)) if is_uncertain(&error) => unconfirmed(text),
        (Err(error), _) => (false, false, Some(failure(&error, texts.failed))),
    };
    Some(Result {
        is_done,
        is_unconfirmed,
        message,
    })
}

/// What a failed call says. `own`: the page's words, when the server has none.
pub fn failure(error: &ApiError, own: &str) -> String {
    let said = match error {
        ApiError::Refused(refusal) => {
            let kind = refusal.problem.kind.as_deref();
            // The name at the end of an address or a URN.
            let code = kind.and_then(|kind| kind.rsplit(['/', ':']).next());
            match code {
                Some("validation_failed") => "That request couldn't be submitted",
                Some(
                    "capability_disabled" | "capability_not_configured" | "capability_unsupported",
                ) => "Requests are turned off",
                _ => {
                    let detail = refusal.problem.detail.as_deref();
                    detail.filter(|text| !is_blank(Some(text))).unwrap_or(own)
                }
            }
        }
        ApiError::Stopped | ApiError::NoAnswer(Failure::Timeout) => TIMEOUT,
        ApiError::NoAnswer(_) => NETWORK,
        ApiError::Unreadable | ApiError::Invalid(_) | ApiError::OtherQuery => own,
    };
    said.to_owned()
}

/// Says how a change ended, when there is something to say.
pub fn toast(result: Result) -> Option<Request> {
    let kind = match result.is_done {
        true => ToastKind::Done,
        false => ToastKind::Info,
    };
    let text = result.message?;
    Some(Request::Toast { text, kind })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::failure_text::refused;

    fn problem(kind: &str, detail: Option<&str>) -> ApiError {
        let mut error = refused(409, Some("Title"), detail);
        if let ApiError::Refused(refusal) = &mut error {
            refusal.problem.kind = Some(kind.to_owned());
        }
        error
    }

    #[test]
    fn known_problems_have_words_of_their_own() {
        for (kind, text) in [
            (
                "urn:silo:problem:validation_failed",
                "That request couldn't be submitted",
            ),
            (
                "https://errors.example/capability_disabled",
                "Requests are turned off",
            ),
            ("capability_not_configured", "Requests are turned off"),
            ("x/capability_unsupported", "Requests are turned off"),
            ("urn:silo:problem:quota", "Detail"),
        ] {
            assert_eq!(failure(&problem(kind, Some("Detail")), NO_LIST), text);
        }
    }

    #[test]
    fn the_servers_detail_is_said_and_never_its_title() {
        let said = |detail| failure(&refused(500, Some("Title"), detail), "Own");
        assert_eq!(said(Some("Detail")), "Detail");
        assert_eq!(said(Some(" ")), "Own");
        assert_eq!(said(None), "Own");
    }

    #[test]
    fn a_call_without_an_answer_blames_the_time_or_the_network() {
        let said = |error| failure(&error, "Own");
        assert_eq!(said(ApiError::NoAnswer(Failure::Timeout)), TIMEOUT);
        assert_eq!(said(ApiError::Stopped), TIMEOUT);
        for failure in [
            Failure::ConnectTimeout,
            Failure::HostNotFound,
            Failure::Other,
        ] {
            assert_eq!(said(ApiError::NoAnswer(failure)), NETWORK, "{failure:?}");
        }
        for error in [
            ApiError::Unreadable,
            ApiError::Invalid("cursor"),
            ApiError::OtherQuery,
        ] {
            assert_eq!(said(error), "Own");
        }
    }

    #[test]
    fn a_change_ends_in_one_of_these_ways() {
        let end = |answer| {
            let end = result(&REMOVE, answer)?;
            Some((end.is_done, end.is_unconfirmed, end.message))
        };
        let said = |text: &str| Some(text.to_owned());
        let unconfirmed = Some((false, true, REMOVE.unconfirmed.map(str::to_owned)));
        assert_eq!(end(Ok(Outcome::Done)), Some((true, false, said(REMOVED))));
        assert_eq!(end(Ok(Outcome::Gone)), Some((true, false, None)));
        assert_eq!(
            end(Ok(Outcome::Changed)),
            Some((
                false,
                false,
                said("This request changed since the list loaded, so it wasn't removed.")
            ))
        );
        assert_eq!(end(Ok(Outcome::NotSent)), Some((false, false, None)));
        assert_eq!(end(Ok(Outcome::Unconfirmed)), unconfirmed);
        assert_eq!(end(Err(ApiError::Unreadable)), unconfirmed);
        assert_eq!(
            end(Err(ApiError::NoAnswer(Failure::Refused))),
            Some((false, false, said(NETWORK)))
        );
        assert_eq!(
            end(Err(refused(500, None, None))),
            Some((false, false, said(REMOVE.failed)))
        );
        assert_eq!(end(Err(ApiError::Stopped)), None);
        assert_eq!(
            result(&CANCEL, Ok(Outcome::Done)).map(|end| end.message),
            Some(None)
        );
    }
}
