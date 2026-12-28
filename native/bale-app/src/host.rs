//! What the pages are told and what they ask for. One vocabulary for all pages: each uses its part of it. What comes from the
//! host or goes to it has a form as JSON; most of it stays in Rust.

mod on_this_xbox;

use std::borrow::Cow;

use bale_core::artwork_settings::ArtworkSettings;
use bale_core::calendar_calls::Offsets;
use bale_core::calendar_calls::clock::Region;
use bale_core::card_overlay::CardOverlayPreferencesData;
use bale_core::catalog::landing::Av1Title;
use bale_core::catalog::wire::Date;
use bale_core::formatting::DisplayMatch;
use bale_core::grid_calls::Filter;
use bale_core::lan_search::FoundServer;
use bale_core::region_formats::Grouping;
use bale_core::saved_servers::SavedServerState;
use bale_core::server_probe::Branding;
use bale_core::title_choice::{AudioCapabilities, Launch};
use bale_core::track_preferences::PlayerTrackChoiceReturn;
use serde::{Deserialize, Serialize};

pub use self::on_this_xbox::{
    CaptionFont, CaptionStyle, Connection, DecodingMode, OnThisXbox, SpeedNotice,
};
use crate::card_menu::{CardAction, Entry};
use crate::grid_page::source::Source;
use crate::shell::root::{Entry as RootEntry, Over, Root};
use crate::text_fields::Text;
use crate::{
    calendar_page, grid_page, landing_page, person_page, profile_editor_page, profile_picture_page,
    profiles_page, request_title_page, requests_page, shell, sign_in_page, title_page,
};

/// Which page to make, and what it starts with.
#[derive(Debug)]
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
    Settings,
    HomeSections,
    /// Settings › Accounts.
    Accounts,
    ChangeAccount,
    SignIn(sign_in_page::Start),
    /// The bar over the root pages, which is on screen together with one of them.
    Shell(shell::Start),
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
#[derive(Clone, Debug)]
pub struct Attach {
    /// False: the page belongs to a viewer who has left, and shows nothing.
    pub current: bool,
    pub look: Look,
    pub thousands: Grouping,
    /// The day it is where the viewer is.
    pub today: Date,
    /// Settings › General › Show Audiobooks, as this Xbox keeps it.
    pub audiobooks: bool,
    /// For a page that shows times.
    pub local_time: Option<LocalTime>,
    /// What the app knows of the settings a card's art follows; for a page that reads art itself.
    pub artwork: Option<ArtworkSettings>,
    /// When the day after `today` begins, in Unix seconds; for a page whose texts depend on the day.
    pub tomorrow: Option<i64>,
    /// For a page that starts the player.
    pub playback: Option<Playback>,
    /// For Settings.
    pub on_this_xbox: Option<OnThisXbox>,
    /// For Who's watching.
    pub last_viewer: Option<LastViewer>,
    /// The servers and accounts on this Xbox, for a page about them. Their addresses and names are not for the log.
    pub saved: Option<SavedServerState>,
    /// The shell's bar is over the page.
    pub is_under_shell: bool,
    /// For the shell: who may request what, as in [`requests_page::Start`].
    pub viewer: u64,
    /// There is a page behind this one. For a page that is the first of all at times.
    pub can_go_back: bool,
    /// For sign-in.
    pub sign_in: Option<SignIn>,
    /// The server doesn't answer.
    pub is_offline: bool,
}

impl Attach {
    /// For a page that needs nothing more than the day it is where the viewer is.
    pub fn on(today: Date) -> Self {
        Self {
            current: false,
            look: Look::default(),
            thousands: Grouping::default(),
            today,
            audiobooks: false,
            local_time: None,
            artwork: None,
            tomorrow: None,
            playback: None,
            on_this_xbox: None,
            last_viewer: None,
            saved: None,
            is_under_shell: false,
            viewer: 0,
            can_go_back: false,
            sign_in: None,
            is_offline: false,
        }
    }
}

/// What sign-in needs to know of this Xbox.
#[derive(Clone, Debug, Default)]
pub struct SignIn {
    pub device: SignInDevice,
    /// What the open server is called, as far as this Xbox remembers it.
    pub server_name: Option<String>,
}

/// This Xbox, as a server gets to know it.
#[derive(Clone, Debug, Default)]
pub struct SignInDevice {
    /// Whoever approves its code sees these two.
    pub name: String,
    pub platform: String,
    /// They go with what is asked to sign in.
    pub headers: Vec<(String, String)>,
}

/// Who used Bale last, as far as this Xbox remembers it.
#[derive(Clone, Debug, Default)]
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

/// What decides which file and which tracks the player starts, and what the player left.
#[derive(Clone, Debug)]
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

impl Playback {
    /// Nothing was played yet, and the display isn't known.
    pub fn of(audio_language: Option<String>) -> Self {
        Self {
            audio: AudioCapabilities::of_bale(),
            audio_language,
            display: None,
            played: None,
            saved_tracks: None,
        }
    }
}

/// Where the player left a series, for its page.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct PlayedSeries {
    pub series_id: String,
    /// The episode that played, or the next one when that was finished.
    pub episode_id: String,
    pub season: Option<i64>,
    /// The number of the finished episode, when the player didn't know yet which one is next.
    pub finished: Option<i64>,
}

/// How the time is told where the viewer is.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LocalTime {
    /// The time zone's IANA name, for the server.
    pub zone: String,
    /// The zone's offsets from UTC, for every day the Calendar has.
    pub offsets: Offsets,
    pub clock: Region,
}

/// What is drawn and offered besides the server's answers. It can change while the page is open.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Look {
    /// The profile's card badges, as the session knows them; None: not yet.
    pub badges: Option<CardOverlayPreferencesData>,
    /// The rating sources the server shows, which are the ones to sort by.
    pub ratings: Vec<String>,
    /// The ink of accent text, as ARGB: of the viewer's accent, or the system's text in high contrast.
    pub accent_text: u32,
    /// The viewer's accent for marks, as ARGB.
    pub accent: u32,
}

/// What happened at the host while the page is on screen.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum Told {
    #[serde(skip_deserializing)]
    Look(Box<Look>),
    /// The viewer has left the page. It may still be on screen, fading out.
    #[serde(skip_deserializing)]
    Left,
    /// A row of the menu was chosen.
    #[serde(skip_deserializing)]
    MenuChosen { row: usize },
    #[serde(skip_deserializing)]
    MenuBack,
    /// Left in a menu whose title leads back, or that closes with it.
    #[serde(skip_deserializing)]
    MenuLeft,
    /// The menu can't be shown.
    #[serde(skip_deserializing)]
    MenuFailed,
    /// A screen reader put this text in the field with focus ([`Request::FocusedField`]).
    FieldText { text: String },
    /// The page was picked again in the shell while it is on screen, and gets focus with it.
    #[serde(skip_deserializing)]
    Reenter {
        /// For You's saved list stands in for another one.
        fallback: bool,
    },
    /// The viewer comes down to the page from the shell's bar.
    #[serde(skip_deserializing)]
    Entered,
    /// Focus is to be where it was on the page, as after a page that lay over it. Only for a page that says itself where
    /// focus goes ([`Request::FocusPage`]).
    #[serde(skip_deserializing)]
    RestoreFocus,
    /// The page can't draw over the shell ([`Request::OverShell`]).
    #[serde(skip_deserializing)]
    OverShellFailed,
    /// The answers to [`Request::Question`]. The page has focus again by then.
    #[serde(skip_deserializing)]
    Confirmed,
    /// The third button.
    #[serde(skip_deserializing)]
    Alternative,
    /// Not confirmed, or left with Back.
    #[serde(skip_deserializing)]
    Dismissed,
    /// A row of [`Request::CardMenu`] was chosen. The menu is closed by then.
    #[serde(skip_deserializing)]
    CardChosen { action: CardAction },
    /// It closed without a choice, or was left before it opened ([`Request::CardMenuComes`]).
    #[serde(skip_deserializing)]
    CardMenuLeft,
    /// Retry of [`Request::Warning`], when the page has focus again, or of [`Request::Cover`].
    #[serde(skip_deserializing)]
    WarningRetry,
    /// The answer to [`Request::ReadAccount`]; None: the server has no name for it.
    #[serde(skip_deserializing)]
    Account { username: Option<String> },
    /// All digits of a PIN are in the pad ([`Request::AskPin`]). It takes no more until it is told what comes of them.
    #[serde(skip_deserializing)]
    Pin { digits: Text },
    /// The viewer left the pad, which is closed.
    #[serde(skip_deserializing)]
    PinLeft,
    /// The viewer signs out: the page does nothing more.
    #[serde(skip_deserializing)]
    SigningOut,
    /// The viewer stays after all ([`Request::LeaveProfiles`]), or doesn't leave Bale from the shell.
    #[serde(skip_deserializing)]
    Stays,
    /// The answer to [`Request::Day`]; None: `time` can't be read.
    #[serde(skip_deserializing)]
    Day { time: String, day: Option<String> },
    /// The connected display is known now, or is another one ([`Playback::display`]).
    #[serde(skip_deserializing)]
    Display { display: Option<DisplayMatch> },
    /// The answer to [`Request::Link`]: whether an app took it.
    #[serde(skip_deserializing)]
    Link { opened: bool },
    /// The player didn't open ([`Request::OpenPlayer`]).
    #[serde(skip_deserializing)]
    PlayFailed,
    /// The debug server picks a file of what Play plays. The session has just read the title.
    #[cfg(any(test, feature = "debug-probes"))]
    PickFile { file: String },
    /// The debug server plays what Play plays, from `start` on; None: as Play does.
    #[cfg(any(test, feature = "debug-probes"))]
    Play { start: Option<f64> },
    /// The answer to [`Request::SaveSetting`] for a setting whose page says so when it can't be kept.
    #[serde(skip_deserializing)]
    SettingKept {
        setting: Setting,
        is_kept: bool,
        /// What this Xbox has now, kept or not.
        value: Option<String>,
    },
    /// The console's caption settings were read again; None: they can't be read.
    #[serde(skip_deserializing)]
    CaptionStyle { style: Option<CaptionStyle> },
    /// Something is new about the connection, or it was read again ([`Request::ReadConnection`]).
    #[serde(skip_deserializing)]
    Connection(Box<Connection>),
    /// [`Request::TestSpeed`] is over. None: its result is part of [`Told::Connection`].
    #[serde(skip_deserializing)]
    SpeedTested { notice: Option<SpeedNotice> },
    /// [`Request::ResetLearnedLimit`] is over.
    #[serde(skip_deserializing)]
    LearnedLimitReset { is_done: bool },
    /// [`Attach::saved`] is another one now.
    #[serde(skip_deserializing)]
    Saved(Box<SavedServerState>),
    /// What the page asked for of a server or an account is over, and the page is still on screen. [`Told::Saved`] came
    /// before it.
    #[serde(skip_deserializing)]
    AccountsChanged { is_done: bool },
    /// The servers on the network, as they are now ([`Request::FindServers`]).
    #[serde(skip)]
    ServersFound { servers: Vec<FoundServer> },
    /// The answer to [`Request::UseServer`]: it is the open one, and there is nobody signed in to it.
    #[serde(skip_deserializing)]
    ServerReady(ReadyServer),
    /// The other answer: it can't be saved.
    #[serde(skip_deserializing)]
    ServerRefused,
    /// The answer to [`Request::SignedIn`]. When the login is kept, another page follows.
    #[serde(skip_deserializing)]
    SignInKept { is_kept: bool },
    /// Bale is in the foreground again.
    #[serde(skip_deserializing)]
    Foreground,
    /// The server doesn't answer any more, or answers again. Only the debug server says so from outside.
    Reachability { is_offline: bool },
    /// Another page came under the shell's bar.
    PageShown,
    /// The page under the shell's bar has nothing above its first line, or nothing that takes focus.
    #[serde(skip_deserializing)]
    LeftUp,
    /// The page under the shell's bar is For You, without a recommendation ([`Request::OfferWatchlist`]).
    #[serde(skip_deserializing)]
    NothingToRecommend,
    /// The debug server shows Requests with built-in rows.
    #[cfg(any(test, feature = "debug-probes"))]
    #[serde(skip_deserializing)]
    ShowRequestsSample,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ReadyServer {
    /// Without a slash at its end.
    pub address: String,
    /// What it is called, as far as this Xbox remembers it.
    pub name: Option<String>,
    /// [`Attach::can_go_back`], now that the server is another one.
    pub can_go_back: bool,
}

/// What a page wants done: by the host, by the way between the pages ([`crate::navigation::Navigation::takes`]) or by the layer
/// over it ([`crate::overlays::Asked`]). Only the host's has a form as JSON.
#[derive(Debug, PartialEq, Serialize)]
#[serde(tag = "request", rename_all = "snake_case")]
pub enum Request {
    /// The page's name for a screen reader.
    Page { title: String },
    /// Open a title's page.
    #[serde(skip_serializing)]
    Title {
        content_id: String,
        /// Its type, by which the page is laid out while it loads; None: not known.
        kind: Option<String>,
        /// The library it opens in.
        library: Option<String>,
    },
    /// Open the page of a title chosen among the similar ones of this page. However long a chain of them gets, Back leads to
    /// the page it started from (behavior-spec PM-Movie-4).
    #[serde(skip_serializing)]
    SimilarTitle {
        content_id: String,
        kind: Option<String>,
    },
    /// Open a series' page on this season, and on this episode of it.
    #[serde(skip_serializing)]
    Episode {
        series_id: String,
        season: i64,
        episode_id: Option<String>,
        library: Option<String>,
    },
    /// The page shows this title now: the one it was opened with, or the series of that.
    #[serde(skip_serializing)]
    Shows { content_id: String },
    /// The viewer asked for the player: what it needs from the server can start while the page still reads the title.
    #[serde(skip_serializing)]
    PreparePlayer,
    /// Open the player.
    #[serde(skip_serializing)]
    OpenPlayer(Play),
    /// The player will probably need the decoder for this file: warm it up. The host takes the title from the page
    /// ([`Page::handed_title`](crate::page::Page::handed_title)).
    WarmDecoder {
        content_id: String,
        file: Option<String>,
    },
    /// Give a link to the app that opens it, and answer with [`Told::Link`]. It is not for the log.
    #[serde(skip_serializing)]
    Link { url: String },
    /// Open a person's page.
    #[serde(skip_serializing)]
    Person { person_id: String },
    /// Open the page of a title that can be requested.
    #[serde(skip_serializing)]
    RequestTitle { media_type: String, tmdb_id: i64 },
    /// Open a grid page.
    #[serde(skip_serializing)]
    Grid { source: Source },
    /// Show a menu, or another one in its place.
    #[serde(skip_serializing)]
    ShowMenu(Menu),
    /// The open menu's rows have changed; focus stays.
    #[serde(skip_serializing)]
    UpdateMenu { rows: Vec<MenuRow> },
    /// Hide the menu and take focus back.
    #[serde(skip_serializing)]
    CloseMenu,
    /// Keep a choice of the viewer's on this Xbox; None: go back to what counts without one.
    SaveSetting {
        setting: Setting,
        value: Option<String>,
    },
    /// Remember what was read of the settings a card's art follows.
    #[serde(skip_serializing)]
    KeepArtwork { artwork: ArtworkSettings },
    /// Keep the library's choices.
    #[serde(skip_serializing)]
    SaveFilter { filter: Filter },
    /// Keep the library's choices from now on, or forget them.
    #[serde(skip_serializing)]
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
    /// The page couldn't be drawn, and the viewer tries again: close it and open it.
    OpenAgain,
    /// The page draws over the shell from now on, or doesn't any more. Meanwhile it has every key, and nothing else can
    /// take the focus.
    OverShell { shown: bool },
    /// Show a long text over the page. The host closes it on Back, and focus comes back.
    #[serde(skip_serializing)]
    Reader {
        title: String,
        facts: Option<String>,
        tagline: Option<String>,
        text: String,
    },
    /// Another text in the reader's place, if it is still open.
    #[serde(skip_serializing)]
    UpdateReader {
        title: String,
        facts: Option<String>,
        tagline: Option<String>,
        text: String,
    },
    /// The menu of the card with focus will follow, once the page knows what is in it: until then Back is the menu's.
    /// [`Request::CloseMenu`] when it doesn't.
    #[serde(skip_serializing)]
    CardMenuComes,
    /// Show the menu of the card with focus, over the card. It closes on every answer: [`Told::CardChosen`] or
    /// [`Told::CardMenuLeft`].
    #[serde(skip_serializing)]
    CardMenu { entries: Vec<Entry> },
    /// Say near the bottom of the window what became of a card menu.
    #[serde(skip_serializing)]
    MenuStatus { text: Cow<'static, str> },
    /// Play a title without its page, where it was left. The host says so when it can't.
    #[serde(skip_serializing)]
    Play {
        content_id: String,
        /// The library it opens in.
        library: Option<String>,
    },
    /// A line under the page with a button, Retry ([`Told::WarningRetry`]); None: hide it. `can_reach`: Down on the page
    /// goes to it. Like the next two of its kind it never reaches the host ([`crate::over_page`]).
    #[serde(skip_serializing)]
    Warning {
        text: Option<String>,
        can_reach: bool,
    },
    /// For You has nothing to recommend: the viewer's Watchlist can take its place.
    #[serde(skip_serializing)]
    OfferWatchlist,
    /// Say something that needs no answer. The layer over the pages does it ([`crate::overlays`]).
    #[serde(skip_serializing)]
    Toast { text: String, kind: ToastKind },
    /// Ask before something that can't be undone. The host closes the question on an answer, gives focus back, and tells
    /// [`Told::Confirmed`], [`Told::Alternative`] or [`Told::Dismissed`].
    #[serde(skip_serializing)]
    Question {
        title: String,
        text: String,
        /// Up and Down scroll the text, which can be longer than the dialog.
        scrolls: bool,
        /// The button that does it.
        confirm: &'static str,
        /// A third button, for something else that can be done; it comes before `confirm`.
        alternative: Option<&'static str>,
        /// The button that doesn't, as Back.
        other: &'static str,
        /// The button that comes first and has focus.
        first: Button,
    },
    /// Nothing on the page takes focus: what is above it does, as after Up from its top. It never reaches the host.
    #[serde(skip_serializing)]
    FocusAbove,
    /// Home shows its rows. Once no button was pressed for this long since then, the host prepares what films will need of
    /// the graphics card. `av1`: the first AV1 title, if there is one. A later request takes the place of this one.
    PrepareAtRest {
        after_ms: u64,
        av1: Option<Av1Title>,
    },
    /// Answer with [`Told::Day`]: the day of a moment, as the viewer's language and time zone have it.
    #[serde(skip_serializing)]
    Day { time: String },
    /// Something stands in the page's place while the page has nothing to show.
    #[serde(skip_serializing)]
    Cover { cover: Cover, text: Option<String> },
    /// Whether the bar over the page has a button that goes back. It never reaches the host.
    #[serde(skip_serializing)]
    BackButton { shown: bool },
    /// Ask for a profile's PIN: [`Told::Pin`] or [`Told::PinLeft`].
    #[serde(skip_serializing)]
    AskPin {
        title: &'static str,
        profile: Viewer,
    },
    /// The PIN is being checked.
    #[serde(skip_serializing)]
    CheckingPin,
    /// This came of the PIN; the pad takes another one.
    #[serde(skip_serializing)]
    RefusePin { text: String },
    /// The pad has done its work.
    #[serde(skip_serializing)]
    ClosePin,
    /// The account has this many profiles.
    #[serde(skip_serializing)]
    ProfileCount { count: usize },
    /// Read the account from the server and keep its name: [`Told::Account`].
    #[serde(skip_serializing)]
    ReadAccount,
    /// Ask whether something is to be done from now on, which can be changed later: [`Told::Confirmed`] or
    /// [`Told::Dismissed`]. `accept` has focus, and `decline` comes before it.
    #[serde(skip_serializing)]
    Offer {
        title: String,
        text: &'static str,
        accept: &'static str,
        decline: &'static str,
    },
    /// Open Bale as this viewer. `proof`: of the profile's PIN.
    #[serde(skip_serializing)]
    OpenProfile {
        profile: Viewer,
        proof: Option<Text>,
    },
    /// Fill in this profile, or a new one.
    #[serde(skip_serializing)]
    EditProfile { profile: Option<String> },
    /// Open the pictures that the profile which is filled in can have.
    #[serde(skip_serializing)]
    ChoosePicture,
    /// This profile was changed or made. The session has its name and picture if it is the open one.
    #[serde(skip_serializing)]
    ProfileSaved { profile: Viewer },
    /// This profile is gone: nobody is to open it again.
    #[serde(skip_serializing)]
    ProfileDeleted { id: String },
    /// Go back to the page that this one was opened from.
    #[serde(skip_serializing)]
    GoBack,
    /// Ask whether to sign out, and do it ([`Told::SigningOut`]). Focus comes back when the viewer doesn't.
    #[serde(skip_serializing)]
    SignOut,
    /// Open the choice of another account.
    #[serde(skip_serializing)]
    ChangeAccount,
    /// Back from Who's watching: to the profile that was open before it, or out of Bale. [`Told::Stays`] when the viewer
    /// stays.
    #[serde(skip_serializing)]
    LeaveProfiles,
    /// Open Settings' page of accounts and servers.
    #[serde(skip_serializing)]
    Accounts,
    /// Open this account, and ask who is watching. Like the next four it ends with another page on screen, or with
    /// [`Told::AccountsChanged`].
    #[serde(skip_serializing)]
    OpenAccount { account: String },
    /// Sign in to another account on this server.
    #[serde(skip_serializing)]
    AddAccount { server: String },
    /// Open this account, whose login is over, with its sign-in.
    #[serde(skip_serializing)]
    SignInAgain { account: String },
    /// Sign out of this account and forget it, with its server if that has no other.
    #[serde(skip_serializing)]
    SignOutAccount {
        account: String,
        removes_server: bool,
    },
    /// Forget this server, and sign out of its accounts.
    #[serde(skip_serializing)]
    RemoveServer { server: String },
    /// Sign in to a server that isn't saved yet. What is open stays open until then.
    #[serde(skip_serializing)]
    AddServer,
    /// Read how many profiles each account on this Xbox has, and keep it: [`Told::Saved`] when a number is another one. A
    /// server that can't be reached keeps the last one, and no account is asked to sign in for it.
    #[serde(skip_serializing)]
    ReadProfileCounts,
    /// Something that went wrong, on the page until that leaves the screen. A screen reader reads it at once.
    #[serde(skip_serializing)]
    Notice { text: &'static str },
    /// Ask whether to leave Bale: there is no page behind this one. Focus comes back when the viewer stays.
    #[serde(skip_serializing)]
    LeaveApp,
    /// Choose another profile.
    #[serde(skip_serializing)]
    SwitchProfile,
    /// Open Customize Home.
    #[serde(skip_serializing)]
    HomeSections,
    /// Show an address, and the same as a code for a phone. Focus comes back when it closes.
    #[serde(skip_serializing)]
    LinkCode {
        title: &'static str,
        text: &'static str,
        address: &'static str,
        /// The code's name.
        code: &'static str,
    },
    /// Read what the server knows of the connection: [`Told::Connection`].
    ReadConnection,
    /// Measure the connection's speed: [`Told::SpeedTested`].
    TestSpeed,
    /// Make the server forget the speed it learned: [`Told::LearnedLimitReset`].
    ResetLearnedLimit,
    /// The session knows other badges or rating sources perhaps: every page on screen gets them. It never reaches the host.
    #[serde(skip)]
    LookRead,
    /// Look for servers on the network from now on, or stop: [`Told::ServersFound`]. It never reaches the host.
    #[serde(skip)]
    FindServers { on: bool },
    /// Ask whether to go on, for something that `decline`, which has focus, is the safe answer to: [`Told::Confirmed`] or
    /// [`Told::Dismissed`]. `accept` comes before it.
    #[serde(skip_serializing)]
    Consent {
        title: &'static str,
        text: String,
        accept: &'static str,
        decline: &'static str,
    },
    /// This server is the open one from now on: [`Told::ServerReady`] or [`Told::ServerRefused`], or the next page when
    /// somebody is signed in to it already.
    #[serde(skip_serializing)]
    UseServer {
        address: String,
        /// It isn't one of the saved ones yet, or is to be known by what this says; None: it is.
        new: Option<NewServer>,
        /// The viewer agreed to use it without encryption.
        allows_http: bool,
    },
    /// Forget this server, which nobody ever signed in to.
    #[serde(skip_serializing)]
    ForgetServer { server: String },
    /// Get ready to talk to this server, before anybody is signed in to it.
    #[serde(skip_serializing)]
    Connect { address: String },
    /// Remember how this server presents itself.
    #[serde(skip_serializing)]
    KeepBranding { address: String, branding: Branding },
    /// Somebody signed in. Keep the login that waits for whoever has this ticket (bale_core::app_session::handover), and open
    /// Bale with it: [`Told::SignInKept`]. The page has it no more, and the host never sees it.
    #[serde(skip_serializing)]
    SignedIn { ticket: u64 },
    /// Show this page under the shell's bar, in the place of the one that is there.
    #[serde(skip_serializing)]
    ShowRoot { root: Root },
    /// The page under the shell's bar takes the focus.
    #[serde(skip_serializing)]
    EnterRoot { entry: RootEntry },
    /// Open a page over the shell.
    #[serde(skip_serializing)]
    OpenOver { page: Over },
    /// The open profile was deleted: ask who is watching.
    #[serde(skip_serializing)]
    ProfileGone { id: String },
    /// What a screen reader finds in the shell's bar. `focused`: the place of the item with focus.
    BarItems {
        items: Vec<BarItem>,
        focused: Option<usize>,
    },
}

/// Something in the shell's bar that takes focus.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct BarItem {
    pub kind: BarItemKind,
    pub name: String,
    /// The tab whose page is under the bar.
    pub selected: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum BarItemKind {
    Tab,
    Avatar,
    /// Of the open menu.
    Row,
}

/// A server that is to be saved.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct NewServer {
    /// What it calls itself.
    pub name: Option<String>,
    /// How it is recognised at another address.
    pub id: Option<String>,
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

#[derive(Clone, Copy, Debug, PartialEq, Deserialize, Serialize)]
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
    Alternative,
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

/// A menu over the page.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Menu {
    pub title: Option<Cow<'static, str>>,
    pub rows: Vec<MenuRow>,
    /// The row that takes focus.
    pub focus: usize,
    /// It was reached from another menu: its title leads back.
    pub drill_in: bool,
    /// Left closes it ([`Told::MenuLeft`]).
    pub closes_on_left: bool,
    /// The button it opens from: left, top, width and height in epx on the page. Such a menu lies over the whole screen,
    /// the shell's bar too. None: under the title line's pills, or at `button`.
    pub anchor: Option<[f32; 4]>,
    /// The button of a title's page that it opens from, by its place in the row; it lies beside it.
    pub button: Option<usize>,
    /// A line stands before this row; 0: before none.
    pub divider_before: usize,
    /// Customize Home's: beside its rows, from this height in epx on the page, and as low as the list allows.
    pub beside_rows: Option<f32>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct MenuRow {
    pub title: String,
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
    /// It can't be chosen, and focus passes it by.
    pub disabled: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The .NET tests hold the host to the same samples (AppPageTests).
    #[test]
    fn what_the_host_says_is_understood() {
        #[derive(Deserialize)]
        struct Samples {
            told: Vec<Told>,
        }
        let samples = include_str!("../tests/data/host.json");
        let Samples { told } = serde_json::from_str(samples).unwrap();
        let expected = [
            Told::FieldText {
                text: "a film ".into(),
            },
            Told::PickFile {
                file: "file".into(),
            },
            Told::Play { start: Some(12.5) },
            Told::Play { start: None },
            Told::Reachability { is_offline: true },
            Told::PageShown,
        ];
        assert_eq!(told, expected);
    }
}
