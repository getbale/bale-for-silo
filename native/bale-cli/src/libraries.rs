//! `bale-cli profiles`, `library-collections` and `library-containers`.

use std::collections::HashSet;
use std::io::Write;
use std::time::Instant;

use bale_core::account_calls::profiles;
use bale_core::catalog::rows::is_visible_type;
use bale_core::grid_calls::library_shelves;
use serde::Deserialize;

use crate::container_census::{BestFile, Census};
use crate::failure::{Done, Failure};
use crate::session::Session;

pub fn profiles(session: &Session, out: &mut impl Write) -> Done {
    let acting = session.profile_id();
    for profile in session.profiles()? {
        let marks = [
            (profile.is_primary, "primary"),
            (profile.has_pin, "PIN"),
            (profile.is_child, "child"),
        ];
        let marks = marks.iter().filter(|(is_so, _)| *is_so == Some(true));
        let marks: Vec<&str> = marks.map(|(_, mark)| *mark).collect();
        let acts = if profile.id.is_some() && profile.id == acting {
            "*"
        } else {
            " "
        };
        let (name, id) = (
            profile.name.unwrap_or_default(),
            profile.id.unwrap_or_default(),
        );
        writeln!(out, "{acts} {name} [{id}] {}", marks.join(", "))?;
    }
    Ok(())
}

/// What each library's Collections shows.
pub fn collections(session: &Session, out: &mut impl Write) -> Done {
    let libraries = session.ask(profiles::libraries)?.unwrap_or_default();
    for library in libraries
        .iter()
        .filter(|library| is_visible_type(library.kind.as_deref()))
    {
        let Some(id) = &library.id else {
            continue;
        };
        let shelves = session
            .ask(|api| library_shelves(api, id))
            .map_err(Failure::from);
        let found = match shelves {
            Ok(shelves) => {
                let count: usize = shelves.iter().map(|shelf| shelf.collections.len()).sum();
                format!("{} sections, {count} collections", shelves.len())
            }
            Err(Failure::Said(why)) => why,
            Err(failure) => return Err(failure),
        };
        let name = library.name.as_deref().unwrap_or_default();
        let kind = library.kind.as_deref().unwrap_or_default();
        writeln!(out, "{name} [{kind}]: {found}")?;
    }
    Ok(())
}

/// A page of `GET /api/v2/catalog`, without anything that tells which titles it has.
#[derive(Default, Deserialize)]
struct Catalog {
    items: Option<Vec<Item>>,
    total: Option<i64>,
    page: Option<Position>,
}

#[derive(Deserialize)]
struct Item {
    overlay_summary: Option<BestFile>,
}

#[derive(Deserialize)]
struct Position {
    has_more: Option<bool>,
    next_cursor: Option<String>,
}

pub fn page_limit(words: &[&str]) -> Done<Option<usize>> {
    match words {
        [] => Ok(None),
        [pages] => match pages.parse() {
            Ok(pages) if pages > 0 => Ok(Some(pages)),
            _ => Err(Failure::Usage),
        },
        _ => Err(Failure::Usage),
    }
}

/// Only reads and counts, page after page. `pages`: at most so many of each type, a sample of a large library.
pub fn containers(session: &Session, pages: Option<usize>, out: &mut impl Write) -> Done {
    const KINDS: [&str; 2] = ["movie", "episode"];
    let mut census = Census::default();
    let (began, mut requests) = (Instant::now(), 0);
    for kind in KINDS {
        let mut cursor: Option<String> = None;
        let mut seen = HashSet::new();
        while pages.is_none_or(|pages| seen.len() < pages) {
            let mut query = vec![("source", "query"), ("type", kind), ("limit", "100")];
            query.extend(cursor.as_deref().map(|cursor| ("cursor", cursor)));
            let read = session.ask(|api| api.get::<Option<Catalog>>("/api/v2/catalog", &query))?;
            let read = read.unwrap_or_default();
            requests += 1;
            let (items, took) = (read.items.unwrap_or_default(), began.elapsed().as_millis());
            let (count, total) = (items.len(), read.total.unwrap_or_default());
            eprintln!("{kind}: page {requests} items={count} total={total} ms={took}");
            for item in items {
                census.add(kind, &item.overlay_summary.unwrap_or_default());
            }
            let next = read.page.filter(|page| page.has_more == Some(true));
            let Some(next) = next.and_then(|page| page.next_cursor) else {
                break;
            };
            if !seen.insert(next.clone()) {
                return Err(Failure::said("The catalogue's cursor came twice."));
            }
            cursor = Some(next);
        }
    }
    census.write(&KINDS, out)?;
    let took = began.elapsed().as_millis();
    Ok(writeln!(out, "requests={requests} wall_ms={took}")?)
}
