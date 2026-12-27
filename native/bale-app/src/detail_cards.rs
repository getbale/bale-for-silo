//! What the pages of one title share: the changes of the drawn page (`ui::win::detail::DetailView`), and bale-core's cards
//! as it draws them. Its hero is a landing's (`landing_cards::drawn_hero`).

use bale_core::catalog::grid_json;
use ui::detail_content::{Page, State};
use ui::detail_page::{ActionItem, SectionCard};
use ui::detail_place::FocusPlace;
use ui::landing_content::Hero;

use crate::landing_cards::{drawn_art, drawn_face};

/// A change of the drawn page.
#[derive(Debug, PartialEq)]
pub enum Draw {
    /// The title, in place of what was there.
    Page {
        page: Box<Page>,
        /// None: focus stays on what has it, wherever that is now.
        focus: Option<FocusPlace>,
    },
    /// The hero and the buttons alone: the sections stay as they are.
    Top {
        hero: Box<Hero>,
        actions: Vec<ActionItem>,
        /// The button to put focus on; None: focus stays.
        focus: Option<usize>,
    },
    State(State),
    /// The page times Select and Menu on a card itself (`ui::card_press`).
    TimeCards,
    /// Select on the card with focus, as if the page didn't time it.
    PressCard,
}

/// A poster under a title.
pub fn section_card(face: grid_json::Face) -> SectionCard {
    SectionCard {
        art: drawn_art(face.picture),
        id: face.id.clone().into_owned(),
        name: face.name.clone().into_owned(),
        face: drawn_face(face),
        ..SectionCard::default()
    }
}

#[cfg(test)]
mod tests {
    use ui::card::Face;
    use ui::card_art::CardArt;

    use super::*;

    #[test]
    fn a_card_shows_its_face_alone() {
        let face = grid_json::Face {
            name: "Harbor, 2024".into(),
            watched: true,
            ..grid_json::Face::plain("id", "Harbor", Some("poster"))
        };
        let card = SectionCard {
            id: "id".into(),
            name: "Harbor, 2024".into(),
            face: Face {
                title: "Harbor".into(),
                watched: true,
                ..Face::default()
            },
            art: CardArt::Cover("poster".into()),
            ..SectionCard::default()
        };
        assert_eq!(section_card(face), card);
        let bare = grid_json::Face::plain("id", "Harbor", None);
        assert_eq!(section_card(bare).art, CardArt::None);
    }
}
