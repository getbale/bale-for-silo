//! What the pages with rows of cards under a hero share: the changes of the drawn page (`ui::win::landing::LandingView`),
//! and bale-core's cards and heroes as it draws them. The title pages share the hero.

use bale_core::catalog::grid_json;
use bale_core::catalog::hero;
use bale_core::catalog::landing_detail::Additions;
use bale_core::catalog::ratings::ScoreBox;
use ui::card::{BadgeStyle, Face};
use ui::card_art::CardArt;
use ui::landing_content::{Card, Hero, Rating, Row, State};

use crate::cards::badge;

/// A change of the drawn page.
#[derive(Debug, PartialEq)]
pub enum Draw {
    /// All rows anew.
    Rows {
        rows: Vec<Row>,
        badges: Option<BadgeStyle>,
        /// The row and the column of the card with focus; None: the first row's, wherever that row was left.
        focus: Option<(usize, usize)>,
    },
    State(State),
    /// What the page learned of a card after it was drawn.
    Hero(HeroUpdate),
    FocusCard {
        row: usize,
        column: usize,
    },
    /// The page times Select and Menu on a card itself (`ui::card_press`).
    TimeCards,
    /// Select on the card with focus, as if the page didn't time it.
    PressCard,
}

/// The parts of a card's hero that can come later than the card.
#[derive(Debug, PartialEq)]
pub struct HeroUpdate {
    /// The card's. Every card with it is updated.
    pub id: String,
    pub metadata: Vec<String>,
    pub ratings: Vec<Rating>,
    pub details: String,
    pub credit: String,
    /// None: it stays.
    pub logo: Option<Option<String>>,
}

impl HeroUpdate {
    pub fn new(id: &str, hero: hero::Hero) -> Self {
        let hero = drawn_hero(hero);
        Self {
            id: id.to_owned(),
            metadata: hero.metadata,
            ratings: hero.ratings,
            details: hero.details,
            credit: hero.credit,
            logo: Some(hero.logo),
        }
    }

    /// What a card's title says more than the card.
    pub fn of_title(id: &str, title: Additions) -> Self {
        Self {
            id: id.to_owned(),
            metadata: title.metadata,
            ratings: title.ratings.into_iter().map(rating).collect(),
            details: title.details,
            credit: title.credit,
            logo: None,
        }
    }
}

/// A poster, or a card whose picture covers it.
pub fn drawn_card(face: grid_json::Face, hero: hero::Hero) -> Card {
    Card {
        art: drawn_art(face.picture),
        id: face.id.clone().into_owned(),
        name: face.name.clone().into_owned(),
        face: drawn_face(face),
        explore: false,
        hero: drawn_hero(hero),
    }
}

pub fn drawn_art(picture: Option<&str>) -> CardArt {
    picture.map_or(CardArt::None, |key| CardArt::Cover(key.to_owned()))
}

pub fn drawn_face(face: grid_json::Face) -> Face {
    Face {
        title: face.title.into_owned(),
        progress: face.progress.map(|share| share as f32),
        watched: face.watched,
        episodes_left: face.episodes_left.and_then(|left| u32::try_from(left).ok()),
        mark: None,
        badges: face.badges.into_iter().map(badge).collect(),
    }
}

pub fn drawn_hero(hero: hero::Hero) -> Hero {
    Hero {
        title: hero.title,
        subtitle: hero.subtitle,
        logo: hero.logo.map(str::to_owned),
        backdrop: hero.backdrop.map(str::to_owned),
        metadata: hero.metadata,
        ratings: hero.ratings.into_iter().map(rating).collect(),
        synopsis: hero.synopsis,
        details: hero.details,
        credit: hero.credit.to_owned(),
        alert: hero.alert.to_owned(),
    }
}

fn rating(score: ScoreBox) -> Rating {
    Rating {
        text: score.text,
        sample: score.sample.map(str::to_owned),
        fill: score.fill,
        ink: score.ink,
        ink_to: score.ink_to,
        outline: score.outline,
    }
}

#[cfg(test)]
mod tests {
    use bale_core::catalog::grid_json;

    use super::*;

    #[test]
    fn a_card_shows_what_its_face_and_hero_say() {
        let face = grid_json::Face {
            name: "Harbor, 2024".into(),
            progress: Some(0.5),
            watched: true,
            episodes_left: Some(3),
            ..grid_json::Face::plain("id", "Harbor", Some("poster"))
        };
        let hero = hero::Hero {
            subtitle: "PART TWO".into(),
            logo: Some("logo"),
            backdrop: Some("backdrop"),
            metadata: vec!["2024 · Movie".into()],
            ratings: vec![ScoreBox {
                text: "7.9".into(),
                sample: Some("10"),
                fill: 1,
                ink: 2,
                ink_to: 3,
                outline: 4,
            }],
            synopsis: "A harbor.".into(),
            details: "Starring someone · Pending".into(),
            credit: "Starring someone",
            alert: "",
            ..hero::Hero::titled("Harbor")
        };
        let drawn = Hero {
            title: "HARBOR".into(),
            subtitle: "PART TWO".into(),
            logo: Some("logo".into()),
            backdrop: Some("backdrop".into()),
            metadata: vec!["2024 · Movie".into()],
            ratings: vec![Rating {
                text: "7.9".into(),
                sample: Some("10".into()),
                fill: 1,
                ink: 2,
                ink_to: 3,
                outline: 4,
            }],
            synopsis: "A harbor.".into(),
            details: "Starring someone · Pending".into(),
            credit: "Starring someone".into(),
            alert: String::new(),
        };
        let update = HeroUpdate::new("id", hero.clone());
        assert_eq!(update.id, "id");
        assert_eq!(
            (&update.metadata, &update.ratings, &update.details),
            (&drawn.metadata, &drawn.ratings, &drawn.details)
        );
        assert_eq!(update.credit, drawn.credit);
        assert_eq!(update.logo.as_ref(), Some(&drawn.logo));
        let card = drawn_card(face, hero);
        assert_eq!(
            card,
            Card {
                id: "id".into(),
                name: "Harbor, 2024".into(),
                face: Face {
                    title: "Harbor".into(),
                    progress: Some(0.5),
                    watched: true,
                    episodes_left: Some(3),
                    mark: None,
                    badges: Vec::new(),
                },
                art: CardArt::Cover("poster".into()),
                explore: false,
                hero: drawn,
            }
        );
    }

    #[test]
    fn a_card_without_a_picture_has_no_art() {
        let face = grid_json::Face::plain("id", "Harbor", None);
        assert_eq!(drawn_card(face, hero::Hero::default()).art, CardArt::None);
    }
}
