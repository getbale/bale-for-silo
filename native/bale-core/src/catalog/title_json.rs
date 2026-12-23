//! A title's page as `bale_ui_detail_set` and `bale_ui_detail_set_top` read it (in C#: `RustDetailItemsReference`;
//! ui-pages.md B.1): the hero, the buttons and the sections, in their order on the page.

mod actions;
mod sections;

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use super::badges::{BadgeStyle, Badges};
use super::hero::{Hero, HeroEpisode};
use super::play_episode::PlayEpisode;
use super::ratings::DisplayRating;
use super::title::Title;
use crate::card_overlay::CardOverlayPreferencesData;

pub use actions::Action;
use actions::actions;
pub use sections::{
    CollectionsSection, EXPLORE_COLLECTION_KEY, EpisodesSection, Section, SectionKind, Sections,
    cast_key,
};

/// What a drawing depends on besides the page.
#[derive(Deserialize)]
pub struct DrawOptions {
    /// Absent: no badges.
    preferences: Option<CardOverlayPreferencesData>,
    poster_width: f64,
    raster_scale: f64,
    /// Language code to its name on screen; a code that isn't here shows itself.
    #[serde(default)]
    language_names: HashMap<String, String>,
    /// What would play, as the details line says it after the credit (`DetailsLine.Format`).
    playback: String,
    /// False when another edition or part is chosen than the saved position's, whose clock says nothing about that one
    /// (`PlayLabel.StartOverrideFor`).
    same_clock: bool,
}

/// What the hero and the buttons show.
#[derive(Clone, Copy)]
pub struct Top<'a> {
    pub title: &'a Title,
    /// What Play plays on a title that plays episodes; None while that isn't known.
    pub play: Option<PlayEpisode<'a>>,
    /// The hero shows that episode, with these scores of its own title.
    pub episode_scores: Option<&'a [DisplayRating]>,
    /// A failed action's message; empty: none.
    pub alert: &'a str,
}

#[derive(Serialize)]
pub struct TitleJson<'a> {
    badge_style: Option<BadgeStyle>,
    hero: Hero<'a>,
    actions: Vec<Action>,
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
    pub fn top(top: Top<'a>, options: &DrawOptions) -> Self {
        let Top {
            title,
            play,
            episode_scores,
            alert,
        } = top;
        let episode = play.zip(episode_scores);
        let episode = episode.map(|(episode, scores)| HeroEpisode { episode, scores });
        Self {
            badge_style: None,
            hero: Hero::of_title(title, episode, &options.playback, alert),
            actions: actions(title, play, options.same_clock),
            sections: Vec::new(),
            focus: None,
        }
    }

    pub fn all(top: Top<'a>, sections: Sections<'a>, options: &DrawOptions) -> Self {
        let badges = options.preferences.as_ref().map(|preferences| {
            let badges = Badges::new(preferences, &options.language_names);
            let width = options.poster_width;
            let metrics = badges.metrics(width, false, width, options.raster_scale);
            (badges, metrics)
        });
        let badges = badges.as_ref();
        Self {
            badge_style: badges.map(|(badges, metrics)| badges.style(metrics)),
            sections: sections.shown(top.title, |card| {
                badges.map_or_else(Vec::new, |(badges, metrics)| badges.of(card, metrics))
            }),
            ..Self::top(top, options)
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
