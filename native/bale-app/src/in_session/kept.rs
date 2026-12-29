//! What this Xbox keeps for whoever is here: their accent, what a library's Browse shows, and whether the menu has audiobooks.
//! Each has a name of its own there, made of the server, the account and the profile.

use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};

use bale_core::api_session::ApiSession;
use bale_core::app_session::{self, saved_list};
use bale_core::app_storage::profile::{self, LibraryBrowse};
use bale_core::app_storage::{StoreError, Stores, device, server};
use bale_core::known_artwork;
use bale_core::saved_servers::{SavedAccount, to_base_url};
use bale_core::stored_address::{escaped, readable};
use bale_core::viewer_accent::{accent_of, normal_accent};

use crate::host::OnThisXbox;
use crate::navigation::target::{Facts, Needs};

/// Whose it is.
#[derive(Clone, Debug, PartialEq)]
pub struct Keeper {
    /// The server's address as the viewer sees it.
    address: String,
    profile: Option<String>,
    /// Profile ids repeat between accounts: the account is in it.
    scope: Option<String>,
    /// The session's number for whoever acts.
    viewer: u64,
}

impl Keeper {
    /// Whoever acts in this session, with the account that is open now.
    pub fn of(session: &ApiSession) -> Self {
        let saved = app_session::here().map(|app| app.list.state());
        let account = saved.as_deref().and_then(saved_list::open_account);
        Self::with_account(session, account)
    }

    fn with_account(session: &ApiSession, account: Option<&SavedAccount>) -> Self {
        let known = session.sign_in().map(|sign_in| sign_in.known());
        let viewer = known.as_ref().map_or(0, |known| known.viewer.number());
        let profile = known.and_then(|known| known.profile);
        // A login that isn't saved goes by the profile alone.
        let scope = |profile: &String| {
            account.map_or_else(|| profile.clone(), |account| account.profile_scope(profile))
        };
        Self {
            address: session.shown_address().to_owned(),
            scope: profile.as_ref().map(scope),
            profile,
            viewer,
        }
    }

    /// What a library's Browse keeps its sort and filter under.
    pub fn library(&self, library: &str, media_type: Option<&str>) -> LibraryBrowse {
        let address = readable(&self.address);
        LibraryBrowse::of(&address, self.scope.as_deref(), library, media_type)
    }

    /// The name of the server's settings that this Xbox remembers.
    pub fn settings_key(&self) -> Option<String> {
        let profile = self.profile.as_deref().filter(|id| !id.is_empty())?;
        Some(format!("{}\n{profile}", escaped(&self.address)))
    }

    /// Whose settings those are. `key`: [`Self::settings_key`].
    pub fn whose<'a>(&self, key: Option<&'a str>) -> known_artwork::Whose<'a> {
        known_artwork::Whose {
            viewer: self.viewer,
            key,
        }
    }

    pub fn shows_audiobooks(&self, stores: &Stores) -> Result<bool, StoreError> {
        let Some(scope) = &self.scope else {
            return Ok(false);
        };
        profile::shows_audiobooks(stores, &self.server(), scope)
    }

    /// False: there is nobody to keep it for.
    pub fn keep_audiobooks(&self, stores: &Stores, shows: bool) -> Result<bool, StoreError> {
        let Some(scope) = &self.scope else {
            return Ok(false);
        };
        profile::set_shows_audiobooks(stores, &self.server(), scope, shows)?;
        Ok(true)
    }

    fn own_accent(&self, stores: &Stores) -> Result<Option<String>, StoreError> {
        let Some(scope) = &self.scope else {
            return Ok(None);
        };
        profile::accent(stores, scope)
    }

    /// None: the server's. What is no colour counts as that too.
    pub fn keep_accent(&self, stores: &Stores, accent: Option<&str>) -> Result<(), StoreError> {
        let Some(scope) = &self.scope else {
            return Ok(());
        };
        profile::keep_accent(stores, scope, accent.and_then(normal_accent).as_deref())
    }

    /// The server's address as what is kept of it is named.
    fn server(&self) -> String {
        to_base_url(&readable(&self.address))
    }
}

/// The accents of the servers that were open since the app started. Each is read once: what a server says of itself later
/// counts from the next start on.
#[derive(Default)]
pub struct ServerAccents(Mutex<HashMap<String, Option<String>>>);

impl ServerAccents {
    /// None: the server has none.
    fn of(&self, stores: &Stores, server: String) -> Result<Option<String>, StoreError> {
        let mut known = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(accent) = known.get(&server) {
            return Ok(accent.clone());
        }
        let accent = server::accent(stores, &server)?;
        known.insert(server, accent.clone());
        Ok(accent)
    }
}

/// The accents of whoever is here, or of nobody.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Accents {
    /// The viewer's own choice, as it is stored.
    pub own: Option<String>,
    server: Option<String>,
}

impl Accents {
    pub fn of(
        keeper: Option<&Keeper>,
        stores: &Stores,
        servers: &ServerAccents,
    ) -> Result<Self, StoreError> {
        let Some(keeper) = keeper else {
            return Ok(Self::default());
        };
        Ok(Self {
            own: keeper.own_accent(stores)?,
            server: servers.of(stores, keeper.server())?,
        })
    }

    /// The one that counts, as #RRGGBB.
    pub fn shown(&self) -> String {
        accent_of(self.own.as_deref(), self.server.as_deref())
    }

    /// What counts without a choice of the viewer's.
    pub fn of_server(&self) -> String {
        accent_of(None, self.server.as_deref())
    }
}

/// What a new page starts with. `languages`: the viewer's, and what they fall back to.
pub fn facts(
    needs: &Needs,
    keeper: &Keeper,
    stores: &Stores,
    languages: impl FnOnce() -> Vec<String>,
) -> Result<Facts, StoreError> {
    let mut facts = Facts::default();
    match needs {
        Needs::Library {
            library_id,
            media_type,
        } => {
            let library = keeper.library(library_id, media_type.as_deref());
            facts.filter = library.filter(stores)?;
            facts.preserve = library.is_kept(stores)?;
        }
        Needs::Calendar => {
            facts.filter = device::calendar_filter(stores)?;
            facts.languages = languages();
        }
    }
    Ok(facts)
}

/// What Settings shows of it. `accents`: the keeper's.
pub fn on_this_xbox(
    keeper: &Keeper,
    accents: Accents,
    stores: &Stores,
) -> Result<OnThisXbox, StoreError> {
    Ok(OnThisXbox {
        opens_last_profile: device::opens_last_profile(stores)?,
        sdr_white_nits: device::sdr_white_nits(stores),
        uses_xbox_captions: keeper.uses_xbox_captions(stores),
        buffering_quality_mode: keeper.remembered_buffering_mode(stores),
        server_accent: accents.of_server(),
        accent: accents.own,
        ..OnThisXbox::default()
    })
}

#[cfg(test)]
mod tests {
    use bale_core::app_storage::memory;
    use bale_core::app_storage::profile::Remembered;
    use bale_core::viewer_settings::AskMode;

    use super::*;
    use crate::test_visit::saved::account;

    const SERVER: &str = "https://first.example";

    fn keeper(address: &str, profile: Option<&str>, account: Option<&SavedAccount>) -> Keeper {
        let session = ApiSession::of_viewer(address.into(), Vec::new());
        let sign_in = session.sign_in().unwrap();
        sign_in.use_profile(profile.map(str::to_owned), None);
        Keeper::with_account(&session, account)
    }

    fn accents(keeper: &Keeper, stores: &Stores) -> Accents {
        Accents::of(Some(keeper), stores, &ServerAccents::default()).unwrap()
    }

    #[test]
    fn an_accent_is_the_profiles_of_one_account() {
        let stores = memory::open();
        let (sam, robin) = (account("sam", "first", 1), account("robin", "first", 2));
        let of = |profile, account| keeper(SERVER, profile, account);
        let one = of(Some("one"), Some(&sam));
        one.keep_accent(&stores, Some("#abc")).unwrap();
        // It is stored in one form, however it was written.
        assert_eq!(accents(&one, &stores).own.as_deref(), Some("#AABBCC"));
        assert_eq!(accents(&one, &stores).shown(), "#AABBCC");
        for other in [
            of(Some("two"), Some(&sam)),
            of(Some("one"), Some(&robin)),
            of(Some("one"), None),
            of(None, Some(&sam)),
        ] {
            assert_eq!(accents(&other, &stores), Accents::default());
        }
        // An account that was taken over from an older version has what that kept by the profile alone.
        let mut adopted = sam.clone();
        adopted.adopts_legacy_data = true;
        let unsaved = of(Some("one"), None);
        unsaved.keep_accent(&stores, Some("#010203")).unwrap();
        let adopted = of(Some("one"), Some(&adopted));
        assert_eq!(accents(&adopted, &stores).own.as_deref(), Some("#010203"));
    }

    #[test]
    fn the_servers_accent_counts_again_without_a_colour_of_ones_own() {
        let stores = memory::open();
        server::keep_accent(&stores, SERVER, Some("#102030")).unwrap();
        let one = keeper(SERVER, Some("one"), None);
        for none in [None, Some("no colour")] {
            one.keep_accent(&stores, Some("#abcdef")).unwrap();
            let own = accents(&one, &stores);
            assert_eq!(
                (own.shown(), own.of_server()),
                ("#ABCDEF".into(), "#102030".into())
            );
            one.keep_accent(&stores, none).unwrap();
            let own = accents(&one, &stores);
            assert_eq!((own.own.clone(), own.shown()), (None, "#102030".into()));
        }
    }

    #[test]
    fn nobody_has_bales_accent_and_keeps_none() {
        let stores = memory::open();
        let none = Accents::of(None, &stores, &ServerAccents::default()).unwrap();
        assert_eq!(
            (none.shown(), none.of_server()),
            ("#E3B54B".into(), "#E3B54B".into())
        );
        let nobody = keeper(SERVER, None, None);
        nobody.keep_accent(&stores, Some("#abcdef")).unwrap();
        assert!(!nobody.keep_audiobooks(&stores, true).unwrap());
        assert!(!nobody.shows_audiobooks(&stores).unwrap());
        assert_eq!(accents(&nobody, &stores).own, None);
    }

    #[test]
    fn a_servers_accent_is_read_once() {
        let stores = memory::open();
        let servers = ServerAccents::default();
        let read = |address: &str| {
            let keeper = keeper(address, None, None);
            Accents::of(Some(&keeper), &stores, &servers)
                .unwrap()
                .server
        };
        assert_eq!(read(SERVER), None);
        server::keep_accent(&stores, SERVER, Some("#102030")).unwrap();
        assert_eq!(read(SERVER), None);
        server::keep_accent(&stores, "https://second.example", Some("#102030")).unwrap();
        assert_eq!(read("https://second.example").as_deref(), Some("#102030"));
    }

    #[test]
    fn a_librarys_choices_are_kept_by_the_names_that_dotnet_gave_them() {
        let stores = memory::open();
        let sam = account("sam", "first", 1);
        let keeper = keeper(SERVER, Some("one"), Some(&sam));
        let library = keeper.library("films", Some("movie"));
        library.keep_filter(&stores, "{}").unwrap();
        let same = LibraryBrowse::of(
            "https://first.example/",
            Some(&sam.profile_scope("one")),
            "films",
            Some("movie"),
        );
        assert_eq!(same.filter(&stores).unwrap().as_deref(), Some("{}"));
        let other = keeper.library("films", None);
        assert_eq!(other.filter(&stores).unwrap(), None);
    }

    #[test]
    fn a_new_page_starts_with_what_was_kept() {
        let stores = memory::open();
        let keeper = keeper(SERVER, Some("one"), None);
        let languages = || vec!["de-DE".to_owned(), "de".to_owned()];
        let start = |needs: &Needs| facts(needs, &keeper, &stores, languages).unwrap();
        let films = Needs::Library {
            library_id: "films".into(),
            media_type: Some("movie".into()),
        };
        let fresh = Facts {
            preserve: true,
            ..Facts::default()
        };
        assert_eq!(start(&films), fresh);
        let library = keeper.library("films", Some("movie"));
        library.keep_filter(&stores, "{}").unwrap();
        assert_eq!(start(&films).filter.as_deref(), Some("{}"));
        library.set_kept(&stores, false).unwrap();
        assert_eq!(start(&films), Facts::default());

        device::set_calendar_filter(&stores, Some("all")).unwrap();
        let calendar = Facts {
            filter: Some("all".into()),
            languages: languages(),
            ..Facts::default()
        };
        assert_eq!(start(&Needs::Calendar), calendar);
    }

    #[test]
    fn the_servers_settings_are_remembered_for_a_profile() {
        let key = |address, profile| keeper(address, profile, None).settings_key();
        assert_eq!(
            key(SERVER, Some("one")).as_deref(),
            Some("https://first.example/\none")
        );
        assert_eq!(
            key("https://first.example/a b", Some("one")).as_deref(),
            Some("https://first.example/a%20b\none")
        );
        assert_eq!((key(SERVER, None), key(SERVER, Some(""))), (None, None));
    }

    #[test]
    fn a_page_gets_the_known_settings_of_its_viewer() {
        let stores = memory::open();
        let session = ApiSession::of_viewer(SERVER.into(), Vec::new());
        let sign_in = session.sign_in().unwrap();
        sign_in.use_profile(Some("one".into()), None);
        let keeper = Keeper::with_account(&session, None);
        let key = keeper.settings_key();
        Remembered::TitleArt
            .keep(&stores, key.as_deref().unwrap(), "False")
            .unwrap();
        let whose = keeper.whose(key.as_deref());
        assert_eq!(whose.viewer, sign_in.known().viewer.number());
        let known = session.memory.artwork.known(&stores, whose);
        assert_eq!(known.title_art, Some(false));
    }

    #[test]
    fn audiobooks_are_kept_where_the_menu_looks_for_them() {
        let stores = memory::open();
        let sam = account("sam", "first", 1);
        let keeper = keeper(SERVER, Some("one"), Some(&sam));
        assert!(keeper.keep_audiobooks(&stores, true).unwrap());
        assert!(keeper.shows_audiobooks(&stores).unwrap());
        assert!(super::super::kept_audiobooks(
            &stores,
            SERVER,
            Some(&sam),
            "one"
        ));
    }

    #[test]
    fn settings_shows_what_is_kept() {
        let stores = memory::open();
        let accents = |own: Option<&str>| Accents {
            own: own.map(str::to_owned),
            server: Some("#80c0ff".into()),
        };
        let keeper = keeper(SERVER, Some("one"), None);
        let fresh = on_this_xbox(&keeper, accents(None), &stores).unwrap();
        assert!(!fresh.opens_last_profile && !fresh.uses_xbox_captions);
        assert_eq!(fresh.buffering_quality_mode, None);
        assert_eq!((fresh.sdr_white_nits, fresh.accent), (100, None));
        assert_eq!(fresh.server_accent, "#80C0FF");
        device::set_opens_last_profile(&stores, true).unwrap();
        device::set_sdr_white_nits(&stores, 150).unwrap();
        keeper.keep_uses_xbox_captions(&stores, true).unwrap();
        keeper
            .remember_buffering_mode(&stores, AskMode::Ask)
            .unwrap();
        let changed = on_this_xbox(&keeper, accents(Some("#e5a00d")), &stores).unwrap();
        assert!(changed.opens_last_profile && changed.uses_xbox_captions);
        assert_eq!(changed.buffering_quality_mode, Some(AskMode::Ask));
        assert_eq!(changed.sdr_white_nits, 150);
        assert_eq!(changed.accent.as_deref(), Some("#e5a00d"));
    }
}
