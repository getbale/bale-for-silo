//! The data of a page of cards, from the server's answer to what `bale_ui.dll` draws and C# asks about
//! (docs/rust-port.md, "Page data"). The exports are in `abi_page.rs`.
//!
//! A [`Page`] never changes: an edit makes a new one that shares the untouched cards.

pub mod address;
mod artwork;
mod badges;
mod card;
pub mod collections;
mod edits;
pub mod grid;
mod grid_json;
pub mod grid_list;
mod hero;
mod landing;
mod landing_json;
mod metadata;
mod ratings;
pub mod rows;
pub mod shelves;
pub mod wire;

use serde::Serialize;
use serde::de::DeserializeOwned;

use landing::{Landing, Layout};
use rows::Row;

/// An opened page. Usable from several threads at once: nothing in it changes. A clone shares the cards.
#[derive(Clone, Debug)]
pub enum Page {
    Landing(Landing),
}

const _: () = {
    const fn shared<T: Send + Sync>() {}
    shared::<Page>();
};

impl Page {
    /// Opens the page `name` from the server's `answer`.
    pub fn open(name: &str, options: &[u8], answer: &[u8]) -> Result<Self, String> {
        let rows = match name {
            "landing.sections" => {
                let options = argument(name, options)?;
                let answer: wire::SectionCollection = wire::read(answer).map_err(in_page(name))?;
                rows::from_sections(answer.sections.unwrap_or_default(), &options)
            }
            "landing.discover" => {
                let options = argument(name, options)?;
                rows::from_recommendations(wire::read(answer).map_err(in_page(name))?, &options)
            }
            _ => return Err(format!("unknown page {name}")),
        };
        Ok(Self::of_rows(rows))
    }

    pub fn of_rows(rows: Vec<Row>) -> Self {
        Self::Landing(Landing {
            rows,
            layout: Layout::Rows,
        })
    }

    pub fn rows(&self) -> &[Row] {
        let Self::Landing(landing) = self;
        &landing.rows
    }

    /// The page with other rows, drawn as its own were.
    pub fn with_rows(&self, rows: Vec<Row>) -> Self {
        let Self::Landing(landing) = self;
        Self::Landing(Landing {
            rows,
            layout: landing.layout,
        })
    }

    /// A grid's page with the cards of its `next` page that it doesn't have yet. Only a grid has one.
    pub fn append(&self, next: &Self) -> Result<Self, String> {
        let (Self::Landing(page), Self::Landing(next)) = (self, next);
        if page.layout != Layout::Grid || next.layout != Layout::Grid {
            return Err("only a grid has a next page".to_owned());
        }
        Ok(self.with_rows(edits::append(&page.rows, &next.rows)))
    }

    /// Answers the question `name` with JSON.
    pub fn call(&self, name: &str, input: &[u8]) -> Result<Vec<u8>, String> {
        let Self::Landing(landing) = self;
        landing
            .answer(name, input)
            .unwrap_or_else(|| Err(format!("unknown question {name}")))
    }

    /// A new page with the edit `name` applied. `other` is a page the edit takes cards from.
    pub fn edit(&self, other: Option<&Self>, name: &str, input: &[u8]) -> Result<Self, String> {
        let Self::Landing(landing) = self;
        let other = other.map(|Self::Landing(other)| other);
        landing
            .edit(other, name, input)
            .unwrap_or_else(|| Err(format!("unknown edit {name}")))
            .map(Self::Landing)
    }
}

fn in_page(name: &str) -> impl Fn(String) -> String {
    move |message| format!("{name}: {message}")
}

/// Reads an argument C# wrote. serde_json's messages quote unexpected input, so only the place is reported.
fn argument<T: DeserializeOwned>(name: &str, input: &[u8]) -> Result<T, String> {
    serde_json::from_slice(input).map_err(|error| {
        let (line, column) = (error.line(), error.column());
        format!("{name}: argument is not valid JSON for this call (line {line}, column {column})")
    })
}

fn answer<I: DeserializeOwned, O: Serialize>(
    name: &str,
    input: &[u8],
    question: impl FnOnce(I) -> O,
) -> Result<Vec<u8>, String> {
    serde_json::to_vec(&question(argument(name, input)?))
        .map_err(|_| format!("{name}: result could not be serialised"))
}

#[cfg(test)]
mod tests;
