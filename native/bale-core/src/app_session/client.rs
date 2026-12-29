//! The client that the app works with: who it is signed in as, and what of that is saved.

use std::sync::Arc;

use super::handover::{self, Login};
use super::profile::Closed;
use super::reachability::{Reachability, Waits};
use super::renewed::Keeper;
use super::saved_list::{ListError, open_account};
use super::saved_logins::{Proof, Secrets};
use super::start::Prepared;
use super::{AppSession, News, SessionError, is_active, moment};
use crate::api::{Api, Stop};
use crate::api_session::ApiSession;
use crate::app_storage::profile;
use crate::saved_servers::{SavedAccount, to_base_url};
use crate::server_probe;
use crate::sign_in::{Fresh, SignIn};

pub(super) struct Client {
    pub session: Arc<ApiSession>,
    pub sign_in: Arc<SignIn>,
    /// The saved account that it is signed in to, by its id; None while somebody new signs in.
    pub account: Option<String>,
    pub reachability: Arc<Reachability>,
    pub server_version: Option<String>,
    /// The sign-in page is opening because the server ended the session. It opens once.
    pub is_expiring: bool,
    /// How the profile that acts is shown.
    pub shown: Shown,
    pub closed: Option<Closed>,
}

impl Client {
    pub fn is(&self, sign_in: &Arc<SignIn>) -> bool {
        Arc::ptr_eq(&self.sign_in, sign_in)
    }

    /// Its address without a slash at its end.
    fn server(&self) -> &str {
        self.session.shown_address()
    }

    /// The app doesn't work with it any more: it asks nothing by itself.
    pub fn end(&mut self) {
        self.reachability.end();
        self.forget_closed_profile();
    }
}

/// The profile that is open, as the bar and Settings show it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Shown {
    pub name: Option<String>,
    /// Its picture's address.
    pub picture: Option<String>,
}

impl AppSession {
    /// The app works with this server from now on, in the place of the one before. The client is signed in to the open
    /// account, or to nobody yet. A login that [`Self::open_page`] prepared is opened with it.
    pub fn connect(&self, server: &str) -> Result<Arc<ApiSession>, SessionError> {
        // A saved login never reaches a server that the viewer didn't agree to use without encryption.
        if self.list.requires_http_approval(server) {
            let why = "HTTP approval is required.";
            return Err(SessionError::List(ListError::Refused(why)));
        }
        self.disconnect();
        let server = to_base_url(server);
        let session = Arc::new(ApiSession::of_viewer(server.clone(), self.device.clone()));
        let sign_in = session.sign_in().ok_or(SessionError::NotOpen)?.clone();
        let account = open_account(&self.list.state()).cloned();
        let reachability = self.watch(&session.server);
        let watch = reachability.clone();
        session.on_no_answer(Box::new(move || watch.got_no_answer()));
        let (is_on_screen, prepared) = {
            let mut open = self.open();
            let key = account.as_ref().map(|account| &account.credential_key);
            let is_for_it = |it: &Prepared| it.server == server && it.login.kept_as.as_ref() == key;
            let prepared = open.prepared.take().filter(is_for_it);
            let (login, shown) = prepared.map(|it| (it.login, it.shown)).unzip();
            open.client = Some(Client {
                session: session.clone(),
                sign_in: sign_in.clone(),
                account: account.as_ref().map(|account| account.id.clone()),
                reachability: reachability.clone(),
                server_version: None,
                is_expiring: false,
                shown: shown.unwrap_or_default(),
                closed: None,
            });
            (open.is_on_screen, login)
        };
        sign_in.belongs_to(Keeper::of(self, &sign_in));
        if let Some(login) = prepared {
            sign_in.restore(login);
        } else if let Some(account) = account {
            sign_in.is_kept_as(account.credential_key);
        }
        if is_on_screen {
            reachability.start();
        }
        self.read_server_version(session.server.clone(), sign_in);
        Ok(session)
    }

    fn watch(&self, server: &str) -> Arc<Reachability> {
        let (server, myself) = (server.to_owned(), self.myself.clone());
        let probe = move |stop: &Stop| {
            let headers = server_probe::uncached();
            let server = &server;
            let api = Api {
                server,
                headers: &headers,
                stop,
            };
            server_probe::info(api).unwrap_or(false)
        };
        let changed = move |is_back| {
            if let Some(session) = myself.upgrade() {
                session.tell(News::Reachability { is_back });
            }
        };
        Reachability::new(Box::new(probe), Box::new(changed), Waits::default())
    }

    /// For logs only, so nothing waits for it and nothing depends on it.
    fn read_server_version(&self, server: String, sign_in: Arc<SignIn>) {
        let myself = self.myself.clone();
        let read = move || {
            let (headers, stop) = (server_probe::uncached(), Stop::default());
            let api = Api {
                server: &server,
                headers: &headers,
                stop: &stop,
            };
            let version = server_probe::version(api).ok().flatten();
            let Some(session) = myself.upgrade() else {
                return;
            };
            {
                let mut open = session.open();
                let Some(client) = open.client.as_mut().filter(|c| c.is(&sign_in)) else {
                    return;
                };
                client.server_version = version;
            }
            session.tell(News::ServerVersion);
        };
        let _ = std::thread::Builder::new()
            .name("bale-version".into())
            .spawn(read);
    }

    /// The app works with no server. Whoever still has the session may finish what they ask, and nothing of it is saved but
    /// a renewed login for its own account.
    pub(super) fn disconnect(&self) -> Option<Arc<ApiSession>> {
        let mut client = self.open().client.take()?;
        client.end();
        // Its profiles are not the next account's.
        client.session.memory.household.forget();
        Some(client.session)
    }

    /// Saves the login and the profile of the moment for the open account. Nothing happens when nobody is signed in, or the
    /// app works with another account meanwhile.
    pub fn persist(&self) -> Result<(), SessionError> {
        let Some((sign_in, shown)) = self.with_client(|c| (c.sign_in.clone(), c.shown.clone()))
        else {
            return Ok(());
        };
        let Some(account) = self.open_account_of(&sign_in) else {
            return Ok(());
        };
        let Some(secrets) = secrets_of(&sign_in) else {
            return Ok(());
        };
        if let Some(client) = self.open().client.as_mut().filter(|c| c.is(&sign_in)) {
            client.is_expiring = false;
        }
        let latest = || secrets_of(&sign_in).unwrap_or(secrets);
        self.logins.keep(&account.credential_key, latest)?;
        self.list.update_account(&account.id, |account| {
            learn(account, &sign_in);
            // Who's watching has no profile of its own: the last pick stays.
            if let Some(profile) = sign_in.known().profile {
                account.profile_id = Some(profile);
                account.profile_name = shown.name;
                account.profile_avatar = shown.picture;
            }
        })?;
        Ok(())
    }

    /// Saves this server when it is new, and works with it from now on. Answers whether an account is open there.
    pub fn activate_server(
        &self,
        server: &str,
        name: Option<String>,
        verified_id: Option<String>,
    ) -> Result<bool, SessionError> {
        self.persist()?;
        self.list.add_and_activate(server, name, verified_id)?;
        self.disconnect();
        Ok(open_account(&self.list.state()).is_some())
    }

    /// Opens another account, or with None nobody, so that somebody new signs in.
    pub fn switch_account(
        &self,
        server_id: &str,
        account_id: Option<String>,
    ) -> Result<(), SessionError> {
        self.persist()?;
        self.list.activate_account(server_id, account_id)?;
        self.disconnect();
        Ok(())
    }

    /// Somebody signed in on the server that the app works with. A saved account that this is gets the new login; anybody
    /// else is saved as another account.
    pub fn keep_sign_in(&self, ticket: u64) -> Result<(), SessionError> {
        let Login {
            address,
            tokens,
            profile,
            proof,
        } = handover::take(ticket).ok_or(SessionError::NotOpen)?;
        let server = to_base_url(&address);
        let sign_in = {
            let open = self.open();
            let client = open.client.as_ref().filter(|c| c.server() == server);
            client.map(|client| client.sign_in.clone())
        };
        let is_active = is_active(&self.list.state(), &server);
        let sign_in = sign_in
            .filter(|_| is_active && !self.list.requires_http_approval(&server))
            .ok_or(SessionError::NotOpen)?;
        sign_in.sign_in(Fresh {
            tokens,
            profile,
            proof,
        });
        let user = sign_in.known().account.unwrap_or_default();
        let account = self.list.adopt_sign_in(user.id, user.username)?;
        sign_in.is_kept_as(account.credential_key.clone());
        if let Some(client) = self.open().client.as_mut().filter(|c| c.is(&sign_in)) {
            client.account = Some(account.id.clone());
            client.shown = Shown::default();
        }
        // The player's journal is kept for a login, and this is another one.
        profile::renew_playback_login(self.stores, &account.server_scope())?;
        self.persist()
    }
}

/// None: nobody is signed in.
pub(super) fn secrets_of(sign_in: &SignIn) -> Option<Secrets> {
    let kept = sign_in.kept()?;
    Some(Secrets {
        refresh_token: kept.refresh_token,
        access_token: kept.access_token,
        proof: Proof::Is(kept.proof),
    })
}

/// What a login that works says of its account.
pub(super) fn learn(account: &mut SavedAccount, sign_in: &SignIn) {
    let known = sign_in.known();
    account.access_token_expires_at = known.expires_at.and_then(moment::text);
    account.needs_sign_in = false;
    if let Some(user) = known.account {
        account.username = user.username.or(account.username.take());
        // An account of the time before accounts gets its id here.
        account.server_user_id = account.server_user_id.take().or(user.id);
    }
}
