//! Scores as the server names them (`DisplayRating`).

use std::borrow::Cow;

use serde::Serialize;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct DisplayRating {
    pub source: Cow<'static, str>,
    pub name: Cow<'static, str>,
    pub display: String,
}
