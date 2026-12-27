//! What sign-in says when something goes wrong, word for word as the official apps (ServerContract.kt,
//! TvServerSetupViewModel.kt, TvAuthInputRules.kt, TvLoginViewModel.kt).

use bale_core::account_calls::sign_in::SignInOptions;
use bale_core::api::ApiError;
use bale_core::dotnet::is_blank;
use bale_core::server_probe::Outcome;

pub const NETWORK: &str = "Network error. Check your connection.";
pub const LOGIN_FAILED: &str = "Login failed";
pub const USERNAME_MISSING: &str = "Username is required";
pub const PASSWORD_MISSING: &str = "Password is required";
pub const WRONG_PASSWORD: &str = "Incorrect username or password.";
pub const NOT_KEPT: &str = "Unable to save this session. Try again.";

pub const LIST_UNREADABLE: &str =
    "Unable to load the saved server list. Your saved session has not been removed.";
pub const SERVER_REFUSED: &str = "Unable to save the server. Please try again.";

const UNREACHABLE: &str = "Could not reach a Silo server at that address.";
const UPDATE_REQUIRED: &str = "This server runs an older Silo release that this app no longer supports. Update the server, then try again.";
const JELLYFIN: &str =
    "This address is for Jellyfin-compatible apps. Use your main Silo server address instead.";
pub const NEEDS_SETUP: &str =
    "This server has no accounts yet. Set it up on your phone or in a browser, then try again.";

const RATE_LIMITED: &str = "Too many attempts. Wait a moment, then try again.";
const PROVIDER_UNREACHABLE: &str =
    "The sign-in service can't be reached right now. Try again later.";

/// Why the address that was asked last is no server to sign in to.
pub fn probe_failure(outcome: &Outcome) -> String {
    match outcome {
        Outcome::UpdateRequired => UPDATE_REQUIRED.to_owned(),
        Outcome::Jellyfin => JELLYFIN.to_owned(),
        Outcome::NeedsSetup => NEEDS_SETUP.to_owned(),
        Outcome::Unreachable { detail: Some(said) } if !said.is_empty() => {
            format!("Could not reach server: {said}")
        }
        _ => UNREACHABLE.to_owned(),
    }
}

/// Nothing to send yet: only blanks count, and what is typed is never changed.
pub fn missing(username: &str, password: &str) -> Option<&'static str> {
    if is_blank(Some(username)) {
        return Some(USERNAME_MISSING);
    }
    is_blank(Some(password)).then_some(PASSWORD_MISSING)
}

pub struct PasswordFailure {
    pub text: String,
    /// The server takes no passwords any more.
    pub turned_off: bool,
}

pub fn password_failure(error: &ApiError, options: &SignInOptions) -> PasswordFailure {
    let refusal = match error {
        ApiError::Refused(refusal) if !refusal.unreadable => refusal,
        _ => {
            return PasswordFailure {
                text: NETWORK.to_owned(),
                turned_off: false,
            };
        }
    };
    let kind = refusal.problem.kind.as_deref().unwrap_or_default();
    let problem = kind.rsplit('/').next().unwrap_or_default();
    let detail = refusal.problem.detail.as_deref();
    let text = of_problem(problem, options.directory_name.as_deref())
        .unwrap_or_else(|| of_status(refusal.status, options.provider_name.as_deref(), detail));
    PasswordFailure {
        text,
        turned_off: problem == "local_login_disabled",
    }
}

fn of_problem(problem: &str, directory: Option<&str>) -> Option<String> {
    let external = directory.unwrap_or("the sign-in provider");
    let text = match problem {
        "local_login_disabled" => {
            "Password sign-in is turned off on this server. Use your phone instead."
        }
        "not_permitted" => "Your account isn't allowed to use this server.",
        "password_expired" => "Your password has expired. Change it, then sign in again.",
        "provider_unavailable" => PROVIDER_UNREACHABLE,
        "email_in_use" => {
            return Some(format!(
                "An account with this email already exists. Ask an admin to connect it to {external}."
            ));
        }
        "identity_linked_elsewhere" => {
            return Some(format!(
                "That {external} account is already connected to another account."
            ));
        }
        "account_required" => {
            "You don't have an account on this server yet. Ask an admin to add you."
        }
        "identity_changed" => "The account or server changed. Start sign-in again.",
        "rate_limited" => RATE_LIMITED,
        _ => return None,
    };
    Some(text.to_owned())
}

fn of_status(status: u16, provider: Option<&str>, detail: Option<&str>) -> String {
    let text = match (status, provider) {
        (429, _) => RATE_LIMITED,
        (401, None) => WRONG_PASSWORD,
        (401, Some(provider)) => {
            return format!(
                "{WRONG_PASSWORD} If you sign in with {provider}, use your phone instead."
            );
        }
        (403, _) => "Account is disabled",
        (503, _) => PROVIDER_UNREACHABLE,
        _ if is_blank(detail) => LOGIN_FAILED,
        _ => detail.unwrap_or_default(),
    };
    text.to_owned()
}

#[cfg(test)]
mod tests {
    use bale_core::api::{Problem, Refusal};
    use bale_core::http_request::Failure;

    use super::*;

    fn refused(status: u16, problem: Option<&str>, detail: Option<&str>) -> ApiError {
        ApiError::Refused(Refusal {
            status,
            login_rejected: false,
            unreadable: false,
            problem: Problem {
                kind: problem.map(|name| format!("https://example.org/problems/{name}")),
                detail: detail.map(str::to_owned),
                ..Problem::default()
            },
            errors: Vec::new(),
        })
    }

    #[test]
    fn a_problem_is_told_before_its_status() {
        let plain = SignInOptions::default();
        let named = SignInOptions {
            provider_name: Some("Acme".to_owned()),
            directory_name: Some("Directory".to_owned()),
            ..SignInOptions::default()
        };
        for (status, problem, detail, options, expected) in [
            (401, None, None, &plain, "Incorrect username or password."),
            (
                401,
                None,
                None,
                &named,
                "Incorrect username or password. If you sign in with Acme, use your phone instead.",
            ),
            (
                403,
                Some("local_login_disabled"),
                None,
                &plain,
                "Password sign-in is turned off on this server. Use your phone instead.",
            ),
            (
                403,
                Some("not_permitted"),
                None,
                &plain,
                "Your account isn't allowed to use this server.",
            ),
            (403, None, Some("words"), &plain, "Account is disabled"),
            (
                401,
                Some("password_expired"),
                None,
                &plain,
                "Your password has expired. Change it, then sign in again.",
            ),
            (
                503,
                Some("provider_unavailable"),
                None,
                &plain,
                "The sign-in service can't be reached right now. Try again later.",
            ),
            (
                503,
                None,
                None,
                &plain,
                "The sign-in service can't be reached right now. Try again later.",
            ),
            (
                409,
                Some("email_in_use"),
                None,
                &named,
                "An account with this email already exists. Ask an admin to connect it to Directory.",
            ),
            (
                409,
                Some("email_in_use"),
                None,
                &plain,
                "An account with this email already exists. Ask an admin to connect it to the sign-in provider.",
            ),
            (
                409,
                Some("identity_linked_elsewhere"),
                None,
                &named,
                "That Directory account is already connected to another account.",
            ),
            (
                403,
                Some("account_required"),
                None,
                &plain,
                "You don't have an account on this server yet. Ask an admin to add you.",
            ),
            (
                409,
                Some("identity_changed"),
                None,
                &plain,
                "The account or server changed. Start sign-in again.",
            ),
            (
                400,
                Some("rate_limited"),
                None,
                &plain,
                "Too many attempts. Wait a moment, then try again.",
            ),
            (
                429,
                None,
                None,
                &plain,
                "Too many attempts. Wait a moment, then try again.",
            ),
            (422, None, Some("Its own words."), &plain, "Its own words."),
            (500, None, Some(" "), &plain, "Login failed"),
            (500, Some("something_new"), None, &plain, "Login failed"),
        ] {
            let failure = password_failure(&refused(status, problem, detail), options);
            assert_eq!(failure.text, expected);
            assert_eq!(failure.turned_off, problem == Some("local_login_disabled"));
        }
    }

    #[test]
    fn no_answer_of_the_server_is_the_networks_fault() {
        let ApiError::Refused(mut page) = refused(502, None, None) else {
            unreachable!()
        };
        page.unreadable = true;
        for error in [
            ApiError::NoAnswer(Failure::Timeout),
            ApiError::Unreadable,
            ApiError::Refused(page),
        ] {
            let failure = password_failure(&error, &SignInOptions::default());
            assert_eq!(failure.text, "Network error. Check your connection.");
            assert!(!failure.turned_off);
        }
    }

    #[test]
    fn only_blanks_are_missing() {
        assert_eq!(missing(" ", "x"), Some("Username is required"));
        assert_eq!(missing("x", "\t"), Some("Password is required"));
        assert_eq!(missing(" x ", " x "), None);
    }

    #[test]
    fn an_address_that_is_no_server_says_why() {
        let unreachable = |detail: Option<&str>| Outcome::Unreachable {
            detail: detail.map(str::to_owned),
        };
        for (outcome, expected) in [
            (
                unreachable(None),
                "Could not reach a Silo server at that address.",
            ),
            (
                unreachable(Some("")),
                "Could not reach a Silo server at that address.",
            ),
            (
                unreachable(Some("Down for repairs.")),
                "Could not reach server: Down for repairs.",
            ),
            (
                Outcome::UpdateRequired,
                "This server runs an older Silo release that this app no longer supports. Update the server, then try again.",
            ),
            (
                Outcome::Jellyfin,
                "This address is for Jellyfin-compatible apps. Use your main Silo server address instead.",
            ),
            (
                Outcome::NeedsSetup,
                "This server has no accounts yet. Set it up on your phone or in a browser, then try again.",
            ),
        ] {
            assert_eq!(probe_failure(&outcome), expected);
        }
    }
}
