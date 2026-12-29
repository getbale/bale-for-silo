//! What a page gets of its session and of this Xbox as it goes on screen, without asking the host or the server.

pub mod household;
pub mod kept;
pub mod kept_for_page;
pub mod player_settings;

use bale_core::api_session::ApiSession;
use bale_core::app_session::{self, saved_list};
use bale_core::app_storage::{self, Stores, profile};
use bale_core::saved_servers::{SavedAccount, to_base_url};

use crate::host::{Attach, Look};

/// Completes what the host said.
pub fn complete(attach: &mut Attach, session: &ApiSession) {
    complete_look(&mut attach.look, session);
    attach.audiobooks = shows_audiobooks(session);
    let app = app_session::here();
    attach.is_offline = app.is_some_and(|app| app.known().is_unreachable);
}

/// The badges and the rating sources as they are now; the colours stay the host's. Gives their version.
pub fn complete_look(look: &mut Look, session: &ApiSession) -> u64 {
    let (version, known) = session.memory.look.known();
    look.badges = known.badges;
    look.ratings = known.ratings;
    version
}

fn shows_audiobooks(session: &ApiSession) -> bool {
    let known = session.sign_in().map(|sign_in| sign_in.known());
    let Some(profile) = known.and_then(|known| known.profile) else {
        return false;
    };
    let saved = app_session::here().map(|app| app.list.state());
    let account = saved.as_deref().and_then(saved_list::open_account);
    kept_audiobooks(app_storage::here(), &session.server, account, &profile)
}

/// What can't be read is as if it had never been turned on.
fn kept_audiobooks(
    stores: &Stores,
    server: &str,
    account: Option<&SavedAccount>,
    profile: &str,
) -> bool {
    let scope = account.map_or_else(
        || profile.to_owned(),
        |account| account.profile_scope(profile),
    );
    profile::shows_audiobooks(stores, &to_base_url(server), &scope).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use bale_core::app_storage::memory;

    use super::*;
    use crate::test_visit::saved::account;

    const SERVER: &str = "https://first.example";

    fn viewer(profile: Option<&str>) -> ApiSession {
        let session = ApiSession::of_viewer(SERVER.into(), Vec::new());
        let sign_in = session.sign_in().unwrap();
        sign_in.use_profile(profile.map(str::to_owned), None);
        session
    }

    #[test]
    fn audiobooks_are_shown_where_the_viewer_turned_them_on() {
        let stores = memory::open();
        let (sam, robin) = (account("sam", "first", 1), account("robin", "first", 2));
        let scope = sam.profile_scope("one");
        profile::set_shows_audiobooks(&stores, SERVER, &scope, true).unwrap();
        let shows = |account, profile| kept_audiobooks(&stores, SERVER, account, profile);
        assert!(shows(Some(&sam), "one"));
        // Neither for another profile, nor for the same id of another account.
        assert!(!shows(Some(&sam), "two"));
        assert!(!shows(Some(&robin), "one"));
        assert!(!shows(None, "one"));
        // A login that isn't saved goes by the profile alone.
        profile::set_shows_audiobooks(&stores, SERVER, "one", true).unwrap();
        assert!(shows(None, "one"));
        // The address counts without the slash at its end.
        assert!(kept_audiobooks(
            &stores,
            "https://first.example/",
            None,
            "one"
        ));
    }

    #[test]
    fn without_a_profile_or_a_login_nothing_is_known() {
        for session in [viewer(None), ApiSession::of_nobody()] {
            let mut attach = crate::test_visit::attach();
            attach.look.accent = 7;
            complete(&mut attach, &session);
            assert!(!attach.audiobooks && !attach.is_offline);
            assert!(attach.look.badges.is_none() && attach.look.ratings.is_empty());
            assert_eq!(attach.look.accent, 7);
        }
    }

    #[test]
    fn a_page_gets_the_audiobooks_of_its_own_profile() {
        let session = viewer(Some("in-session-test"));
        assert!(!shows_audiobooks(&session));
        profile::set_shows_audiobooks(app_storage::here(), SERVER, "in-session-test", true)
            .unwrap();
        assert!(shows_audiobooks(&session));
    }
}
