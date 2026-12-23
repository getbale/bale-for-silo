//! The Person page's header and the media types it offers (`PersonFeed`, `PersonProfile`; TvPersonDetailViewModel.kt,
//! PersonHeader in TvPersonDetailScreen.kt).

use std::borrow::Cow;

use serde::de::{Deserializer, Error};
use serde::{Deserialize, Serialize};

use crate::api::{Api, ApiError, encoded};
use crate::catalog::address::Resolver;
use crate::catalog::wire::{CatalogPage, Date, Person, UserLibraries, Wire};
use crate::connection_settings::MONTHS;
use crate::dotnet::{
    char_to_upper_invariant, is_letter_or_digit, lower, non_empty, starts_with_ignore_case,
};
use crate::page_calls::{Query, at_once, ends_call, read_answer};

#[derive(Deserialize)]
pub struct ProfileArguments {
    person_id: String,
    #[serde(deserialize_with = "date")]
    today: Date,
}

fn date<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Date, D::Error> {
    let text = Cow::deserialize(deserializer)?;
    Date::text(text).ok_or_else(|| D::Error::custom("not a date"))
}

#[derive(Serialize)]
pub struct Profile {
    id: String,
    name: String,
    /// In place of a photo.
    initials: String,
    photo: Option<String>,
    bio: Option<String>,
    /// Born, died or age, and the birthplace, as they are drawn.
    metadata: Vec<String>,
}

pub fn profile(api: Api, arguments: &ProfileArguments) -> Result<Profile, ApiError> {
    let person_id = arguments.person_id.as_str();
    let path = format!("/api/v2/catalog/people/{}", encoded(person_id));
    let body = api.get_bytes(&path, &[])?;
    if body.is_empty() {
        return Err(ApiError::Invalid("The server returned no person."));
    }
    let person: Person = read_answer(&body)?;
    let photo = Resolver::new(api.server).resolve(person.photo_url.as_deref());
    let name = person.name.as_deref().unwrap_or_default();
    Ok(Profile {
        initials: initials(name),
        name: name.to_owned(),
        photo: photo.map(|photo| photo.url().to_owned()),
        bio: clean_bio(person.bio.as_deref().unwrap_or_default()),
        metadata: metadata(&person, arguments.today),
        id: person.id.unwrap_or_else(|| person_id.to_owned()),
    })
}

fn initials(name: &str) -> String {
    let words = name.split(' ').filter(|word| !word.is_empty());
    let firsts = words.take(2).filter_map(|word| word.chars().next());
    let initials: String = firsts.map(char_to_upper_invariant).collect();
    if initials.is_empty() {
        "?".to_owned()
    } else {
        initials
    }
}

fn metadata(person: &Person, today: Date) -> Vec<String> {
    let mut metadata = Vec::new();
    if let Some(birth) = person.birth_date {
        metadata.push(format!("Born {}", written(birth)));
    }
    let end = person.death_date.unwrap_or(today);
    let age = person.birth_date.and_then(|birth| age(birth, end));
    match (person.death_date, age) {
        (Some(death), Some(age)) => {
            metadata.push(format!("Died {} (age {age})", written(death)));
        }
        (Some(death), None) => metadata.push(format!("Died {}", written(death))),
        (None, Some(age)) => metadata.push(format!("{age} years old")),
        (None, None) => {}
    }
    metadata.extend(non_empty(person.birthplace.as_deref()).map(str::to_owned));
    metadata
}

/// "MMM d, yyyy" in English.
fn written(date: Date) -> String {
    let month = MONTHS[usize::from(date.month) - 1];
    format!("{month} {}, {:04}", date.day, date.year)
}

fn age(birth: Date, end: Date) -> Option<i64> {
    let had_birthday = (end.month, end.day) >= (birth.month, birth.day);
    let age = end.year - birth.year - i64::from(!had_birthday);
    (age >= 0).then_some(age)
}

/// cleanPersonBio strips TMDB's Wikipedia attribution and trailing truncation markers, not genuine sentence punctuation.
fn clean_bio(raw: &str) -> Option<String> {
    const ATTRIBUTION: &str = "Description above from the Wikipedia";
    let mut text = raw.trim();
    let mut starts = text.char_indices().map(|(at, _)| at);
    // The first one counts; at the very start there is no biography before it to keep.
    match starts.find(|&at| starts_with_ignore_case(&text[at..], ATTRIBUTION)) {
        Some(at) if at > 0 => text = text[..at].trim(),
        _ => {}
    }
    if !text.ends_with('…') && !text.ends_with("...") {
        return (!text.is_empty()).then(|| text.to_owned());
    }
    let text = text.trim_end_matches(|c: char| matches!(c, '.' | '…') || c.is_whitespace());
    let last = text.chars().next_back()?;
    let end = if is_letter_or_digit(last) { "." } else { "" };
    Some(format!("{text}{end}"))
}

#[derive(Deserialize)]
pub struct MediaTypesArguments {
    person_id: String,
    show_audiobooks: bool,
}

/// What the types of the page's chips are read from.
enum Probe {
    Libraries,
    Titles(&'static str),
}

enum Found {
    /// None when they aren't known.
    Libraries(Option<Vec<String>>),
    Titles(&'static str, bool),
}

/// The media types to offer, absent for all. Both the viewer's libraries and the person's own titles gate a type; what
/// can't be read hides nothing.
pub fn media_types(
    api: Api,
    arguments: &MediaTypesArguments,
) -> Result<Vec<Option<&'static str>>, ApiError> {
    let mut probes = vec![
        Probe::Libraries,
        Probe::Titles("movie"),
        Probe::Titles("series"),
    ];
    if arguments.show_audiobooks {
        probes.push(Probe::Titles("audiobook"));
    }
    probes.push(Probe::Titles("music"));

    let mut libraries = None;
    let mut types = vec![None];
    let person_id = arguments.person_id.as_str();
    for found in at_once(&probes, |probe| read_probe(api, person_id, probe)) {
        match found? {
            Found::Libraries(found) => libraries = found,
            Found::Titles(media_type, true) => types.push(Some(media_type)),
            Found::Titles(_, false) => {}
        }
    }
    let has_library = |names: [&str; 2]| {
        let libraries = libraries.as_ref();
        libraries.is_none_or(|types| types.iter().any(|kind| names.contains(&kind.as_str())))
    };
    types.retain(|media_type| match media_type {
        Some("audiobook") => has_library(["audiobook", "audiobooks"]),
        Some("music") => has_library(["music", "audio"]),
        _ => true,
    });
    Ok(types)
}

fn read_probe(api: Api, person_id: &str, probe: &Probe) -> Result<Found, ApiError> {
    let mut query = Query(Vec::new());
    let (found, unknown) = match *probe {
        Probe::Libraries => {
            let answer = query.get(api, "/api/v2/user/libraries");
            let answer = answer.and_then(|body| read_answer::<UserLibraries>(&body));
            let types = answer.map(|answer| {
                let libraries = answer.items?.into_iter();
                let kind = |kind: Option<String>| lower(&kind.unwrap_or_default());
                Some(libraries.map(|library| kind(library.kind)).collect())
            });
            (types.map(Found::Libraries), Found::Libraries(None))
        }
        Probe::Titles(media_type) => {
            query.add("source", Some("person"));
            query.add("person_id", Some(person_id));
            query.add("type", Some(media_type));
            query.add("limit", Some("1"));
            let answer = query.get(api, "/api/v2/catalog");
            let answer = answer.and_then(|body| read_answer::<CatalogPage>(&body));
            let has_titles = answer.map(|answer| answer.total != Some(0));
            (
                has_titles.map(|has| Found::Titles(media_type, has)),
                Found::Titles(media_type, true),
            )
        }
    };
    found.or_else(|error| {
        if ends_call(&error) {
            Err(error)
        } else {
            Ok(unknown)
        }
    })
}
