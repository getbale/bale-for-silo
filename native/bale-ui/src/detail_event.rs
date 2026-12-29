//! What the title page's events say about the place they name. The events are posted to the host, so their indices may
//! belong to an older drawing by the time it reads them: a card's id, a season's number and an action's kind don't.

use crate::access::InRow;
use crate::detail::{Detail, Zone};
use crate::detail_page::{ActionItem, Section, lead};

/// A place on the page, as the host is told of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Subject {
    /// -2 the synopsis, -1 action `second`, -3 the error's button, -4 season tab `second`, -5 nothing on the page
    /// takes focus (the host's back bar does), else card (`first`, `second`).
    pub first: i32,
    pub second: i32,
    pub about: About,
    /// What a screen reader says.
    pub name: String,
    /// Of a card, for a screen reader too.
    pub in_row: Option<InRow>,
}

/// What a [`Subject`] is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum About {
    /// A card of the section of kind `row`; the facts block is one without an `item`.
    Card {
        row: Option<String>,
        item: Option<String>,
        column: usize,
        /// The visible slot it rests in, 0 the first.
        slot: usize,
    },
    /// An action, by its kind.
    Action(&'static str),
    /// A season tab, by its season's number; by its index when the host gave none.
    Tab(i64),
    Synopsis,
    /// The error's button, or nothing on the page.
    Nothing,
}

impl Subject {
    fn new((first, second): (i32, i32), about: About, name: &str) -> Self {
        Self {
            first,
            second,
            about,
            name: name.to_owned(),
            in_row: None,
        }
    }

    /// The error's button.
    pub fn button(label: &str) -> Self {
        Self::new((-3, 0), About::Nothing, label)
    }

    /// What has focus while the page shows its title.
    pub fn focused(
        model: &Detail,
        synopsis: &str,
        actions: &[ActionItem],
        sections: &[Section],
    ) -> Option<Self> {
        Some(match model.zone() {
            Zone::Synopsis => Self::new((-2, 0), About::Synopsis, synopsis),
            Zone::Actions if model.actions() == 0 => Self::new((-5, 0), About::Nothing, ""),
            Zone::Actions => {
                let at = model.action() + lead(actions);
                let action = actions.get(at)?;
                let about = About::Action(action.kind.name());
                Self::new((-1, index(at)), about, &action.label)
            }
            Zone::Tabs => {
                let (section, at) = model.tab()?;
                let tab = sections.get(section)?.tabs.get(at)?;
                let about = About::Tab(tab.number.unwrap_or(at as i64));
                Self::new((-4, index(at)), about, &tab.accessible_name())
            }
            Zone::Sections => {
                let (row, column) = model.card()?;
                let section = sections.get(row)?;
                let about = About::Card {
                    row: section.kind.clone(),
                    item: section.cards.get(column).map(|card| card.id.clone()),
                    column,
                    slot: column - model.rail(row).first(),
                };
                let place = (index(row), index(column));
                Self {
                    in_row: section.in_row(column),
                    ..Self::new(place, about, section.stop_name(column))
                }
            }
        })
    }

    /// A card that Select opens; the facts block has none.
    pub fn is_card(&self) -> bool {
        matches!(self.about, About::Card { item: Some(_), .. })
    }
}

fn index(at: usize) -> i32 {
    i32::try_from(at).unwrap_or(i32::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::detail_page::{ActionKind, SeasonTab, SectionCard, SectionShape, focusable_kinds};
    use crate::detail_rows::model_section;
    use crate::icon::Icon;
    use crate::input::Action::{self, *};
    use crate::layout::{Layout, XBOX};

    fn button(kind: ActionKind, label: &str) -> ActionItem {
        ActionItem {
            kind,
            label: label.into(),
            detail: None,
            progress: None,
        }
    }

    fn row(kind: Option<&str>, cards: usize) -> Section {
        let card = |k: usize| SectionCard {
            id: format!("id{k}"),
            name: format!("Card {k}"),
            ..SectionCard::default()
        };
        Section {
            kind: kind.map(str::to_owned),
            title: "Heading".into(),
            shape: SectionShape::Wide,
            cards: (0..cards).map(card).collect(),
            ..Section::default()
        }
    }

    /// The model of a page with these actions and sections, and a synopsis.
    fn model(actions: &[ActionItem], sections: &[Section]) -> Detail {
        let layout = Layout::new(XBOX);
        let mut model = Detail::new(198.5, 242.0);
        model.set_synopsis(true);
        model.set_actions(&focusable_kinds(actions));
        let sections: Vec<_> = sections
            .iter()
            .map(|s| model_section(&layout, s, 150.0))
            .collect();
        model.set_sections(&sections);
        model
    }

    fn press(page: &mut Detail, keys: &[Action]) {
        for &key in keys {
            page.press(key, false);
        }
    }

    #[test]
    fn a_card_is_named_by_its_row_and_id_with_the_slot_it_rests_in() {
        let sections = [row(None, 2), row(Some("related"), 9)];
        let mut page = model(&[], &sections);
        page.focus_card(1, 0);
        // Four slots: the sixth card rests in the last one, one step back in the third.
        press(&mut page, &[Right, Right, Right, Right, Right, Left]);
        let subject = Subject::focused(&page, "", &[], &sections).unwrap();
        assert_eq!((subject.first, subject.second), (1, 4));
        assert_eq!(subject.name, "Card 4");
        let in_row = subject.in_row.as_ref().unwrap();
        assert_eq!(
            (&*in_row.row, in_row.index, in_row.count),
            ("Heading", 4, 9)
        );
        assert!(subject.is_card());
        let expected = About::Card {
            row: Some("related".into()),
            item: Some("id4".into()),
            column: 4,
            slot: 2,
        };
        assert_eq!(subject.about, expected);
        // A section whose host didn't say what it is.
        page.focus_card(0, 1);
        let subject = Subject::focused(&page, "", &[], &sections).unwrap();
        assert!(matches!(
            subject.about,
            About::Card {
                row: None,
                column: 1,
                slot: 1,
                ..
            }
        ));
    }

    #[test]
    fn the_facts_are_a_card_without_an_id_that_select_does_not_open() {
        let facts = Section {
            shape: SectionShape::Facts,
            facts: vec![("Director".into(), "A".into())],
            ..row(Some("facts"), 0)
        };
        let sections = [facts];
        let mut page = model(&[], &sections);
        assert!(page.focus_card(0, 0));
        let subject = Subject::focused(&page, "", &[], &sections).unwrap();
        assert_eq!((subject.first, subject.second), (0, 0));
        assert_eq!((&*subject.name, &subject.in_row), ("Heading", &None));
        assert!(!subject.is_card());
        let expected = About::Card {
            row: Some("facts".into()),
            item: None,
            column: 0,
            slot: 0,
        };
        assert_eq!(subject.about, expected);
    }

    #[test]
    fn a_season_tab_is_named_by_its_number_or_by_its_index() {
        let tab = |name: &str, number| SeasonTab {
            name: name.into(),
            accessible_count: "8 episodes".into(),
            number,
            ..SeasonTab::default()
        };
        let sections = [Section {
            tabs: vec![
                tab("Specials", Some(0)),
                tab("Season 4", Some(4)),
                tab("Extras", None),
            ],
            ..row(Some("episodes"), 3)
        }];
        let mut page = model(&[button(ActionKind::Play, "Play")], &sections);
        press(&mut page, &[Down]);
        let told = |page: &Detail| {
            let subject = Subject::focused(page, "", &[], &sections).unwrap();
            (subject.first, subject.second, subject.about, subject.name)
        };
        let (specials, fourth) = ("Specials, 8 episodes", "Season 4, 8 episodes");
        assert_eq!(told(&page), (-4, 0, About::Tab(0), specials.to_owned()));
        press(&mut page, &[Right]);
        assert_eq!(told(&page), (-4, 1, About::Tab(4), fourth.to_owned()));
        press(&mut page, &[Right]);
        assert_eq!(told(&page).2, About::Tab(2));
    }

    #[test]
    fn a_button_is_named_by_its_kind_and_keeps_its_index_in_the_row() {
        // Request Detail's status pill takes no focus but counts in the row.
        let actions = [
            button(ActionKind::Status { icon: Icon::Clock }, "Pending"),
            button(ActionKind::Cancel, "Cancel request"),
            button(ActionKind::Follow { on: true }, "Stop notifying me"),
        ];
        let mut page = model(&actions, &[]);
        press(&mut page, &[Right]);
        let subject = Subject::focused(&page, "", &actions, &[]).unwrap();
        assert_eq!((subject.first, subject.second), (-1, 2));
        assert_eq!(subject.about, About::Action("follow"));
        assert_eq!(subject.name, "Stop notifying me");
    }

    #[test]
    fn the_synopsis_the_errors_button_and_nothing_have_their_own_numbers() {
        let play = [button(ActionKind::Play, "Play")];
        let mut page = model(&play, &[]);
        press(&mut page, &[Up]);
        let subject = Subject::focused(&page, "A text.", &play, &[]).unwrap();
        assert_eq!(subject, Subject::new((-2, 0), About::Synopsis, "A text."));
        // Nothing takes focus: the host's back bar does.
        let nothing = Subject::focused(&Detail::new(198.5, 242.0), "", &[], &[]).unwrap();
        assert_eq!(nothing, Subject::new((-5, 0), About::Nothing, ""));
        assert_eq!(
            Subject::button("Retry"),
            Subject::new((-3, 0), About::Nothing, "Retry")
        );
    }
}
