//! A page's data, opened, asked and edited by names with JSON: how the recorded tests ask it.

use std::sync::Arc;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use super::landing::Landing;
use super::rows::{self, Row};
use super::title::Title;
use super::wire;
use crate::calendar_calls::Month;

/// An opened page.
#[derive(Debug)]
pub(crate) enum Page {
    Landing(Landing),
    Title(Arc<Title>),
    Calendar(Month),
}

#[derive(Deserialize)]
struct TitleOptions {
    server: String,
}

impl Page {
    /// Opens the page `name` from the server's `answer`.
    pub fn open(name: &str, options: &[u8], answer: &[u8]) -> Result<Self, String> {
        let rows = match name {
            "title" => {
                let options: TitleOptions = argument(name, options)?;
                let title = Title::read(answer, &options.server).map_err(in_page(name))?;
                return Ok(Self::Title(Arc::new(title)));
            }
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
        Self::Landing(Landing::of_rows(rows))
    }

    /// Answers the question `name` with JSON.
    pub fn call(&self, name: &str, input: &[u8]) -> Result<Vec<u8>, String> {
        let answer = match self {
            Self::Landing(landing) => landing.answer(name, input),
            Self::Title(title) => title.answer(name, input),
            Self::Calendar(month) => month.answer(name, input),
        };
        answer.unwrap_or_else(|| Err(format!("unknown question {name}")))
    }

    /// A new page with the edit `name` applied.
    pub fn edit(&self, name: &str, input: &[u8]) -> Result<Self, String> {
        let edited = match self {
            Self::Calendar(month) => month
                .edit(name, input)
                .map(|edited| edited.map(Self::Calendar)),
            _ => None,
        };
        edited.unwrap_or_else(|| Err(format!("unknown edit {name}")))
    }
}

fn in_page(name: &str) -> impl Fn(String) -> String {
    move |message| format!("{name}: {message}")
}

/// Reads a call's argument. serde_json's messages quote unexpected input, so only the place is reported.
pub(crate) fn argument<T: DeserializeOwned>(name: &str, input: &[u8]) -> Result<T, String> {
    serde_json::from_slice(input).map_err(|error| {
        let (line, column) = (error.line(), error.column());
        format!("{name}: argument is not valid JSON for this call (line {line}, column {column})")
    })
}

pub(crate) fn answer<I: DeserializeOwned, O: Serialize>(
    name: &str,
    input: &[u8],
    question: impl FnOnce(I) -> O,
) -> Result<Vec<u8>, String> {
    serde_json::to_vec(&question(argument(name, input)?))
        .map_err(|_| format!("{name}: result could not be serialised"))
}
