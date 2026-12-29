//! What a title's page shows (ui-pages.md B.1): the hero, the buttons and the sections, in their order on the page.

mod actions;
mod sections;

use serde::{Deserialize, Serialize};

use super::badges::{BadgeStyle, Badges};
use super::hero::{Hero, HeroEpisode};
use super::play_episode::PlayEpisode;
use super::title::Title;
use super::wire::Date;
use crate::card_overlay::CardOverlayPreferencesData;
use crate::region_formats::Grouping;

pub use actions::{Action, actions};
pub use sections::{
    CollectionsSection, EXPLORE_COLLECTION_KEY, EpisodesSection, GapFace, SeasonTab, Section,
    SectionCard, SectionKind, Sections, TitleArt, cast_key,
};

/// What a drawing depends on besides the page.
#[derive(Deserialize)]
pub struct DrawOptions {
    /// Absent: no badges.
    pub preferences: Option<CardOverlayPreferencesData>,
    pub poster_width: f64,
    pub raster_scale: f64,
    /// The viewer's date.
    pub today: Date,
    #[serde(skip)]
    pub thousands: Grouping,
}

/// What the hero and the buttons show.
#[derive(Clone, Copy)]
pub struct Top<'a> {
    pub title: &'a Title,
    /// What Play plays on a title that plays episodes; None while that isn't known.
    pub play: Option<PlayEpisode<'a>>,
    /// The episode the hero shows; None: the title itself.
    pub hero_episode: Option<HeroEpisode<'a>>,
    /// The file and the tracks that would play, as the details line says them after the credit.
    pub details: &'a str,
    /// False when another edition or part is chosen than the saved position's, whose clock says nothing about that one.
    pub is_same_clock: bool,
    /// A failed action's message; empty: none.
    pub alert: &'a str,
}

#[derive(Serialize)]
pub struct TitleJson<'a> {
    pub badge_style: Option<BadgeStyle>,
    pub hero: Hero<'a>,
    pub actions: Vec<Action>,
    pub sections: Vec<Section<'a>>,
    /// Where focus has to go; None: it stays on what has it, wherever that is now.
    pub focus: Option<Place>,
}

/// A place in this drawing.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(untagged)]
pub enum Place {
    Card { section: usize, column: usize },
    Action { action: usize },
}

impl<'a> TitleJson<'a> {
    /// The hero and the buttons alone.
    pub fn top(top: Top<'a>) -> Self {
        let Top {
            title,
            play,
            hero_episode,
            details,
            is_same_clock,
            alert,
        } = top;
        Self {
            badge_style: None,
            hero: Hero::of_title(title, hero_episode, details, alert),
            actions: actions(title, play, is_same_clock),
            sections: Vec::new(),
            focus: None,
        }
    }

    pub fn all(top: Top<'a>, sections: Sections<'a>, options: &DrawOptions) -> Self {
        let badges = options.preferences.as_ref().map(|preferences| {
            let badges = Badges::new(preferences);
            let width = options.poster_width;
            let metrics = badges.metrics(width, false, width, options.raster_scale);
            (badges, metrics)
        });
        let badges = badges.as_ref();
        Self {
            badge_style: badges.map(|(badges, metrics)| badges.style(metrics)),
            sections: sections.shown(top.title, &options.thousands, |card| {
                badges.map_or_else(Vec::new, |(badges, metrics)| badges.of(card, metrics))
            }),
            ..Self::top(top)
        }
    }

    /// Where the button of this kind is.
    pub fn action(&self, kind: &str) -> Option<usize> {
        self.actions.iter().position(|action| action.kind() == kind)
    }

    pub fn action_kind(&self, action: usize) -> &'static str {
        self.actions[action].kind()
    }
}

#[cfg(test)]
mod tests;
