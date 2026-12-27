//! A read of a grid page that Rust drives itself (native/bale-app): what `catalog::grid_list` asks for, and what it takes.

use serde::Deserialize;

use super::collections::{CollectionsArguments, collections};
use super::source::Source;
use super::{GridAnswer, cards_page};
use crate::api::{Api, ApiError};
use crate::catalog::Page;
use crate::catalog::grid_list::{Ask, Read};
use crate::page_calls::Widths;

/// Where a grid's cards come from.
#[derive(Clone, Debug, PartialEq)]
pub enum Cards {
    Titles {
        source: Source,
        widths: Widths,
    },
    /// A library's Collections, all at once.
    Collections {
        library_id: String,
    },
}

/// Reads the page a list asked for.
pub fn read(api: Api, cards: &Cards, ask: &Ask) -> Result<Read, ApiError> {
    let GridAnswer { facts, page } = match cards {
        Cards::Titles { source, widths } => {
            let after = ask.after.as_ref().map(Deserialize::deserialize);
            // It is this function's own, handed back.
            let after = after.transpose().map_err(|_| ApiError::OtherQuery)?;
            cards_page(api, source, widths, after, ask.shown.as_deref())?
        }
        Cards::Collections { library_id } => {
            let library_id = library_id.clone();
            let shown = ask.shown.clone();
            collections(api, &CollectionsArguments { library_id, shown })?
        }
    };
    let next = facts.next.map(serde_json::to_value).transpose();
    Ok(Read {
        next: next.map_err(|_| ApiError::OtherQuery)?,
        digest: facts.digest,
        page: page.and_then(|page| match page {
            Page::Landing(cards) => Some(cards),
            _ => None,
        }),
        total: facts.total_said,
        total_exact: facts.total_exact,
        library_has_items: facts.library_has_items,
    })
}
