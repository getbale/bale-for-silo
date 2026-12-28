use std::cell::RefCell;

use bale_core::app_storage::{Settings, Value, memory};
use bale_core::artwork_settings::EpisodeImages;
use serde_json::json;

use super::*;
use crate::grid_page::source::Source;

const REFUSED: StoreError = StoreError(0x8000_4005_u32 as i32);

/// Reads what was stored before, and takes nothing more.
struct Full(Box<dyn Settings>);

impl Settings for Full {
    fn read(&self, name: &str) -> Result<Option<Value>, StoreError> {
        self.0.read(name)
    }
    fn all(&self) -> Result<Vec<(String, Value)>, StoreError> {
        self.0.all()
    }
    fn write(&self, _: &str, _: Value) -> Result<(), StoreError> {
        Err(REFUSED)
    }
    fn remove(&self, _: &str) -> Result<(), StoreError> {
        Err(REFUSED)
    }
}

fn fills_up(stores: Stores) -> Stores {
    Stores {
        settings: Box::new(Full(stores.settings)),
        ..stores
    }
}

fn session(profile: &str) -> ApiSession {
    let session = ApiSession::of_viewer("https://first.example".into(), Vec::new());
    let sign_in = session.sign_in().unwrap();
    sign_in.use_profile(Some(profile.to_owned()), None);
    session
}

fn library() -> Target {
    Target::Grid {
        source: Source::Library {
            library_id: "films".into(),
            media_type: None,
            title: "Films".into(),
        },
        keeps_choices: true,
    }
}

fn filter(sort: &str) -> Filter {
    let facets = json!({ "genre": ["Drama"] });
    let filter = json!({ "sort": sort, "descending": true, "matchAll": false, "facets": facets });
    serde_json::from_value(filter).unwrap()
}

/// What came of a request, and the lines in the log.
fn does_as(
    page: &KeptForPage,
    request: &Request,
    (stores, session, is_current): (&Stores, Option<&ApiSession>, bool),
) -> (Done, Vec<String>) {
    let lines = RefCell::<Vec<String>>::default();
    let done = page.does(
        request,
        &Around {
            stores,
            session,
            servers: &ServerAccents::default(),
            is_current,
            short_day: &|time| time.get(..10).map(str::to_owned),
            log: &|line| lines.borrow_mut().push(line),
        },
    );
    (done, lines.into_inner())
}

fn setting(setting: Setting, value: &str) -> Request {
    Request::SaveSetting {
        setting,
        value: Some(value.to_owned()),
    }
}

fn kept(setting: Setting, is_kept: bool, value: Option<&str>) -> Told {
    Told::SettingKept {
        setting,
        is_kept,
        value: value.map(str::to_owned),
    }
}

#[test]
fn a_librarys_choices_are_kept_until_the_viewer_turns_it_off() {
    let (stores, session) = (memory::open(), session("one"));
    let page = KeptForPage::of(&library(), Some(&session));
    let shown = || page.library.as_ref().unwrap().filter(&stores).unwrap();
    let does = |request| does_as(&page, &request, (&stores, Some(&session), false));
    let filter = |sort| filter(sort);
    assert_eq!(
        does(Request::SaveFilter {
            filter: filter("title")
        }),
        (Ok(Next::Nothing), vec![])
    );
    // The page's JSON as it has always been stored.
    let text =
        r#"{"sort":"title","descending":true,"matchAll":false,"facets":{"genre":["Drama"]}}"#;
    assert_eq!(shown().as_deref(), Some(text));
    _ = does(Request::Preserve {
        on: false,
        filter: filter("year"),
    });
    assert_eq!(shown(), None);
    _ = does(Request::Preserve {
        on: true,
        filter: filter("year"),
    });
    assert!(shown().unwrap().contains("year"));
}

#[test]
fn a_page_without_a_library_keeps_no_choices() {
    let (stores, session) = (memory::open(), session("one"));
    let page = KeptForPage::of(&Target::Search, Some(&session));
    let request = Request::SaveFilter {
        filter: filter("title"),
    };
    let done = does_as(&page, &request, (&stores, Some(&session), true));
    assert_eq!(done, (Ok(Next::Nothing), vec![]));
    assert!(stores.settings.all().unwrap().is_empty());
}

#[test]
fn a_full_store_doesnt_keep_the_viewer_from_browsing() {
    let (stores, session) = (fills_up(memory::open()), session("one"));
    let page = KeptForPage::of(&library(), Some(&session));
    let around = (&stores, Some(&session), true);
    let save = Request::SaveFilter {
        filter: filter("title"),
    };
    let line = "Save library browse preferences: 0x80004005".to_owned();
    assert_eq!(
        does_as(&page, &save, around),
        (Ok(Next::Nothing), vec![line])
    );
    // Whether they are kept at all isn't known then.
    let preserve = Request::Preserve {
        on: true,
        filter: filter("title"),
    };
    assert_eq!(does_as(&page, &preserve, around), (Err(REFUSED), vec![]));
}

#[test]
fn the_calendars_view_is_this_xboxs() {
    let stores = memory::open();
    let page = KeptForPage::of(&Target::Calendar, None);
    let request = setting(Setting::CalendarFilter, "all");
    let done = does_as(&page, &request, (&stores, None, false));
    assert_eq!(done, (Ok(Next::Nothing), vec![]));
    assert_eq!(
        device::calendar_filter(&stores).unwrap().as_deref(),
        Some("all")
    );
    let full = fills_up(memory::open());
    assert_eq!(
        does_as(&page, &request, (&full, None, false)).0,
        Err(REFUSED)
    );
}

#[test]
fn a_day_is_told_as_it_was_asked() {
    let page = KeptForPage::default();
    for (time, day) in [("2026-12-28T10:00:00Z", Some("2026-12-28")), ("soon", None)] {
        let request = Request::Day { time: time.into() };
        let (done, _) = does_as(&page, &request, (&memory::open(), None, false));
        let day = day.map(str::to_owned);
        let told = Told::Day {
            time: time.into(),
            day,
        };
        assert_eq!(done, Ok(Next::Tell(told)));
    }
}

#[test]
fn what_was_read_for_cards_counts_for_the_viewer_who_read_it() {
    let (stores, session) = (memory::open(), session("one"));
    let page = KeptForPage::of(&Target::Home, Some(&session));
    let read = ArtworkSettings {
        title_art: Some(false),
        episode_images: EpisodeImages::Show,
    };
    assert_eq!(
        page.artwork(&session, &stores),
        Some(ArtworkSettings::default())
    );
    let request = Request::KeepArtwork { artwork: read };
    let sign_in = session.sign_in().unwrap();
    sign_in.use_profile(Some("two".to_owned()), None);
    _ = does_as(&page, &request, (&stores, Some(&session), false));
    let other = KeptForPage::of(&Target::Home, Some(&session));
    assert_eq!(
        other.artwork(&session, &stores),
        Some(ArtworkSettings::default())
    );
    _ = does_as(&other, &request, (&stores, Some(&session), false));
    assert_eq!(other.artwork(&session, &stores), Some(read));
    // A new login has it from this Xbox.
    let full = fills_up(stores);
    let later = self::session("two");
    let page = KeptForPage::of(&Target::Home, Some(&later));
    assert_eq!(page.artwork(&later, &full), Some(read));
    let read = ArtworkSettings {
        title_art: Some(true),
        ..read
    };
    let request = Request::KeepArtwork { artwork: read };
    let (_, lines) = does_as(&page, &request, (&full, Some(&later), false));
    assert_eq!(lines, ["settings memory: write 0x80004005"]);
    assert_eq!(page.artwork(&later, &full), Some(read));
}

#[test]
fn settings_says_what_counts_now() {
    let (stores, session) = (memory::open(), session("one"));
    let page = KeptForPage::of(&Target::Settings, Some(&session));
    let does = |name, value| {
        does_as(
            &page,
            &setting(name, value),
            (&stores, Some(&session), true),
        )
        .0
    };
    let tells = |setting, value| Ok(Next::Tell(kept(setting, true, Some(value))));
    for (name, value, expected) in [
        (Setting::OpensLastProfile, "true", "true"),
        (Setting::Audiobooks, "true", "true"),
        (Setting::Audiobooks, "false", "false"),
        (Setting::SdrWhiteNits, "200", "200"),
        (Setting::SdrWhiteNits, "201", "100"),
    ] {
        assert_eq!(does(name, value), tells(name, expected));
    }
    // Who turned it on needs no offer any more.
    assert!(device::remember_offer_answered(&stores).unwrap());
    let accent = |value| Ok(Next::Recolour(kept(Setting::Accent, true, value)));
    assert_eq!(does(Setting::Accent, "#abc"), accent(Some("#AABBCC")));
    assert_eq!(does(Setting::Accent, "none"), accent(None));
    // The console's.
    assert_eq!(does(Setting::HardwareDecoding, "on"), Ok(Next::NotMine));
}

#[test]
fn settings_keeps_what_the_player_goes_by() {
    let (stores, session) = (memory::open(), session("one"));
    let page = KeptForPage::of(&Target::Settings, Some(&session));
    let keeper = Keeper::of(&session);
    let does = |name, value, stores: &Stores, is_current| {
        let around = (stores, Some(&session), is_current);
        does_as(&page, &setting(name, value), around)
    };
    // The server has the mode: there is nothing to tell.
    let mode = Setting::BufferingQualityMode;
    for (value, is_current, remembered) in [
        ("never", false, None),
        ("ask", true, Some(AskMode::Ask)),
        ("sometimes", true, Some(AskMode::Ask)),
    ] {
        let done = does(mode, value, &stores, is_current);
        assert_eq!(done, (Ok(Next::Nothing), vec![]));
        assert_eq!(keeper.remembered_buffering_mode(&stores), remembered);
    }
    let captions = Setting::UsesXboxCaptions;
    let matches = |is_on, is_kept, value| Next::MatchCaptions {
        is_on,
        told: kept(captions, is_kept, Some(value)),
    };
    for (value, expected) in [
        ("true", matches(true, true, "true")),
        ("false", matches(false, true, "false")),
        ("true", matches(true, true, "true")),
    ] {
        let done = does(captions, value, &stores, true);
        assert_eq!(done, (Ok(expected), vec![]));
        assert_eq!(keeper.uses_xbox_captions(&stores), value == "true");
    }
    // A store that refuses leaves what counted, which the page then shows.
    let full = fills_up(stores);
    let line = "Settings: keep uses_xbox_captions: 0x80004005".to_owned();
    let done = does(captions, "false", &full, true);
    assert_eq!(done, (Ok(matches(true, false, "true")), vec![line]));
    let line = "Settings: remember buffering_quality_mode: 0x80004005".to_owned();
    let done = does(mode, "never", &full, true);
    assert_eq!(done, (Ok(Next::Nothing), vec![line]));
}

#[test]
fn a_setting_that_cant_be_kept_is_told_so() {
    let (stores, session) = (memory::open(), session("one"));
    device::set_sdr_white_nits(&stores, 200).unwrap();
    Keeper::of(&session)
        .keep_accent(&stores, Some("#010203"))
        .unwrap();
    let stores = fills_up(stores);
    let page = KeptForPage::of(&Target::Settings, Some(&session));
    for (name, value, now, line) in [
        (
            Setting::OpensLastProfile,
            "true",
            "false",
            "Settings: keep opens_last_profile",
        ),
        (Setting::Audiobooks, "true", "false", "Save Show Audiobooks"),
        (
            Setting::SdrWhiteNits,
            "300",
            "200",
            "Settings: keep sdr_white_nits",
        ),
        (
            Setting::Accent,
            "#ffffff",
            "#010203",
            "Settings: keep accent",
        ),
    ] {
        let done = does_as(
            &page,
            &setting(name, value),
            (&stores, Some(&session), true),
        );
        let expected = Next::Tell(kept(name, false, Some(now)));
        assert_eq!(done, (Ok(expected), vec![format!("{line}: 0x80004005")]));
    }
}

#[test]
fn only_settings_keeps_for_whoever_is_here() {
    let (stores, session) = (memory::open(), session("one"));
    let request = setting(Setting::Accent, "#abcdef");
    let settings = KeptForPage::of(&Target::Settings, Some(&session));
    let search = KeptForPage::of(&Target::Search, Some(&session));
    for (page, session, is_current) in [
        (&settings, Some(&session), false),
        (&settings, None, true),
        (&search, Some(&session), true),
    ] {
        let done = does_as(page, &request, (&stores, session, is_current));
        assert_eq!(done, (Ok(Next::Nothing), vec![]));
    }
    assert!(stores.settings.all().unwrap().is_empty());
}
