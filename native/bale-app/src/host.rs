//! What the host and the pages tell each other, as JSON. One vocabulary for all pages: each uses its part of it.

mod on_this_xbox;

use bale_core::artwork_settings::ArtworkSettings;
use bale_core::calendar_calls::Offsets;
use bale_core::calendar_calls::clock::Region;
use bale_core::card_overlay::CardOverlayPreferencesData;
use bale_core::catalog::edits::{Flags, Restore};
use bale_core::catalog::landing::Av1Title;
use bale_core::catalog::wire::Date;
use bale_core::grid_calls::Filter;
use serde::{Deserialize, Serialize};

pub use self::on_this_xbox::{
    CaptionFont, CaptionStyle, Connection, DecodingMode, OnThisXbox, SpeedNotice,
};
use crate::card_menu::CardAction;
use crate::grid_page::source::Source;
use crate::number::Grouping;
use crate::{
    calendar_page, grid_page, landing_page, person_page, request_title_page, requests_page,
};

/// Which page to make, and what it starts with.
#[derive(Debug, Deserialize)]
#[serde(tag = "page", rename_all = "snake_case")]
pub enum Start {
    Grid(grid_page::Start),
    Person(person_page::Start),
    Search,
    Calendar(calendar_page::Start),
    Landing(landing_page::Feed),
    Requests(requests_page::Start),
    RequestTitle(request_title_page::Start),
    Settings,
    HomeSections,
}

/// How a page goes on screen.
#[derive(Clone, Debug, Deserialize)]
pub struct Attach {
    /// False: the page belongs to a viewer who has left, and shows nothing.
    pub current: bool,
    #[serde(flatten)]
    pub look: Look,
    #[serde(default)]
    pub thousands: Grouping,
    /// The day it is where the viewer is.
    pub today: Date,
    /// Settings › General › Show Audiobooks.
    pub audiobooks: bool,
    /// For a page that shows times.
    pub local_time: Option<LocalTime>,
    /// What the app knows of the settings a card's art follows; for a page that reads art itself.
    pub artwork: Option<ArtworkSettings>,
    /// For Settings.
    pub on_this_xbox: Option<OnThisXbox>,
}

/// How the time is told where the viewer is.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct LocalTime {
    /// The time zone's IANA name, for the server.
    pub zone: String,
    /// The zone's offsets from UTC, for every day the Calendar has.
    pub offsets: Offsets,
    pub clock: Region,
}

/// What is drawn and offered besides the server's answers. It can change while the page is open.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct Look {
    /// The profile's card badges; None: not known yet.
    pub badges: Option<CardOverlayPreferencesData>,
    /// The rating sources the server shows, which are the ones to sort by.
    #[serde(default)]
    pub ratings: Vec<String>,
    /// The ink of accent text, as ARGB: of the viewer's accent, or the system's text in high contrast.
    #[serde(default)]
    pub accent_text: u32,
}

/// What happened at the host while the page is on screen.
#[derive(Debug, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum Told {
    Look(Box<Look>),
    /// A row of the menu was chosen.
    MenuChosen {
        row: usize,
    },
    MenuBack,
    /// Left in a menu whose title leads back, or that closes with it.
    MenuLeft,
    /// The menu can't be shown.
    MenuFailed,
    /// The card menu set a title's flags, before the server has answered.
    Flags(Flags),
    /// The server refused the last flags of a title.
    Restore(Restore),
    /// The text of the page's field is this now.
    Query {
        text: String,
    },
    /// The page's field got focus.
    Field,
    /// The page was picked again in the shell while it is on screen, and gets focus with it.
    Reenter {
        /// For You's saved list stands in for another one.
        #[serde(default)]
        fallback: bool,
    },
    /// The viewer comes down to the page from the shell's bar.
    Entered,
    /// Focus is to be where it was on the page, as after a page that lay over it. Only for a page that says itself where
    /// focus goes ([`Request::FocusPage`]).
    RestoreFocus,
    /// The page can't draw over the shell ([`Request::OverShell`]).
    OverShellFailed,
    /// The answers to [`Request::Question`]. The page has focus again by then.
    Confirmed,
    /// Not confirmed, or left with Back.
    Dismissed,
    /// The menu that [`Page::card_menu`](crate::page::Page::card_menu) gave is open.
    CardMenuOpened,
    /// One of its rows was chosen. The menu is closed by then.
    CardChosen {
        action: CardAction,
    },
    /// Retry of [`Request::Warning`]. The page has focus again by then.
    WarningRetry,
    /// The answer to [`Request::Day`]; None: `time` can't be read.
    Day {
        time: String,
        day: Option<String>,
    },
    /// The answer to [`Request::SaveSetting`] for a setting whose page says so when it can't be kept.
    SettingKept {
        setting: Setting,
        is_kept: bool,
        /// What this Xbox has now, kept or not.
        value: Option<String>,
    },
    /// The console's caption settings were read again; None: they can't be read.
    CaptionStyle {
        style: Option<CaptionStyle>,
    },
    /// The answer to [`Request::ReadAccount`]; None: the server has no name for it.
    Account {
        username: Option<String>,
    },
    /// Something is new about the connection, or it was read again ([`Request::ReadConnection`]).
    Connection(Box<Connection>),
    /// [`Request::TestSpeed`] is over. None: its result is part of [`Told::Connection`].
    SpeedTested {
        notice: Option<SpeedNotice>,
    },
    /// [`Request::ResetLearnedLimit`] is over.
    LearnedLimitReset {
        is_done: bool,
    },
}

/// What the host does for a page.
#[derive(Debug, PartialEq, Serialize)]
#[serde(tag = "request", rename_all = "snake_case")]
pub enum Request {
    /// The page's name for a screen reader.
    Page { title: String },
    /// Open a title's page.
    Title {
        content_id: String,
        /// Its type, by which the page is laid out while it loads; None: not known.
        kind: Option<String>,
        /// The library it opens in.
        library: Option<String>,
    },
    /// Open a series' page on this episode.
    Episode {
        series_id: String,
        season: i64,
        episode_id: String,
    },
    /// Open a person's page.
    Person { person_id: String },
    /// Open the page of a title that can be requested.
    RequestTitle {
        #[serde(rename = "type")]
        media_type: String,
        tmdb_id: i64,
    },
    /// Open a grid page.
    Grid { source: Source },
    /// Show a menu, or another one in its place.
    ShowMenu(Menu),
    /// The open menu's rows have changed; focus stays.
    UpdateMenu { rows: Vec<MenuRow> },
    /// Hide the menu and take focus back.
    CloseMenu,
    /// Keep a choice of the viewer's on this Xbox; None: go back to what counts without one.
    SaveSetting {
        setting: Setting,
        value: Option<String>,
    },
    /// Remember what was read of the settings a card's art follows.
    KeepArtwork { artwork: ArtworkSettings },
    /// Keep the library's choices.
    SaveFilter { filter: Filter },
    /// Keep the library's choices from now on, or forget them.
    Preserve { on: bool, filter: Filter },
    /// The cards' names for a screen reader.
    Names { names: Vec<String>, append: bool },
    /// What has focus: a card, or something else by its name.
    Focused { index: Option<usize>, name: String },
    /// What is in the page's field, and its hint while it is empty.
    Field { text: String, placeholder: String },
    /// Focus on the field. That alone doesn't open the keyboard.
    FocusField,
    /// Focus on what the page draws, wherever it is now.
    FocusPage,
    /// The page draws over the shell from now on, or doesn't any more. Meanwhile it has every key, and nothing else can
    /// take the focus.
    OverShell { shown: bool },
    /// Show a long text over the page. The host closes it on Back, and focus comes back.
    Reader {
        title: String,
        facts: Option<String>,
        tagline: Option<String>,
        text: String,
    },
    /// Another text in the reader's place, if it is still open.
    UpdateReader {
        title: String,
        facts: Option<String>,
        tagline: Option<String>,
        text: String,
    },
    /// Say near the card menu's place that a change failed.
    MenuStatus { text: &'static str },
    /// Play a title without its page, where it was left. The host says so when it can't.
    Play {
        content_id: String,
        /// The library it opens in.
        library: Option<String>,
    },
    /// A line under the page with a button, Retry ([`Told::WarningRetry`]); None: hide it. `can_reach`: Down on the page
    /// goes to it.
    Warning {
        text: Option<String>,
        can_reach: bool,
    },
    /// For You has nothing to recommend: the viewer's Watchlist can take its place.
    OfferWatchlist,
    /// Say something that needs no answer.
    Toast { text: String, kind: ToastKind },
    /// Ask before something that can't be undone. The host closes the question on an answer, gives focus back, and tells
    /// [`Told::Confirmed`] or [`Told::Dismissed`].
    Question {
        title: String,
        text: String,
        /// The button that does it.
        confirm: &'static str,
        /// The button that doesn't, as Back.
        other: &'static str,
        /// The button that comes first and has focus.
        first: Button,
    },
    /// Nothing on the page takes focus: what is above it does, as after Up from its top.
    FocusAbove,
    /// Home shows its rows. Once no button was pressed for this long since then, the host prepares what films will need of
    /// the graphics card. `av1`: the first AV1 title, if there is one. A later request takes the place of this one.
    PrepareAtRest {
        after_ms: u64,
        av1: Option<Av1Title>,
    },
    /// Answer with [`Told::Day`]: the day of a moment, as the viewer's language and time zone have it.
    Day { time: String },
    /// Open Settings' page of accounts and servers.
    Accounts,
    /// Choose another profile.
    SwitchProfile,
    /// Open Customize Home.
    HomeSections,
    /// Go back to the page before this one.
    Leave,
    /// Ask whether to sign out, and do it. Focus comes back when the viewer doesn't.
    SignOut,
    /// Show an address, and the same as a code for a phone. Focus comes back when it closes.
    Link {
        title: &'static str,
        text: &'static str,
        address: &'static str,
        /// The code's name.
        code: &'static str,
    },
    /// Read the account from the server and keep its name: [`Told::Account`].
    ReadAccount,
    /// Read what the server knows of the connection: [`Told::Connection`].
    ReadConnection,
    /// Measure the connection's speed: [`Told::SpeedTested`].
    TestSpeed,
    /// Make the server forget the speed it learned: [`Told::LearnedLimitReset`].
    ResetLearnedLimit,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ToastKind {
    Info,
    /// Something the viewer asked for is done.
    Done,
}

/// Of a [`Request::Question`].
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Button {
    Confirm,
    Other,
}

/// What [`Request::SaveSetting`] keeps.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Setting {
    CalendarFilter,
    /// What the server gave last, for a start before the next read.
    BufferingQualityMode,
    /// `true` or `false`, like the next two.
    OpensLastProfile,
    Audiobooks,
    UsesXboxCaptions,
    HardwareDecoding,
    SdrWhiteNits,
    Accent,
}

/// A menu as the host shows it.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Menu {
    pub title: Option<&'static str>,
    pub rows: Vec<MenuRow>,
    /// The row that takes focus.
    pub focus: usize,
    /// It was reached from another menu: its title leads back.
    pub drill_in: bool,
    /// Left closes it ([`Told::MenuLeft`]).
    pub closes_on_left: bool,
    /// The button it opens from: left, top, width and height in epx on the page. Such a menu lies over the whole screen,
    /// the shell's bar too. None: under the title line's pills.
    pub anchor: Option<[f32; 4]>,
    /// Customize Home's: beside its rows, from this height in epx on the page, and as low as the list allows.
    pub beside_rows: Option<f32>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct MenuRow {
    pub title: String,
    /// A line under the title.
    pub detail: Option<String>,
    pub value: Option<String>,
    pub selected: bool,
    /// There is nothing for it to do.
    pub muted: bool,
    /// It names the rows after it, and takes no focus.
    pub heading: bool,
    /// It deletes something.
    pub destructive: bool,
    /// It opens another menu.
    pub drill_in: bool,
}

#[cfg(test)]
mod tests {
    use bale_core::artwork_settings::EpisodeImages;
    use bale_core::connection_settings::{
        ConnectionSpeedNoticeKind, ConnectionStateInput, LearnedLimitInput, PlaybackSampleInput,
        ProbeInput,
    };
    use bale_core::viewer_settings::AskMode;
    use serde_json::Value;

    use super::*;

    /// The .NET tests hold the host to the same samples (AppPageTests).
    #[test]
    fn what_the_host_says_is_understood() {
        #[derive(Deserialize)]
        struct Samples {
            attach: Attach,
            starts: Vec<Start>,
            told: Vec<Value>,
        }
        let samples = include_str!("../tests/data/host.json");
        let Samples {
            attach,
            starts,
            told,
        } = serde_json::from_str(samples).unwrap();

        assert!(attach.current && attach.look.badges.is_none());
        assert_eq!(attach.look.ratings, ["imdb", "rt_critic"]);
        assert_eq!(attach.thousands.count(12_345_678), "1,23,45,678");
        assert_eq!(
            attach.today,
            serde_json::from_str("\"2026-12-26\"").unwrap()
        );
        assert!(attach.audiobooks);
        assert_eq!(attach.look.accent_text, 0xFF80_C0FF);
        let artwork = attach.artwork.unwrap();
        assert_eq!(artwork.title_art, Some(false));
        assert_eq!(artwork.episode_images, EpisodeImages::HideUnwatched);
        let time = attach.local_time.unwrap();
        assert_eq!(time.zone, "Europe/Berlin");
        let offsets = serde_json::from_str("[[-2209161600,53],[1711846800,120]]");
        assert_eq!(time.offsets, offsets.unwrap());
        let clock = [
            time.clock.pattern,
            time.clock.separator,
            time.clock.am,
            time.clock.pm,
        ];
        assert_eq!(clock, ["h:mm tt", ":", "AM", "PM"]);

        let xbox = attach.on_this_xbox.unwrap();
        assert_eq!(xbox.server_name, "Cinema");
        assert_eq!(xbox.server_address, "http://cinema.example/");
        assert_eq!(xbox.app_version, "0.2.1");
        let names = [xbox.profile_name, xbox.username, xbox.saved_username];
        assert_eq!(
            names,
            [Some("Bale Test".into()), None, Some("viewer".into())]
        );
        assert!(xbox.opens_last_profile && xbox.uses_xbox_captions);
        assert_eq!(xbox.hardware_decoding, DecodingMode::Above1080p);
        assert_eq!(xbox.sdr_white_nits, 150);
        let captions = CaptionStyle {
            font_color: Some("#ffff00".into()),
            font_opacity: Some(75),
            font_scale: Some(1.5),
            font: Some(CaptionFont::Serif),
            has_outline: true,
            ..CaptionStyle::default()
        };
        assert_eq!(xbox.xbox_captions, Some(captions));
        assert_eq!(xbox.buffering_quality_mode, Some(AskMode::Ask));
        assert_eq!(xbox.accent.as_deref(), Some("#e5a00d"));
        assert_eq!(xbox.server_accent, "#80c0ff");
        let connection = Connection {
            offered: true,
            is_testing: true,
            ..Connection::default()
        };
        assert_eq!(xbox.connection, connection);

        let [
            Start::Grid(library),
            Start::Grid(history),
            Start::Person(person),
            Start::Search,
            Start::Calendar(calendar),
            Start::Landing(home),
            Start::Landing(landing_page::Feed::Home { profile: None }),
            Start::Landing(recommended),
            Start::Landing(landing_page::Feed::ForYou),
            Start::Requests(requests),
            Start::RequestTitle(title),
            Start::Settings,
            Start::HomeSections,
        ] = &starts[..]
        else {
            panic!("other pages");
        };
        assert_eq!(
            (library.viewer.as_str(), library.preserve),
            ("profile", true)
        );
        assert_eq!(library.filter.as_deref(), Some(r#"{"sort":"title"}"#));
        assert_eq!((history.viewer.as_str(), history.preserve), ("", false));
        assert_eq!(history.filter, None);
        assert_eq!(person.person_id, "9");
        assert_eq!(calendar.filter.as_deref(), Some("trending"));
        assert_eq!(calendar.languages, ["zh-Hant-TW", "zh-Hant", "zh"]);
        let profile = Some("profile".into());
        assert_eq!(*home, landing_page::Feed::Home { profile });
        let library = landing_page::Feed::Library {
            library_id: "7".into(),
            media_scope: Some("movie".into()),
            title: "Movies".into(),
        };
        assert_eq!(*recommended, library);
        assert_eq!((requests.viewer, requests.is_sample), (3, false));
        assert_eq!(
            (title.viewer, title.media_type.as_str(), title.tmdb_id),
            (3, "movie", 7)
        );

        let told = told.into_iter().map(serde_json::from_value);
        let [
            Ok(Told::Flags(flags)),
            Ok(Told::Restore(restore)),
            Ok(Told::MenuBack),
            Ok(Told::MenuLeft),
            Ok(Told::Query { text }),
            Ok(Told::Field),
            Ok(Told::Reenter { fallback: true }),
            Ok(Told::Reenter { fallback: false }),
            Ok(Told::Entered),
            Ok(Told::RestoreFocus),
            Ok(Told::OverShellFailed),
            Ok(Told::Confirmed),
            Ok(Told::Dismissed),
            Ok(Told::CardMenuOpened),
            Ok(Told::CardChosen {
                action: CardAction::RemoveFromHome,
            }),
            Ok(Told::WarningRetry),
            Ok(Told::Day {
                time,
                day: Some(day),
            }),
            Ok(Told::Day { day: None, .. }),
            Ok(Told::SettingKept {
                setting: Setting::UsesXboxCaptions,
                is_kept: false,
                value: Some(kept),
            }),
            Ok(Told::SettingKept {
                setting: Setting::Accent,
                is_kept: true,
                value: None,
            }),
            Ok(Told::CaptionStyle { style: Some(style) }),
            Ok(Told::CaptionStyle { style: None }),
            Ok(Told::Account {
                username: Some(username),
            }),
            Ok(Told::Connection(connection)),
            Ok(Told::SpeedTested {
                notice: Some(notice),
            }),
            Ok(Told::SpeedTested { notice: None }),
            Ok(Told::LearnedLimitReset { is_done: true }),
        ] = &told.collect::<Vec<_>>()[..]
        else {
            panic!("other events");
        };
        assert_eq!(flags.content_id, "title");
        assert!(flags.in_watchlist && !flags.favorite && flags.played && !flags.clear_progress);
        assert_eq!(restore.content_id, "title");
        assert_eq!(text, "a film ");
        assert_eq!(
            (time.as_str(), day.as_str()),
            ("2026-11-02T03:00:00Z", "Nov 2")
        );
        assert_eq!((kept.as_str(), username.as_str()), ("true", "viewer"));
        let captions = CaptionStyle {
            background_color: Some("#000000".into()),
            background_opacity: Some(0),
            ..CaptionStyle::default()
        };
        assert_eq!(*style, captions);
        let state = ConnectionStateInput {
            probe: Some(ProbeInput {
                kbps: 48_000,
                lower_bound: true,
                measured_at_ticks: Some(639_182_664_000_000_000),
                transport: Some("wifi".into()),
            }),
            playback_sample: Some(PlaybackSampleInput {
                kbps: 52_000,
                measured_at_ticks: None,
            }),
            learned_limit: Some(LearnedLimitInput {
                kbps: 44_000,
                observed_month: Some(10),
                observed_day: Some(18),
            }),
            auto_budget_kbps: Some(35_000),
        };
        assert_eq!(connection.state, Some(state));
        assert!(connection.offered && !connection.metered && !connection.is_testing);
        let busy = SpeedNotice {
            kind: ConnectionSpeedNoticeKind::TryAgain,
            retry_after_ms: Some(30_000),
        };
        assert_eq!(*notice, busy);
    }
}
