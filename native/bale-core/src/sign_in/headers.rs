//! What a request says of its sender (`SiloRequestHeaders` made the list before).

use std::sync::Arc;

use super::{ActingAs, NoLogin, SignIn, State};
use crate::api::Stop;
use crate::dotnet::is_blank;

/// The login, the profile and the client's names. Credentials: never log them.
pub type Headers = Vec<(String, String)>;

/// The bearer token among the headers.
pub fn token(headers: &[(String, String)]) -> Option<&str> {
    let (_, value) = headers
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case("authorization"))?;
    let (scheme, token) = value.split_at_checked(7)?;
    scheme.eq_ignore_ascii_case("bearer ").then_some(token)
}

/// Whether a request to this path carries no login: a renewal must not wait for itself, and signing in again must still
/// work after a renewal was refused.
pub fn is_without_login(path: &str) -> bool {
    path.ends_with("/api/v2/auth/refresh") || path.contains("/api/v2/auth/device/")
}

impl SignIn {
    /// The headers of the moment for `acting`, once the login is renewed if it has to be. `rejected`: the token that the
    /// server has just refused, which is renewed unless another request did that already. Without a login they name only the
    /// device.
    pub fn headers(
        self: &Arc<Self>,
        acting: &ActingAs,
        stop: &Stop,
        rejected: Option<&str>,
    ) -> Result<Headers, NoLogin> {
        if rejected.is_none() {
            self.check(acting)?;
            self.wait_for_end(stop)?;
        }
        self.renew_if_needed(stop, rejected)?;
        self.wait_for_end(stop)?;
        self.headers_now(acting)
    }

    /// The headers when nothing has to be waited for.
    pub fn headers_at_hand(&self, acting: &ActingAs) -> Option<Headers> {
        let has_to_wait = {
            let state = self.state();
            state.ending.is_some() || state.is_due(self.now())
        };
        (!has_to_wait).then(|| self.headers_now(acting).ok())?
    }

    /// Somebody else watches than the request is for: it isn't sent.
    pub fn check(&self, acting: &ActingAs) -> Result<(), NoLogin> {
        match self.state().is_current(acting) {
            true => Ok(()),
            false => Err(NoLogin::OtherViewer),
        }
    }

    fn headers_now(&self, acting: &ActingAs) -> Result<Headers, NoLogin> {
        let state = self.state();
        let mut headers = self.device.clone();
        if let Some(token) = state
            .access_token
            .as_ref()
            .filter(|token| !token.is_empty())
        {
            if !state.is_current(acting) {
                return Err(NoLogin::OtherViewer);
            }
            headers.push(("Authorization".into(), format!("Bearer {token}")));
            let (profile, proof) = state.profile_of(acting);
            let named = [("X-Profile-Id", profile), ("X-Profile-Token", proof)];
            for (name, value) in named {
                if let Some(value) = value.filter(|value| !is_blank(Some(value))) {
                    headers.push((name.into(), value.to_owned()));
                }
            }
        }
        Ok(headers)
    }
}

impl State {
    /// The profile that a request names, and the proof that its PIN was given.
    fn profile_of<'a>(&'a self, acting: &ActingAs) -> (Option<&'a str>, Option<&'a str>) {
        match acting {
            ActingAs::Current | ActingAs::Viewer(_) => {
                (self.profile.as_deref(), self.proof.as_deref())
            }
            // The profile may be deleted: naming it would make the household's list a "not found".
            ActingAs::Household => (None, self.proof.as_deref()),
            ActingAs::Closed(_) => {
                let closed = self.closed.as_ref();
                closed.map_or((None, None), |closed| {
                    (Some(closed.profile.as_str()), closed.proof.as_deref())
                })
            }
        }
    }
}
