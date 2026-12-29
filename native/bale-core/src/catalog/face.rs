//! What a card shows wherever it is drawn.

use std::borrow::Cow;

use serde::Serialize;

use super::badges::Badge;
use super::card::Card;

#[derive(Serialize)]
pub struct Face<'a> {
    pub id: Cow<'a, str>,
    pub title: Cow<'a, str>,
    /// What Narrator reads.
    pub name: Cow<'a, str>,
    pub picture: Option<&'a str>,
    pub progress: Option<f64>,
    pub watched: bool,
    pub episodes_left: Option<i64>,
    pub badges: Vec<Badge>,
}

impl<'a> Face<'a> {
    pub fn new(card: &'a Card, badges: Vec<Badge>) -> Self {
        let picture = card.image.as_ref().map(|image| image.key());
        Self {
            progress: card.progress.filter(|&progress| progress > 0.0),
            watched: card.played,
            episodes_left: card.episodes_left.filter(|_| !card.played),
            badges,
            ..Self::plain(&*card.content_id, &*card.title, picture)
        }
    }

    /// A card that says nothing of what was watched.
    pub fn plain(
        id: impl Into<Cow<'a, str>>,
        title: impl Into<Cow<'a, str>>,
        picture: Option<&'a str>,
    ) -> Self {
        let title = title.into();
        Self {
            id: id.into(),
            name: title.clone(),
            title,
            picture,
            progress: None,
            watched: false,
            episodes_left: None,
            badges: Vec::new(),
        }
    }
}
