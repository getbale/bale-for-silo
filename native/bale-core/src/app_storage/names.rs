//! Every name Bale stores something under, with its type, whose it is and who deletes it. No name is spelled anywhere else.
//!
//! A name with an id, an address or a hash in it is a pattern. Only the pattern may be shown.

/// The type a value has in the store.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Text,
    Whole,
    YesNo,
    Long,
}

/// Whose a value is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Owner {
    Device,
    Server,
    Account,
    Profile,
}

/// What Bale still does with a value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Use {
    Kept,
    /// Read when a saved list of an older layout is taken over, and never written.
    Migration,
    /// Left on devices by an older version. Nobody reads it.
    Retired,
}

/// Who removes a value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Deleted {
    Never,
    /// By its own setting, when that goes back to the default.
    AtDefault,
}

/// A name, or how the names of one kind of value are made: `start`, then `whose`, then `end`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Name {
    pub start: &'static str,
    /// What stands in the middle; empty for a name without one.
    pub whose: &'static str,
    pub end: &'static str,
}

impl Name {
    const fn plain(name: &'static str) -> Self {
        Self::of_each(name, "")
    }

    const fn of_each(start: &'static str, whose: &'static str) -> Self {
        Name {
            start,
            whose,
            end: "",
        }
    }

    /// The name for one server, account or profile.
    pub fn of(&self, whose: &str) -> String {
        format!("{}{whose}{}", self.start, self.end)
    }

    /// As it may be shown.
    pub fn pattern(&self) -> String {
        self.of(self.whose)
    }

    fn fits(&self, name: &str) -> bool {
        if self.whose.is_empty() {
            return name == self.start;
        }
        let rest = name.strip_prefix(self.start);
        rest.and_then(|rest| rest.strip_suffix(self.end))
            .is_some_and(|whose| !whose.is_empty())
    }
}

/// A row of the table.
#[derive(Clone, Copy, Debug)]
pub struct Stored {
    pub name: Name,
    pub kind: Kind,
    pub owner: Owner,
    pub deleted: Deleted,
    pub used: Use,
}

const fn stored(name: Name, kind: Kind, owner: Owner) -> Stored {
    Stored {
        name,
        kind,
        owner,
        deleted: Deleted::Never,
        used: Use::Kept,
    }
}

const fn deleted(row: Stored, deleted: Deleted) -> Stored {
    Stored { deleted, ..row }
}

const fn used(row: Stored, used: Use) -> Stored {
    Stored { used, ..row }
}

pub const DEVICE_ID: Name = Name::plain("DeviceId");
pub const OPEN_PROFILE_AUTOMATICALLY: Name = Name::plain("OpenProfileAutomatically");
pub const REMEMBER_OFFER_ANSWERED: Name = Name::plain("ProfileRememberOfferAnswered");
pub const SDR_WHITE_NITS: Name = Name::plain("SdrWhiteNits");
pub const HARDWARE_DECODING_MODE: Name = Name::plain("HardwareDecodingMode");
pub const CALENDAR_FILTER: Name = Name::plain("calendar.filter");

/// What a server says of itself, by its address. It stays after sign-out, for the sign-in page.
pub const SERVER_NAME: Name = Name::of_each("ServerName.", "<server>");
pub const SERVER_MARK: Name = Name::of_each("ServerMark.", "<server>");
/// Empty: the server was asked and has none.
pub const SERVER_ACCENT: Name = Name::of_each("ServerAccent.", "<server>");
/// How many cards it lets a row have at most. 0: it has no such limit.
pub const SERVER_ROW_LIMIT: Name = Name::of_each("ServerRowLimit.", "<server>");

/// Which login the player's journal belongs to.
pub const PLAYBACK_LOGIN: Name = Name::of_each("PlaybackLogin.", "<account>");

pub const LIBRARY_SCOPE: Name = Name::of_each("ServerScope.", "<account>.<profile>.<tab>");
pub const ACCENT_OVERRIDE: Name = Name::of_each("AccentOverride.", "<profile>");
pub const SHOW_AUDIOBOOKS: Name = Name::of_each("nav.show_audiobooks.", "<hash>");
pub const LIBRARY_BROWSE: Name = Name::of_each("LibraryBrowse.", "<hash>");
pub const LIBRARY_BROWSE_PRESERVE: Name = Name {
    end: ".preserve",
    ..LIBRARY_BROWSE
};
pub const BUFFERING_MODE: Name = Name::of_each("buffering_mode.", "<hash>");
pub const TITLE_ART: Name = Name::of_each("title_art.", "<hash>");
pub const EPISODE_IMAGES: Name = Name::of_each("episode_images.", "<hash>");
pub const SUBTITLES_MATCH_DEVICE: Name = Name::of_each("subtitles_match_device.", "<hash>");

/// The one session of the versions before the list of servers.
pub const LEGACY_SERVER_URL: Name = Name::plain("ServerUrl");
pub const LEGACY_PROFILE_ID: Name = Name::plain("ProfileId");
pub const LEGACY_PROFILE_NAME: Name = Name::plain("ProfileName");
pub const LEGACY_PROFILE_AVATAR: Name = Name::plain("ProfileAvatar");
pub const LEGACY_ACCOUNT_NAME: Name = Name::plain("AccountName");
/// Seconds since 1970.
pub const LEGACY_TOKEN_EXPIRES: Name = Name::plain("AccessTokenExpiresAt");
pub const LEGACY_LIBRARY_SCOPE: Name = Name::of_each("Scope.", "<profile>.<tab>");

/// All settings. The first row that fits a name counts.
pub const SETTINGS: &[Stored] = &[
    stored(DEVICE_ID, Kind::Text, Owner::Device),
    stored(OPEN_PROFILE_AUTOMATICALLY, Kind::YesNo, Owner::Device),
    stored(REMEMBER_OFFER_ANSWERED, Kind::YesNo, Owner::Device),
    deleted(
        stored(SDR_WHITE_NITS, Kind::Whole, Owner::Device),
        Deleted::AtDefault,
    ),
    deleted(
        stored(HARDWARE_DECODING_MODE, Kind::Text, Owner::Device),
        Deleted::AtDefault,
    ),
    stored(CALENDAR_FILTER, Kind::Text, Owner::Device),
    stored(SERVER_NAME, Kind::Text, Owner::Server),
    // Removed when the server says that it has none any more.
    deleted(
        stored(SERVER_MARK, Kind::Text, Owner::Server),
        Deleted::AtDefault,
    ),
    stored(SERVER_ACCENT, Kind::Text, Owner::Server),
    stored(SERVER_ROW_LIMIT, Kind::Whole, Owner::Server),
    stored(PLAYBACK_LOGIN, Kind::Text, Owner::Account),
    stored(LIBRARY_SCOPE, Kind::Text, Owner::Profile),
    deleted(
        stored(ACCENT_OVERRIDE, Kind::Text, Owner::Profile),
        Deleted::AtDefault,
    ),
    stored(SHOW_AUDIOBOOKS, Kind::YesNo, Owner::Profile),
    stored(LIBRARY_BROWSE_PRESERVE, Kind::YesNo, Owner::Profile),
    // Removed when the viewer turns keeping them off.
    deleted(
        stored(LIBRARY_BROWSE, Kind::Text, Owner::Profile),
        Deleted::AtDefault,
    ),
    stored(BUFFERING_MODE, Kind::Text, Owner::Profile),
    stored(TITLE_ART, Kind::Text, Owner::Profile),
    stored(EPISODE_IMAGES, Kind::Text, Owner::Profile),
    stored(SUBTITLES_MATCH_DEVICE, Kind::Text, Owner::Profile),
    used(
        stored(LEGACY_SERVER_URL, Kind::Text, Owner::Device),
        Use::Migration,
    ),
    used(
        stored(LEGACY_PROFILE_ID, Kind::Text, Owner::Device),
        Use::Migration,
    ),
    used(
        stored(LEGACY_PROFILE_NAME, Kind::Text, Owner::Device),
        Use::Migration,
    ),
    used(
        stored(LEGACY_PROFILE_AVATAR, Kind::Text, Owner::Device),
        Use::Migration,
    ),
    used(
        stored(LEGACY_ACCOUNT_NAME, Kind::Text, Owner::Device),
        Use::Migration,
    ),
    used(
        stored(LEGACY_TOKEN_EXPIRES, Kind::Long, Owner::Device),
        Use::Migration,
    ),
    used(
        stored(LEGACY_LIBRARY_SCOPE, Kind::Text, Owner::Profile),
        Use::Migration,
    ),
    used(
        stored(Name::plain("AudioLanguage"), Kind::Text, Owner::Device),
        Use::Retired,
    ),
    used(
        stored(
            Name::plain("debug.layout.margin"),
            Kind::Text,
            Owner::Device,
        ),
        Use::Retired,
    ),
    used(
        stored(Name::plain("debug.layout.text"), Kind::Text, Owner::Device),
        Use::Retired,
    ),
    used(
        stored(Name::plain("Dav1dGpuFilmGrain"), Kind::YesNo, Owner::Device),
        Use::Retired,
    ),
    used(
        stored(
            Name::of_each("HomeSections.", "<hash>"),
            Kind::Text,
            Owner::Profile,
        ),
        Use::Retired,
    ),
];

/// The table's row for a stored setting.
pub fn of_setting(name: &str) -> Option<&'static Stored> {
    SETTINGS.iter().find(|row| row.name.fits(name))
}

/// The vault's resources. The key in each is the account's `credential_key`; all three go with the account.
pub const REFRESH_TOKEN: &str = "Bale.Silo";
pub const ACCESS_TOKEN: &str = "Bale.Silo.Access";
/// The proof of a profile's PIN, never the PIN itself.
pub const PROFILE_PROOF: &str = "Bale.Silo.Profile";

pub const SECRETS: [&str; 3] = [REFRESH_TOKEN, ACCESS_TOKEN, PROFILE_PROOF];

/// Files in the app's private folder.
pub const SERVERS_FILE: &str = "servers.v2.json";
/// The list of the versions with one account for each server. Only read, to take it over.
pub const SERVERS_V1_FILE: &str = "servers.v1.json";
pub const JOURNAL_FILE: &str = "playback.v1.json";
/// Goes with any sign-in that goes.
pub const FILM_SERVERS_FILE: &str = "film-servers.v1.json";
const FILM_SERVERS_PART: &str = "film-servers.v1.part";
/// Written by the log itself (app_log.rs).
const LOG_FILES: [&str; 2] = ["bale.log", "bale.1.log"];

/// Whether Bale writes a file of this name, or left it when it was interrupted while it wrote one.
pub fn is_known_file(name: &str) -> bool {
    let files = [
        SERVERS_FILE,
        SERVERS_V1_FILE,
        JOURNAL_FILE,
        FILM_SERVERS_FILE,
    ];
    let is_file = |file: &&str| {
        name.strip_prefix(file)
            .is_some_and(|rest| rest.is_empty() || rest.ends_with(".tmp"))
    };
    name == FILM_SERVERS_PART || files.iter().chain(&LOG_FILES).any(is_file)
}
