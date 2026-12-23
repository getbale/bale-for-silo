//! People by name: Search's row of them, and the person behind an older cast credit without an id
//! (in C#: `PeopleReference.SearchPeopleAsync`, `ResolveAsync`). A failed lookup finds nobody: it must fail neither the
//! title search nor the detail page. Only a rejected login and the caller's stop end the call.

use std::cmp::Ordering;
use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use crate::api::{Api, ApiError};
use crate::catalog::address::Resolver;
use crate::catalog::wire::{People, Person, SearchCapabilities};
use crate::dotnet::{eq_ignore_case, is_blank, ordinal_cmp, ordinal_ignore_case_cmp};
use crate::page_calls::{Query, at_once, ends_call, read_answer};

/// The TV's row, and what is asked for.
const MOST_PEOPLE: usize = 20;

#[derive(Deserialize)]
pub struct SearchArguments {
    query: String,
    /// "movie", "series", "audiobook" or absent for all.
    #[serde(rename = "type")]
    media_type: Option<String>,
    show_audiobooks: bool,
}

#[derive(Clone, Serialize)]
pub struct FoundPerson {
    id: String,
    name: String,
    photo: Option<String>,
}

#[derive(Deserialize)]
pub struct ResolveArguments {
    name: String,
}

#[derive(Serialize)]
pub struct ResolvedPerson {
    id: Option<String>,
}

pub fn search(api: Api, arguments: &SearchArguments) -> Result<Vec<FoundPerson>, ApiError> {
    let query = arguments.query.trim();
    if query.is_empty() {
        return Ok(Vec::new());
    }
    // SearchPeople.kt gates every lookup on people_media_scope; old servers otherwise leak people outside the viewer's
    // libraries.
    let capabilities = Query(Vec::new()).get(api, "/api/v2/catalog/search/capabilities");
    let capabilities = capabilities.and_then(|body| read_answer::<SearchCapabilities>(&body));
    let is_scoped = unless_ended(capabilities)?.and_then(|answer| answer.people_media_scope);
    if is_scoped != Some(true) {
        return Ok(Vec::new());
    }
    let scopes: &[&str] = match arguments.media_type.as_deref() {
        Some("movie") => &["movie"],
        Some("series") => &["series"],
        Some("audiobook") => &["audiobook"],
        _ if arguments.show_audiobooks => &["video", "audiobook"],
        _ => &["video"],
    };
    let mut lists = Vec::new();
    for found in at_once(scopes, |scope| people(api, query, Some(scope))) {
        lists.extend(unless_ended(found)?.flatten());
    }
    let resolver = Resolver::new(api.server);
    let found = |person: Person| {
        let photo = resolver.resolve(person.photo_url.as_deref());
        Some(FoundPerson {
            id: person.id.filter(|id| !id.is_empty())?,
            name: person.name.unwrap_or_default(),
            photo: photo.map(|photo| photo.url().to_owned()),
        })
    };
    let lists = lists.into_iter();
    let lists = lists.map(|list| list.into_iter().filter_map(found).collect());
    Ok(merge(query, lists.collect()))
}

pub fn resolve(api: Api, arguments: &ResolveArguments) -> Result<ResolvedPerson, ApiError> {
    let name = arguments.name.as_str();
    let mut found = unless_ended(people(api, name, None))?
        .flatten()
        .unwrap_or_default();
    let exact = found
        .iter()
        .position(|person| eq_ignore_case(person.name.as_deref(), name));
    let id = (!found.is_empty()).then(|| found.swap_remove(exact.unwrap_or(0)).id);
    Ok(ResolvedPerson { id: id.flatten() })
}

/// None when there are more than fit: CatalogV2Api.kt refuses a partial answer of this endpoint, which has no pages.
fn people(api: Api, name: &str, scope: Option<&str>) -> Result<Option<Vec<Person>>, ApiError> {
    let mut query = Query(Vec::new());
    query.add("q", Some(name));
    query.add("media_scope", scope);
    query.add("limit", Some(&MOST_PEOPLE.to_string()));
    let answer: People = read_answer(&query.get(api, "/api/v2/catalog/people")?)?;
    let position = answer.page.unwrap_or_default();
    let is_partial = position.has_more == Some(true) || !is_blank(position.next_cursor.as_deref());
    Ok((!is_partial).then(|| answer.items.unwrap_or_default()))
}

fn unless_ended<T>(result: Result<T, ApiError>) -> Result<Option<T>, ApiError> {
    match result {
        Ok(value) => Ok(Some(value)),
        Err(error) if ends_call(&error) => Err(error),
        Err(_) => Ok(None),
    }
}

/// SearchPeople.kt keeps a single scope's server ranking; several scopes rank exact names, then name and numeric person
/// id, each person once.
fn merge(query: &str, mut lists: Vec<Vec<FoundPerson>>) -> Vec<FoundPerson> {
    let mut people = if lists.len() == 1 {
        lists.remove(0)
    } else {
        let mut seen = HashSet::new();
        let mut people: Vec<_> = lists.into_iter().flatten().collect();
        people.retain(|person| seen.insert(person.id.clone()));
        people.sort_by(|a, b| rank(query, a, b));
        people
    };
    people.truncate(MOST_PEOPLE);
    people
}

fn rank(query: &str, a: &FoundPerson, b: &FoundPerson) -> Ordering {
    let is_other = |person: &FoundPerson| !eq_ignore_case(Some(person.name.trim()), query);
    let number = |person: &FoundPerson| {
        let is_number = person.id.bytes().all(|b| b.is_ascii_digit());
        let number = is_number.then(|| person.id.parse().ok()).flatten();
        number.unwrap_or(i64::MAX)
    };
    is_other(a)
        .cmp(&is_other(b))
        .then_with(|| ordinal_ignore_case_cmp(Some(&a.name), Some(&b.name)))
        .then_with(|| number(a).cmp(&number(b)))
        .then_with(|| ordinal_cmp(Some(&a.id), Some(&b.id)))
}
