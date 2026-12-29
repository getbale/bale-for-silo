//! What a page follows on the server while it is on screen and the app isn't suspended.

use std::sync::Arc;

use crate::app_log;
use bale_core::api_session::ApiSession;
use bale_core::home_follow::{Follow, Told};
use ui::log;

/// Says that the page is to read again. Never on the page's own thread.
pub type Outdated = Arc<dyn Fn() + Send + Sync>;

pub struct Followed {
    session: Arc<ApiSession>,
    profile: String,
    outdated: Outdated,
    /// None while the app is suspended, or when there is no thread for it: the page keeps its own reads.
    follow: Option<Follow>,
}

impl Followed {
    pub fn start(session: Arc<ApiSession>, profile: String, outdated: Outdated) -> Self {
        let mut followed = Self {
            session,
            profile,
            outdated,
            follow: None,
        };
        followed.set_power(true);
        followed
    }

    /// A new subscription reads again once it is live, which makes up for the time without one.
    pub fn set_power(&mut self, is_on: bool) {
        if !is_on {
            self.follow = None;
        } else if self.follow.is_none() {
            let outdated = Arc::clone(&self.outdated);
            let tell = move |told| match told {
                Told::Outdated => outdated(),
                Told::Note(note) => log::write(&format!("Home events: {note}")),
            };
            let started = Follow::start(Arc::clone(&self.session), self.profile.clone(), tell);
            match started {
                Ok(follow) => self.follow = Some(follow),
                Err(error) => app_log::failed("Home events: no thread", &error),
            }
        }
    }
}
