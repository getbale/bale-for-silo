//! What Bale reads of the server's answers, read as the generated API client (Kiota) reads them: an unknown field is
//! ignored; a field that is missing, null or of another JSON type counts as absent. Where that client would throw (a
//! fraction in an integer field, an entry of `items` that is not an object), the one field or entry counts as absent
//! too: one odd field must never cost the page.

mod repair;

use std::borrow::Cow;
use std::fmt;
use std::marker::PhantomData;

use serde::de::{Deserializer, Error, IgnoredAny, MapAccess, SeqAccess, Visitor};
use serde::{Deserialize, Serialize, Serializer};

use crate::models::SubtitleTrackSignature;

/// A type that can say what each kind of JSON value means to it; everything it doesn't take is absent.
pub trait Wire: Sized {
    /// A value of a kind it doesn't take.
    fn other() -> Option<Self> {
        None
    }

    fn text(_: Cow<'_, str>) -> Option<Self> {
        Self::other()
    }

    fn boolean(_: bool) -> Option<Self> {
        Self::other()
    }

    fn integer(_: i64) -> Option<Self> {
        Self::other()
    }

    fn real(_: f64) -> Option<Self> {
        Self::other()
    }

    fn array<'de, A: SeqAccess<'de>>(mut entries: A) -> Result<Option<Self>, A::Error> {
        while entries.next_element::<IgnoredAny>()?.is_some() {}
        Ok(Self::other())
    }

    fn object<'de, A: MapAccess<'de>>(mut fields: A) -> Result<Option<Self>, A::Error> {
        while fields.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
        Ok(Self::other())
    }
}

/// One JSON value read as `T`.
enum Slot<T> {
    Null,
    Read(Option<T>),
}

impl<'de, T: Wire> Deserialize<'de> for Slot<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(SlotVisitor(PhantomData))
    }
}

struct SlotVisitor<T>(PhantomData<T>);

impl<'de, T: Wire> Visitor<'de> for SlotVisitor<T> {
    type Value = Slot<T>;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("any JSON value")
    }

    fn visit_unit<E: Error>(self) -> Result<Slot<T>, E> {
        Ok(Slot::Null)
    }

    fn visit_bool<E: Error>(self, value: bool) -> Result<Slot<T>, E> {
        Ok(Slot::Read(T::boolean(value)))
    }

    fn visit_i64<E: Error>(self, value: i64) -> Result<Slot<T>, E> {
        Ok(Slot::Read(T::integer(value)))
    }

    fn visit_u64<E: Error>(self, value: u64) -> Result<Slot<T>, E> {
        Ok(Slot::Read(match i64::try_from(value) {
            Ok(value) => T::integer(value),
            Err(_) => T::real(value as f64),
        }))
    }

    fn visit_f64<E: Error>(self, value: f64) -> Result<Slot<T>, E> {
        Ok(Slot::Read(T::real(value)))
    }

    fn visit_str<E: Error>(self, value: &str) -> Result<Slot<T>, E> {
        Ok(Slot::Read(T::text(Cow::Borrowed(value))))
    }

    fn visit_string<E: Error>(self, value: String) -> Result<Slot<T>, E> {
        Ok(Slot::Read(T::text(Cow::Owned(value))))
    }

    fn visit_seq<A: SeqAccess<'de>>(self, entries: A) -> Result<Slot<T>, A::Error> {
        T::array(entries).map(Slot::Read)
    }

    fn visit_map<A: MapAccess<'de>>(self, fields: A) -> Result<Slot<T>, A::Error> {
        T::object(fields).map(Slot::Read)
    }
}

impl Wire for String {
    fn text(value: Cow<'_, str>) -> Option<Self> {
        Some(value.into_owned())
    }
}

impl Wire for bool {
    fn boolean(value: bool) -> Option<Self> {
        Some(value)
    }
}

impl Wire for i64 {
    fn integer(value: i64) -> Option<Self> {
        Some(value)
    }

    fn real(value: f64) -> Option<Self> {
        // serde_json reads "-0" as a double.
        (value == 0.0 && value.is_sign_negative()).then_some(0)
    }
}

impl Wire for f64 {
    fn integer(value: i64) -> Option<Self> {
        Some(value as f64)
    }

    fn real(value: f64) -> Option<Self> {
        Some(value)
    }
}

/// Entries that can't be read are left out.
impl<T: Wire> Wire for Vec<T> {
    fn array<'de, A: SeqAccess<'de>>(mut entries: A) -> Result<Option<Self>, A::Error> {
        let mut read = Vec::new();
        while let Some(entry) = entries.next_element::<Slot<T>>()? {
            if let Slot::Read(Some(entry)) = entry {
                read.push(entry);
            }
        }
        Ok(Some(read))
    }
}

/// A list for a reader that has to notice what is missing: an entry that can't be read stays, without any field, and
/// anything else in the list's place is an empty one, as for the generated client.
#[derive(Debug)]
pub struct Every<T>(pub Vec<T>);

impl<T> From<Every<T>> for Vec<T> {
    fn from(entries: Every<T>) -> Self {
        entries.0
    }
}

impl<T: Wire + Default> Wire for Every<T> {
    fn other() -> Option<Self> {
        Some(Self(Vec::new()))
    }

    fn array<'de, A: SeqAccess<'de>>(mut entries: A) -> Result<Option<Self>, A::Error> {
        let mut read = Vec::new();
        while let Some(entry) = entries.next_element::<Slot<T>>()? {
            read.push(match entry {
                Slot::Read(Some(entry)) => entry,
                Slot::Read(None) | Slot::Null => T::default(),
            });
        }
        Ok(Some(Self(read)))
    }
}

/// Reads a type with these fields, every one optional, from a server object. A repeated field's last value counts, but
/// null never replaces one, as in the generated client.
macro_rules! wire_fields {
    ($name:ident { $($field:ident = $key:literal: $kind:ty,)* }) => {
        impl Wire for $name {
            fn object<'de, A: MapAccess<'de>>(mut fields: A) -> Result<Option<Self>, A::Error> {
                #[allow(non_camel_case_types)]
                enum Field { $($field,)* Unknown }

                impl<'de> Deserialize<'de> for Field {
                    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                        struct Name;
                        impl Visitor<'_> for Name {
                            type Value = Field;

                            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                                formatter.write_str("a field name")
                            }

                            fn visit_str<E: Error>(self, name: &str) -> Result<Field, E> {
                                Ok(match name {
                                    $($key => Field::$field,)*
                                    _ => Field::Unknown,
                                })
                            }
                        }
                        deserializer.deserialize_identifier(Name)
                    }
                }

                // Names every field, so a type can't have one that is never read.
                let mut read = Self { $($field: None,)* };
                while let Some(field) = fields.next_key::<Field>()? {
                    match field {
                        $(Field::$field => if let Slot::Read(value) = fields.next_value::<Slot<$kind>>()? {
                            read.$field = value.map(From::from);
                        },)*
                        Field::Unknown => {
                            fields.next_value::<IgnoredAny>()?;
                        }
                    }
                }
                Ok(Some(read))
            }
        }
    };
}

/// A server object with the fields in use, read as `wire_fields!` says.
macro_rules! wire_object {
    ($(#[$doc:meta])* $name:ident { $($field:ident = $key:literal: $kind:ty,)* }) => {
        $(#[$doc])*
        #[derive(Debug, Default)]
        pub struct $name {
            $(pub $field: Option<$kind>,)*
        }

        wire_fields! { $name { $($field = $key: $kind,)* } }
    };
}

// After the macros they use.
pub mod files;
pub mod requests;

wire_object! {
    /// GET /home/sections and /library/{id}/sections (`SectionCollection`).
    SectionCollection {
        sections = "sections": Vec<Section>,
    }
}

wire_object! {
    Section {
        id = "id": String,
        title = "title": String,
        section_type = "section_type": String,
        library_id = "library_id": String,
        featured = "featured": bool,
        item_limit = "item_limit": i64,
        total_count = "total_count": i64,
        customized = "customized": bool,
        is_custom = "is_custom": bool,
        items = "items": Vec<CatalogItem>,
        collections = "collections": Vec<SectionCollectionCard>,
    }
}

wire_object! {
    /// GET /recommendations/discover (`RecommendationRowCollection`).
    RecommendationRowCollection {
        items = "items": Vec<RecommendationRow>,
    }
}

wire_object! {
    RecommendationRow {
        key = "key": String,
        title = "title": String,
        kind = "kind": String,
        items = "items": Vec<CatalogItem>,
    }
}

wire_object! {
    CatalogItem {
        content_id = "content_id": String,
        kind = "type": String,
        title = "title": String,
        overview = "overview": String,
        year = "year": i64,
        runtime = "runtime": i64,
        duration_seconds = "duration_seconds": f64,
        position_seconds = "position_seconds": f64,
        progress_updated_at = "progress_updated_at": Stamp,
        item_source = "item_source": String,
        play_content_id = "play_content_id": String,
        series_id = "series_id": String,
        series_title = "series_title": String,
        poster_url = "poster_url": String,
        backdrop_url = "backdrop_url": String,
        logo_url = "logo_url": String,
        series_poster_url = "series_poster_url": String,
        series_backdrop_url = "series_backdrop_url": String,
        poster_is_episode_still = "poster_is_episode_still": bool,
        backdrop_is_episode_still = "backdrop_is_episode_still": bool,
        content_rating = "content_rating": String,
        advisory_age = "advisory_age": i64,
        release_date = "release_date": Date,
        genres = "genres": Vec<String>,
        rating_imdb = "rating_imdb": f64,
        rating_tmdb = "rating_tmdb": f64,
        rating_rt_critic = "rating_rt_critic": i64,
        rating_rt_audience = "rating_rt_audience": i64,
        original_language = "original_language": String,
        studios = "studios": Vec<String>,
        networks = "networks": Vec<String>,
        show_status = "show_status": String,
        availability = "availability": CatalogAvailability,
        overlay_summary = "overlay_summary": CatalogItemOverlay,
        user_state = "user_state": CatalogItemUserState,
    }
}

wire_object! {
    CatalogItemOverlay {
        resolution = "resolution": String,
        hdr = "hdr": String,
        audio = "audio": String,
        audio_channels = "audio_channels": String,
        video_codec = "video_codec": String,
        container = "container": String,
        aspect_ratio = "aspect_ratio": String,
        release_type = "release_type": String,
        edition = "edition": String,
        multi_audio = "multi_audio": bool,
        multi_sub = "multi_sub": bool,
    }
}

wire_object! {
    CatalogItemUserState {
        played = "played": bool,
        in_watchlist = "in_watchlist": bool,
        is_favorite = "is_favorite": bool,
        watched_count = "watched_count": i64,
        unplayed_count = "unplayed_count": i64,
    }
}

wire_object! {
    CatalogAvailability {
        have = "have": i64,
        total = "total": i64,
    }
}

wire_object! {
    /// GET /catalog/items/{id}, without its files (files.rs).
    CatalogItemDetail {
        content_id = "content_id": String,
        kind = "type": String,
        title = "title": String,
        series_id = "series_id": String,
        series_title = "series_title": String,
        season_number = "season_number": i64,
        episode_number = "episode_number": i64,
        season_count = "season_count": i64,
        play_content_id = "play_content_id": String,
        play_season_number = "play_season_number": i64,
        tagline = "tagline": String,
        overview = "overview": String,
        year = "year": i64,
        runtime = "runtime": i64,
        duration_seconds = "duration_seconds": f64,
        content_rating = "content_rating": String,
        poster_url = "poster_url": String,
        backdrop_url = "backdrop_url": String,
        logo_url = "logo_url": String,
        series_poster_url = "series_poster_url": String,
        series_backdrop_url = "series_backdrop_url": String,
        genres = "genres": Vec<String>,
        studios = "studios": Vec<String>,
        networks = "networks": Vec<String>,
        countries = "countries": Vec<String>,
        air_date = "air_date": Date,
        release_date = "release_date": Date,
        first_air_date = "first_air_date": Date,
        last_air_date = "last_air_date": Date,
        ratings = "ratings": Vec<CatalogRating>,
        rating_imdb = "rating_imdb": f64,
        rating_tmdb = "rating_tmdb": f64,
        cast = "cast": Vec<CastCredit>,
        crew = "crew": Vec<CrewCredit>,
        extras = "extras": Vec<ItemExtra>,
        videos = "videos": Vec<ItemVideo>,
        overlay_summary = "overlay_summary": CatalogItemOverlay,
        user_state = "user_state": CatalogItemUserState,
        user_data = "user_data": WatchRollup,
        effective_subtitle_language = "effective_subtitle_language": String,
        effective_subtitle_mode = "effective_subtitle_mode": String,
        effective_show_forced_subtitles = "effective_show_forced_subtitles": bool,
        effective_subtitle_track_signature = "effective_subtitle_track_signature": SubtitleTrackSignature,
    }
}

wire_object! {
    /// The part of the same answer that chooses a Calendar card's art.
    ArtDetail {
        kind = "type": String,
        poster_url = "poster_url": String,
        backdrop_url = "backdrop_url": String,
        logo_url = "logo_url": String,
        series_backdrop_url = "series_backdrop_url": String,
        poster_is_episode_still = "poster_is_episode_still": bool,
        backdrop_is_episode_still = "backdrop_is_episode_still": bool,
        position_seconds = "position_seconds": f64,
        user_state = "user_state": CatalogItemUserState,
        user_data = "user_data": WatchRollup,
    }
}

wire_object! {
    RatingsCapability {
        state = "state": String,
        sources = "sources": Vec<RatingSource>,
    }
}

wire_object! {
    RatingSource {
        source = "source": String,
    }
}

wire_object! {
    CatalogRating {
        source = "source": String,
        name = "name": String,
        display = "display": String,
    }
}

wire_object! {
    CastCredit {
        name = "name": String,
        character = "character": String,
        order = "order": i64,
        person_id = "person_id": String,
        photo_url = "photo_url": String,
    }
}

wire_object! {
    CrewCredit {
        name = "name": String,
        job = "job": String,
    }
}

wire_object! {
    /// `ItemExtraInfo`: a file beside the title's own, such as a trailer.
    ItemExtra {
        content_id = "content_id": String,
        file_id = "file_id": i64,
        title = "title": String,
        kind = "kind": String,
        duration_seconds = "duration_seconds": i64,
        still_url = "still_url": String,
    }
}

wire_object! {
    /// `ItemVideoInfo`: a video on another site.
    ItemVideo {
        site = "site": String,
        site_key = "site_key": String,
        name = "name": String,
        kind = "kind": String,
    }
}

wire_object! {
    /// The viewer's progress in a title; the counts are a season's.
    WatchRollup {
        played = "played": bool,
        is_in_progress = "is_in_progress": bool,
        position_seconds = "position_seconds": f64,
        duration_seconds = "duration_seconds": f64,
        last_file_id = "last_file_id": String,
        last_edition_key = "last_edition_key": String,
        watched_count = "watched_count": i64,
        unplayed_count = "unplayed_count": i64,
    }
}

wire_object! {
    /// GET /catalog/series/{id}/seasons (`SeasonCollection`).
    Seasons {
        items = "items": Vec<Season>,
    }
}

wire_object! {
    Season {
        content_id = "content_id": String,
        season_number = "season_number": i64,
        episode_count = "episode_count": i64,
        is_specials = "is_specials": bool,
        user_data = "user_data": WatchRollup,
    }
}

wire_object! {
    /// GET /catalog/series/{id}/seasons/{number}/episodes (`EpisodeCollection`).
    Episodes {
        items = "items": Vec<Episode>,
    }
}

wire_object! {
    Episode {
        content_id = "content_id": String,
        episode_number = "episode_number": i64,
        episode_number_end = "episode_number_end": i64,
        spanned_episodes = "spanned_episodes": Vec<SpannedEpisode>,
        title = "title": String,
        overview = "overview": String,
        still_url = "still_url": String,
        // False: `still_url` is its series' art. Older servers do not say.
        still_is_episode_still = "still_is_episode_still": bool,
        air_date = "air_date": Date,
        runtime = "runtime": i64,
        user_data = "user_data": WatchRollup,
    }
}

wire_object! {
    SpannedEpisode {
        content_id = "content_id": String,
        episode_number = "episode_number": i64,
        title = "title": String,
        overview = "overview": String,
    }
}

wire_fields! {
    SubtitleTrackSignature {
        source = "source": String,
        language = "language": String,
        codec = "codec": String,
        label = "label": String,
        forced = "forced": bool,
        hearing_impaired = "hearing_impaired": bool,
    }
}

wire_object! {
    SectionCollectionCard {
        id = "id": String,
        source = "source": CollectionSource,
        library_id = "library_id": String,
        creator_profile_id = "creator_profile_id": String,
        title = "title": String,
        poster_url = "poster_url": String,
        backdrop_url = "backdrop_url": String,
    }
}

wire_object! {
    /// GET /catalog/items/{id}/collections (`CatalogItemCollections`).
    ItemCollections {
        items = "items": Vec<SectionCollectionCard>,
        preview_items = "preview_items": Vec<CatalogItem>,
    }
}

wire_object! {
    /// GET /catalog, POST /catalog/query (`CatalogBrowseCollection`), GET /history and GET /recommendations/similar/{id}.
    CatalogPage {
        items = "items": Vec<CatalogItem>,
        total = "total": i64,
        total_exact = "total_exact": bool,
        page = "page": PagePosition,
    }
}

wire_object! {
    PagePosition {
        has_more = "has_more": bool,
        next_cursor = "next_cursor": String,
    }
}

wire_object! {
    /// GET /library/{id}/collections (`LibraryCollectionTab`).
    LibraryCollections {
        groups = "groups": Vec<LibraryCollectionGroup>,
        ungrouped = "ungrouped": LibraryCollectionGroup,
        // From servers without groups.
        collections = "collections": Vec<LibraryCollectionCard>,
    }
}

wire_object! {
    LibraryCollectionGroup {
        name = "name": String,
        kind = "kind": String,
        sort_order = "sort_order": i64,
        collections = "collections": Vec<LibraryCollectionCard>,
    }
}

wire_object! {
    LibraryCollectionCard {
        id = "id": String,
        title = "title": String,
        poster_url = "poster_url": String,
    }
}

wire_object! {
    /// GET /catalog/search/capabilities.
    SearchCapabilities {
        people_media_scope = "people_media_scope": bool,
        item_collections = "item_collections": bool,
    }
}

wire_object! {
    /// GET /catalog/people (`PersonCollection`).
    People {
        items = "items": Vec<Person>,
        page = "page": PagePosition,
    }
}

wire_object! {
    /// GET /catalog/people/{id}, and an entry of the list, which has only the first three.
    Person {
        id = "id": String,
        name = "name": String,
        photo_url = "photo_url": String,
        bio = "bio": String,
        birth_date = "birth_date": Date,
        death_date = "death_date": Date,
        birthplace = "birthplace": String,
    }
}

wire_object! {
    /// GET /catalog/filters.
    CatalogFilters {
        genres = "genres": Vec<String>,
        content_ratings = "content_ratings": Vec<String>,
        studios = "studios": Vec<String>,
        networks = "networks": Vec<String>,
        countries = "countries": Vec<String>,
        original_languages = "original_languages": Vec<String>,
        authors = "authors": Vec<String>,
        narrators = "narrators": Vec<String>,
        series = "series": Vec<String>,
        technical = "technical": CatalogTechnicalFilters,
    }
}

wire_object! {
    CatalogTechnicalFilters {
        resolutions = "resolutions": Vec<String>,
        audio_languages = "audio_languages": Vec<String>,
        subtitle_languages = "subtitle_languages": Vec<String>,
    }
}

wire_object! {
    /// GET /user/libraries (`UserLibraryCollection`).
    UserLibraries {
        items = "items": Vec<UserLibrary>,
    }
}

wire_object! {
    UserLibrary {
        id = "id": String,
        kind = "type": String,
    }
}

wire_object! {
    /// GET /calendar (`Calendar`).
    Calendar {
        events = "events": Every<CalendarDay>,
    }
}

wire_object! {
    /// The server's own grouping by the viewer's local days.
    CalendarDay {
        date = "date": Date,
        items = "items": Every<CalendarEvent>,
    }
}

wire_object! {
    CalendarEvent {
        content_id = "content_id": String,
        kind = "type": String,
        title = "title": String,
        series_id = "series_id": String,
        season_number = "season_number": i64,
        episode_number = "episode_number": i64,
        watched = "watched": bool,
        badges = "badges": Vec<String>,
        air_at = "air_at": Moment,
        air_time = "air_time": String,
        poster_url = "poster_url": String,
    }
}

/// `SectionCollectionCard_source`: a server collection or a personal one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CollectionSource {
    Library,
    User,
}

impl Wire for CollectionSource {
    fn text(value: Cow<'_, str>) -> Option<Self> {
        // The generated client reads names without case or surrounding space.
        let name = value.trim();
        if name.eq_ignore_ascii_case("library") {
            Some(Self::Library)
        } else if name.eq_ignore_ascii_case("user") {
            Some(Self::User)
        } else {
            None
        }
    }
}

/// A calendar date (`2024-05-06`; a time after it is not looked at).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Date {
    pub year: i64,
    pub month: u8,
    pub day: u8,
}

impl fmt::Display for Date {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self { year, month, day } = self;
        write!(formatter, "{year:04}-{month:02}-{day:02}")
    }
}

impl Serialize for Date {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

/// In what C# sends.
impl<'de> Deserialize<'de> for Date {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = Cow::deserialize(deserializer)?;
        Self::text(text).ok_or_else(|| D::Error::custom("not a date"))
    }
}

impl Wire for Date {
    fn text(value: Cow<'_, str>) -> Option<Self> {
        let value = value.trim();
        let (date, rest) = Date::parse(value)?;
        (rest.is_empty() || rest.starts_with(['T', 't', ' '])).then_some(date)
    }
}

impl Date {
    /// "2026-01-31" at the start of `text`, and what follows it.
    pub fn parse(text: &str) -> Option<(Self, &str)> {
        let (year, rest) = digits(text, 4)?;
        let (month, rest) = digits(rest.strip_prefix('-')?, 2)?;
        let (day, rest) = digits(rest.strip_prefix('-')?, 2)?;
        let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
        let last = match month {
            2 if leap => 29,
            2 => 28,
            4 | 6 | 9 | 11 => 30,
            _ => 31,
        };
        let valid = year >= 1 && (1..=12).contains(&month) && (1..=last).contains(&day);
        valid.then_some((
            Self {
                year,
                month: month as u8,
                day: day as u8,
            },
            rest,
        ))
    }

    /// Days since 1970-01-01 (proleptic Gregorian).
    pub fn days(self) -> i64 {
        let (month, day) = (i64::from(self.month), i64::from(self.day));
        // Years that begin in March put the leap day last.
        let year = if month <= 2 { self.year - 1 } else { self.year };
        let day_of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
        year * 365 + year / 4 - year / 100 + year / 400 + day_of_year - 719_468
    }
}

/// A point in time: the server's own text, which goes back to it unchanged, and the instant two of them are compared
/// by, in .NET's 100 ns steps.
#[derive(Clone, Debug)]
pub struct Stamp {
    pub text: String,
    instant: i64,
}

impl Stamp {
    /// Ticks since 1970.
    pub fn instant(&self) -> i64 {
        self.instant
    }
}

impl PartialEq for Stamp {
    fn eq(&self, other: &Self) -> bool {
        self.instant == other.instant
    }
}

impl Wire for Stamp {
    fn text(value: Cow<'_, str>) -> Option<Self> {
        // Without an offset both sides of a comparison miss it alike.
        let (ticks, offset) = date_and_time(value.trim())?;
        Some(Self {
            text: value.into_owned(),
            instant: ticks - offset.unwrap_or(0) * TICKS_PER_MINUTE,
        })
    }
}

/// A point in time to show on the viewer's clock.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Moment {
    /// Unix seconds.
    Instant(i64),
    /// Without an offset, .NET takes a time for one on this device's own clock.
    Local { hour: u32, minute: u32 },
}

impl Wire for Moment {
    fn text(value: Cow<'_, str>) -> Option<Self> {
        let value = value.trim();
        if let Some((_, "")) = Date::parse(value) {
            return Some(Self::Local { hour: 0, minute: 0 });
        }
        let (ticks, offset) = date_and_time(value)?;
        Some(match offset {
            Some(offset) => {
                Self::Instant((ticks - offset * TICKS_PER_MINUTE).div_euclid(TICKS_PER_SECOND))
            }
            None => {
                let minute = ticks.div_euclid(TICKS_PER_MINUTE).rem_euclid(1440) as u32;
                Self::Local {
                    hour: minute / 60,
                    minute: minute % 60,
                }
            }
        })
    }
}

const TICKS_PER_SECOND: i64 = 10_000_000;
const TICKS_PER_MINUTE: i64 = 60 * TICKS_PER_SECOND;

/// RFC 3339, the seconds and the offset optional: what the text's own clock shows, in ticks since 1970, and that
/// clock's offset in minutes.
fn date_and_time(text: &str) -> Option<(i64, Option<i64>)> {
    let (date, rest) = Date::parse(text)?;
    let (hour, rest) = digits(rest.strip_prefix(['T', 't', ' '])?, 2)?;
    let (minute, mut rest) = digits(rest.strip_prefix(':')?, 2)?;
    let mut second = 0;
    let mut ticks = 0;
    if let Some(after) = rest.strip_prefix(':') {
        (second, rest) = digits(after, 2)?;
        if let Some(fraction) = rest.strip_prefix('.') {
            let end = fraction
                .find(|c: char| !c.is_ascii_digit())
                .unwrap_or(fraction.len());
            // .NET drops what is finer than a tick.
            ticks = format!("{:0<7}", &fraction[..end.min(7)]).parse().ok()?;
            rest = &fraction[end..];
        }
    }
    let offset = match rest.as_bytes().first() {
        None => None,
        Some(b'Z' | b'z') if rest.len() == 1 => Some(0),
        Some(sign @ (b'+' | b'-')) => {
            let (hours, after) = digits(&rest[1..], 2)?;
            let (minutes, after) = digits(after.strip_prefix(':').unwrap_or(after), 2)?;
            let offset = hours * 60 + minutes;
            if !after.is_empty() || minutes > 59 || offset > 14 * 60 {
                return None;
            }
            Some(if *sign == b'-' { -offset } else { offset })
        }
        Some(_) => return None,
    };
    // Hour 24 is the end of the day, as .NET 11 reads it.
    let end_of_day = hour == 24 && minute == 0 && second == 0 && ticks == 0;
    if (hour > 23 && !end_of_day) || minute > 59 || second > 59 {
        return None;
    }
    let minutes = date.days() * 1440 + hour * 60 + minute;
    let ticks = minutes * TICKS_PER_MINUTE + second * TICKS_PER_SECOND + ticks;
    Some((ticks, offset))
}

/// Exactly `count` ASCII digits at the start of `text`, and what follows them.
fn digits(text: &str, count: usize) -> Option<(i64, &str)> {
    let (number, rest) = text.split_at_checked(count)?;
    let all_digits = number.bytes().all(|b| b.is_ascii_digit());
    all_digits.then(|| number.parse().ok().map(|number| (number, rest)))?
}

/// `json` without the values no Rust type can hold: half a surrogate pair, a number beyond any double.
pub fn readable(json: &[u8]) -> Cow<'_, [u8]> {
    repair::blank_unreadable(json).map_or(Cow::Borrowed(json), Cow::Owned)
}

/// Reads a whole answer. An empty body, null, or anything but an object is an answer without fields, as for the
/// generated client; text that isn't JSON is an error.
pub fn read<T: Wire + Default>(answer: &[u8]) -> Result<T, String> {
    if answer.is_empty() {
        return Ok(T::default());
    }
    let slot = serde_json::from_slice::<Slot<T>>(answer).or_else(|error| {
        // A value no Rust type can hold (half a surrogate pair, a number beyond any double) stops serde_json for good.
        repair::blank_unreadable(answer)
            .ok_or(())
            .and_then(|repaired| serde_json::from_slice(&repaired).map_err(drop))
            // serde_json's own message quotes the input.
            .map_err(|()| {
                let (line, column) = (error.line(), error.column());
                format!("the answer is not valid JSON (line {line}, column {column})")
            })
    })?;
    Ok(match slot {
        Slot::Read(Some(value)) => value,
        Slot::Read(None) | Slot::Null => T::default(),
    })
}

#[cfg(test)]
mod tests;
