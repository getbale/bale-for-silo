//! What the host and the pages tell each other, as JSON. One vocabulary for all pages: each uses its part of it.

use std::borrow::Cow;

use bale_core::artwork_settings::ArtworkSettings;
use bale_core::calendar_calls::Offsets;
use bale_core::calendar_calls::clock::Region;
use bale_core::card_overlay::CardOverlayPreferencesData;
use bale_core::catalog::edits::{Flags, Restore};
use bale_core::catalog::landing::Av1Title;
use bale_core::catalog::wire::Date;
use bale_core::formatting::DisplayMatch;
use bale_core::grid_calls::Filter;
use bale_core::title_choice::{AudioCapabilities, Launch};
use bale_core::track_preferences::PlayerTrackChoiceReturn;
use serde::{Deserialize, Serialize};

use crate::card_menu::CardAction;
use crate::grid_page::source::Source;
use crate::number::Grouping;
use crate::text_fields::Text;
use crate::{
    calendar_page, grid_page, landing_page, person_page, profile_editor_page, profile_picture_page,
    profiles_page, request_title_page, requests_page, title_page,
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
    Title(title_page::Start),
    Profiles(profiles_page::Start),
    ProfileEditor(profile_editor_page::Start),
    ProfilePicture(profile_picture_page::Start),
}

impl Start {
    /// The page is to show the debug server's made-up profiles.
    #[cfg(feature = "debug-probes")]
    pub fn is_sample_household(&self) -> bool {
        match self {
            Self::Profiles(start) => start.is_sample,
            Self::ProfileEditor(start) => start.is_sample,
            Self::ProfilePicture(start) => start.is_sample,
            _ => false,
        }
    }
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
    /// When the day after `today` begins, in Unix seconds; for a page whose texts depend on the day.
    pub tomorrow: Option<i64>,
    /// For a page that starts the player.
    pub playback: Option<Playback>,
    /// For Who's watching.
    pub last_viewer: Option<LastViewer>,
}

/// Who used Bale last, as far as this Xbox remembers it.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct LastViewer {
    /// The profile that is or was open.
    pub profile: Option<String>,
    /// The account's name.
    pub account: Option<String>,
    /// The server hasn't said that name yet since Bale started.
    pub reads_account: bool,
    /// The viewer was never asked whether Bale is to open a profile when it starts.
    pub is_offer_open: bool,
}

/// What decides which file and which tracks the player starts, as far as the host knows it, and what the player left.
#[derive(Clone, Debug, Deserialize)]
pub struct Playback {
    /// What this console plays.
    pub audio: AudioCapabilities,
    /// What is known of the viewer's setting, empty for no preference; None: it was never read.
    pub audio_language: Option<String>,
    /// None: the display isn't known, and Auto takes the server's order.
    pub display: Option<DisplayMatch>,
    /// The episode that a series' page goes on with, when the viewer comes from the player.
    pub played: Option<PlayedSeries>,
    /// The choices of tracks that the player saved.
    pub saved_tracks: Option<PlayerTrackChoiceReturn>,
}

/// `SeriesPlaybackReturn` in C#.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct PlayedSeries {
    pub series_id: String,
    /// The episode that played, or the next one when that was finished.
    pub episode_id: String,
    pub season: Option<i64>,
    /// The number of the finished episode, when the player didn't know yet which one is next.
    pub finished: Option<i64>,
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
    /// The viewer's accent for marks, as ARGB.
    #[serde(default)]
    pub accent: u32,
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
    /// Left in a menu whose title leads back.
    MenuLeft,
    /// The menu can't be shown.
    MenuFailed,
    /// The card menu set a title's flags, before the server has answered.
    Flags(Flags),
    /// The server refused the last flags of a title.
    Restore(Restore),
    /// A screen reader put this text in the field with focus ([`Request::FocusedField`]).
    FieldText {
        text: String,
    },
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
    /// Retry of [`Request::Warning`], when the page has focus again, or of [`Request::Cover`].
    WarningRetry,
    /// The answer to [`Request::ReadAccount`]; None: the server has no name for it.
    Account {
        username: Option<String>,
    },
    /// All digits of a PIN are in the pad ([`Request::AskPin`]). It takes no more until it is told what comes of them.
    Pin {
        digits: Text,
    },
    /// The viewer left the pad, which is closed.
    PinLeft,
    /// The viewer signs out: the page does nothing more.
    SigningOut,
    /// The page stays after all ([`Request::LeaveProfiles`]).
    Stays,
    /// The answer to [`Request::Day`]; None: `time` can't be read.
    Day {
        time: String,
        day: Option<String>,
    },
    /// The connected display is known now, or is another one ([`Playback::display`]).
    Display {
        display: Option<DisplayMatch>,
    },
    /// The answer to [`Request::Link`]: whether an app took it.
    Link {
        opened: bool,
    },
    /// The player didn't open ([`Request::OpenPlayer`]).
    PlayFailed,
    /// The card menu marked this title watched or unwatched, and the server took it.
    CardWatched {
        content_id: String,
    },
    /// The debug server picks a file of what Play plays. The session has just read the title.
    #[cfg(any(test, feature = "debug-probes"))]
    PickFile {
        file: String,
    },
    /// The debug server plays what Play plays, from `start` on; None: as Play does.
    #[cfg(any(test, feature = "debug-probes"))]
    Play {
        start: Option<f64>,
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
    /// Open the page of a title chosen among the similar ones of this page. However long a chain of them gets, Back leads to
    /// the page it started from (behavior-spec PM-Movie-4).
    SimilarTitle {
        content_id: String,
        kind: Option<String>,
    },
    /// Open a series' page on this season, and on this episode of it.
    Episode {
        series_id: String,
        season: i64,
        episode_id: Option<String>,
        library: Option<String>,
    },
    /// The page shows this title now: the one it was opened with, or the series of that.
    Shows { content_id: String },
    /// The viewer asked for the player: what it needs from the server can start while the page still reads the title.
    PreparePlayer,
    /// Open the player.
    OpenPlayer(Play),
    /// The player will probably need the decoder for this file: warm it up. The host takes the title from the page
    /// ([`Page::handed_title`](crate::page::Page::handed_title)).
    WarmDecoder {
        content_id: String,
        file: Option<String>,
    },
    /// Give a link to the app that opens it, and answer with [`Told::Link`]. It is not for the log.
    Link { url: String },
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
    /// A text field has focus, or another text: for a screen reader, which can put a text in it ([`Told::FieldText`]).
    FocusedField {
        name: String,
        /// Empty for a password.
        text: String,
        is_password: bool,
        takes_text: bool,
    },
    /// The page takes the host's focus, wherever on the page its own is now.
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
    /// Something stands in the page's place, and has the keys, while the page has nothing to show.
    Cover { cover: Cover, text: Option<String> },
    /// Whether the bar over the page has a button that goes back.
    BackButton { shown: bool },
    /// Ask for a profile's PIN: [`Told::Pin`] or [`Told::PinLeft`].
    AskPin {
        title: &'static str,
        profile: Viewer,
    },
    /// The PIN is being checked.
    CheckingPin,
    /// This came of the PIN; the pad takes another one.
    RefusePin { text: String },
    /// The pad has done its work.
    ClosePin,
    /// The account has this many profiles.
    ProfileCount { count: usize },
    /// Read the account from the server and keep its name: [`Told::Account`].
    ReadAccount,
    /// Ask whether something is to be done from now on, which can be changed later: [`Told::Confirmed`] or
    /// [`Told::Dismissed`]. `accept` has focus, and `decline` comes before it.
    Offer {
        title: String,
        text: &'static str,
        accept: &'static str,
        decline: &'static str,
    },
    /// Open Bale as this viewer. `proof`: of the profile's PIN.
    OpenProfile {
        #[serde(flatten)]
        profile: Viewer,
        proof: Option<Text>,
    },
    /// Fill in this profile, or a new one.
    EditProfile { profile: Option<String> },
    /// Open the pictures that the profile which is filled in can have.
    ChoosePicture,
    /// This profile was changed or made. The host has its name and picture if it is the open one.
    ProfileSaved { profile: Viewer },
    /// This profile is gone: nobody is to open it again.
    ProfileDeleted { id: String },
    /// Go back to the page that this one was opened from.
    GoBack,
    /// Ask whether to sign out, and do it ([`Told::SigningOut`]). Focus comes back when the viewer doesn't.
    SignOut,
    /// Open the choice of another account.
    ChangeAccount,
    /// Back from Who's watching: to the profile that was open before it, or out of Bale. [`Told::Stays`] when the viewer
    /// stays.
    LeaveProfiles,
}

/// A profile, as the host shows it and remembers it.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Viewer {
    pub id: String,
    pub name: String,
    /// Its picture's address. It is not for the log.
    pub picture: Option<String>,
}

/// Of a [`Request::Cover`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Cover {
    /// Nothing: the page is there.
    None,
    /// What Bale shows while it starts.
    Start,
    /// The text, and a button that has focus, Retry ([`Told::WarningRetry`]).
    Error,
}

/// What the player starts with. The host takes the title from the page
/// ([`Page::handed_title`](crate::page::Page::handed_title)).
#[derive(Debug, PartialEq, Serialize)]
pub struct Play {
    pub content_id: String,
    /// The library the title is opened from.
    pub library: Option<String>,
    /// The file and the tracks.
    pub tracks: Launch,
    /// In seconds; None: where it resumes.
    pub start: Option<f64>,
    /// `start` is meant to the second: nothing of it is played again to recall the scene.
    pub is_exact: bool,
    /// The last episode its file plays, when the title itself doesn't say it.
    pub episode_number_end: Option<i64>,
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
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Setting {
    CalendarFilter,
    /// `true` or `false`: Bale opens the last profile when it starts.
    OpensLastProfile,
}

/// A menu as the host shows it.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Menu {
    pub title: Option<Cow<'static, str>>,
    pub rows: Vec<MenuRow>,
    /// The row that takes focus.
    pub focus: usize,
    /// It was reached from another menu: its title leads back.
    pub drill_in: bool,
    /// The button it opens from: left, top, width and height in epx on the page. Such a menu lies over the whole screen,
    /// the shell's bar too. None: under the title line's pills, or at `button`.
    pub anchor: Option<[f32; 4]>,
    /// The button of a title's page that it opens from, by its place in the row; it lies beside it.
    pub button: Option<usize>,
    /// A line stands before this row; 0: before none.
    pub divider_before: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct MenuRow {
    pub title: String,
    pub value: Option<String>,
    pub selected: bool,
    /// There is nothing for it to do.
    pub muted: bool,
    /// It opens another menu.
    pub drill_in: bool,
    /// It can't be chosen, and focus passes it by.
    pub disabled: bool,
}

#[cfg(test)]
mod tests {
    use bale_core::artwork_settings::EpisodeImages;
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
        assert_eq!(attach.look.accent, 0xFF4C_AF50);
        let viewer = attach.last_viewer.unwrap();
        assert_eq!(viewer.profile.as_deref(), Some("profile"));
        assert_eq!(viewer.account, None);
        assert!(viewer.reads_account && !viewer.is_offer_open);
        let artwork = attach.artwork.unwrap();
        assert_eq!(artwork.title_art, Some(false));
        assert_eq!(artwork.episode_images, EpisodeImages::HideUnwatched);
        let time = attach.local_time.unwrap();
        assert_eq!(time.zone, "Europe/Berlin");
        let offsets = serde_json::from_str("[[-2209161600,53],[1711846800,120]]");
        assert_eq!(time.offsets, offsets.unwrap());
        assert_eq!(attach.tomorrow, Some(1_798_326_000));
        let playback = attach.playback.unwrap();
        assert_eq!(playback.audio_language.as_deref(), Some("de"));
        assert!(playback.display.is_some());
        let played = PlayedSeries {
            series_id: "series".into(),
            episode_id: "episode".into(),
            season: Some(2),
            finished: Some(7),
        };
        assert_eq!(playback.played, Some(played));
        let saved = playback.saved_tracks.unwrap();
        assert_eq!(
            (saved.owner_id.as_str(), saved.audio, saved.subtitle),
            ("series", true, false)
        );
        let clock = [
            time.clock.pattern,
            time.clock.separator,
            time.clock.am,
            time.clock.pm,
        ];
        assert_eq!(clock, ["h:mm tt", ":", "AM", "PM"]);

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
            Start::Title(own),
            Start::Profiles(profiles),
            Start::ProfileEditor(edited),
            Start::ProfileEditor(added),
            Start::ProfilePicture(picture),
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

        assert_eq!(
            (own.id.as_str(), own.kind.as_deref()),
            ("series", Some("series"))
        );
        assert_eq!(
            (own.season, own.episode.as_deref()),
            (Some(2), Some("episode"))
        );
        assert_eq!(own.library.as_deref(), Some("7"));
        assert!(profiles.adds && !profiles.is_sample && !profiles.opens_pad);
        assert_eq!(
            (edited.profile.as_deref(), edited.is_sample),
            (Some("viewer"), false)
        );
        assert_eq!((added.profile.as_deref(), added.is_sample), (None, true));
        assert_eq!(
            (picture.profile.as_deref(), picture.is_sample),
            (None, false)
        );

        let told = told.into_iter().map(serde_json::from_value);
        let [
            Ok(Told::Flags(flags)),
            Ok(Told::Restore(restore)),
            Ok(Told::MenuBack),
            Ok(Told::FieldText { text }),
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
            Ok(Told::Display { display: Some(_) }),
            Ok(Told::Display { display: None }),
            Ok(Told::Link { opened: true }),
            Ok(Told::PlayFailed),
            Ok(Told::CardWatched { content_id }),
            Ok(Told::PickFile { file }),
            Ok(Told::Play { start: Some(12.5) }),
            Ok(Told::Play { start: None }),
            Ok(Told::Account {
                username: Some(username),
            }),
            Ok(Told::Account { username: None }),
            Ok(Told::Pin { digits }),
            Ok(Told::PinLeft),
            Ok(Told::SigningOut),
            Ok(Told::Stays),
        ] = &told.collect::<Vec<_>>()[..]
        else {
            panic!("other events");
        };
        assert_eq!(flags.content_id, "title");
        assert!(flags.in_watchlist && !flags.favorite && flags.played && !flags.clear_progress);
        assert_eq!(restore.content_id, "title");
        assert_eq!((content_id.as_str(), file.as_str()), ("title", "file"));
        assert_eq!(text, "a film ");
        assert_eq!((username.as_str(), digits.0.as_str()), ("account", "1234"));
        assert_eq!(
            (time.as_str(), day.as_str()),
            ("2026-11-02T03:00:00Z", "Nov 2")
        );
    }
}
