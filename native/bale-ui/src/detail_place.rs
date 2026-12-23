//! The places the host names in a drawing of the title page: the card each row rests on and the visible slot that card
//! sits in, and where focus goes. The view gives a drawing to the focus model ([`crate::detail`]) through here, where
//! Linux tests it.

use crate::detail::Detail;
use crate::detail_page::{ActionItem, Section, lead};
use crate::detail_rows::model_section;
use crate::layout::Layout;

/// Gives `model` the drawing's sections, and every row its place; one the host names no card of stays where it was.
/// `height`: a section's, from its heading to the end of its captions or of its last fact.
pub fn place_rows(
    model: &mut Detail,
    layout: &Layout,
    sections: &[Section],
    height: impl Fn(&Section) -> f32,
) {
    let rows: Vec<_> = sections
        .iter()
        .map(|section| model_section(layout, section, height(section)))
        .collect();
    model.set_sections(&rows);
    for (index, section) in sections.iter().enumerate() {
        if let Some(column) = section.remember {
            model.remember(index, column, section.remember_slot);
        }
    }
}

/// Where the host puts focus, by the indices of the drawing it says it with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FocusPlace {
    Card {
        section: usize,
        column: usize,
    },
    /// Among all the buttons: a status pill counts, and takes no focus.
    Action(usize),
}

/// Puts focus on `place`. False when it isn't there or takes none: focus stays.
pub fn place_focus(model: &mut Detail, actions: &[ActionItem], place: FocusPlace) -> bool {
    match place {
        FocusPlace::Card { section, column } => model.focus_card(section, column),
        FocusPlace::Action(index) => index
            .checked_sub(lead(actions))
            .is_some_and(|index| model.focus_action(index)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::detail_page::{ActionKind, focusable_kinds};
    use crate::detail_page::{SeasonTab, SectionCard, SectionShape, retained_sections};
    use crate::detail_rows::rail_height;
    use crate::icon::Icon;
    use crate::input::Action;
    use crate::layout::XBOX;

    /// A page with three buttons and no sections yet.
    fn page() -> Detail {
        let mut model = Detail::new(198.5, 242.0);
        model.set_actions(&["play", "restart", "more"]);
        model
    }

    fn draw(model: &mut Detail, sections: &[Section]) {
        let layout = Layout::new(XBOX);
        place_rows(model, &layout, sections, |s| rail_height(&layout, s));
    }

    fn row(kind: &str, shape: SectionShape, cards: usize) -> Section {
        Section {
            kind: Some(kind.to_owned()),
            shape,
            cards: vec![SectionCard::default(); cards],
            ..Section::default()
        }
    }

    fn at(mut section: Section, column: usize, slot: impl Into<Option<usize>>) -> Section {
        (section.remember, section.remember_slot) = (Some(column), slot.into());
        section
    }

    /// Two seasons of eight.
    fn episodes() -> Section {
        let mut section = row("episodes", SectionShape::Wide, 16);
        section.tabs = vec![SeasonTab::default(); 2];
        for (k, card) in section.cards.iter_mut().enumerate() {
            card.season = Some(k / 8);
        }
        section
    }

    /// Every kind of row, each with a place of its own.
    fn placed() -> [Section; 6] {
        [
            at(episodes(), 9, 2),
            at(row("cast", SectionShape::Cast, 20), 9, 3),
            at(row("trailers", SectionShape::Wide, 9), 5, 0),
            // As far as the row's end allows.
            at(row("collections", SectionShape::Poster, 12), 11, 2),
            // Without a slot: by the fewest steps.
            at(row("related", SectionShape::Poster, 30), 8, None),
            row("more", SectionShape::Poster, 30),
        ]
    }

    /// Each row's card and the card in its first visible slot, in [`placed`]'s order.
    const PLACES: [(usize, usize); 6] = [(9, 7), (9, 6), (5, 5), (11, 4), (8, 1), (0, 0)];

    fn press(model: &mut Detail, action: Action, times: usize) {
        for _ in 0..times {
            model.press(action, false);
        }
    }

    fn places(model: &Detail) -> Vec<(usize, usize)> {
        let rails = (0..model.sections()).map(|s| model.rail(s));
        rails.map(|rail| (rail.focus(), rail.first())).collect()
    }

    #[test]
    fn every_row_is_in_its_place_in_the_first_drawing() {
        let mut model = page();
        draw(&mut model, &placed());
        assert_eq!(places(&model), PLACES);
        // Focus stays above; Down finds each row's card, the episodes' season first.
        assert_eq!(model.expanded(), Some(0));
        press(&mut model, Action::Down, 1);
        assert_eq!(model.tab(), Some((0, 1)));
        for (row, (column, _)) in PLACES.into_iter().enumerate() {
            press(&mut model, Action::Down, 1);
            assert_eq!(model.card(), Some((row, column)));
        }
        assert_eq!(places(&model), PLACES);
    }

    #[test]
    fn a_row_the_view_keeps_moves_to_its_place() {
        let first = placed().map(|section| Section {
            remember: None,
            remember_slot: None,
            ..section
        });
        let mut model = page();
        draw(&mut model, &first);
        // Nothing but the places differs: the views are kept, and the rows move.
        let second = placed();
        let kept = [0, 1, 2, 3, 4, 5].map(Some);
        assert_eq!(retained_sections(&first, &second), kept);
        draw(&mut model, &second);
        assert_eq!(places(&model), PLACES);
        // Also back from where the keys took them: the cast, two cards on.
        press(&mut model, Action::Down, 3);
        press(&mut model, Action::Right, 2);
        assert_eq!(model.card(), Some((1, 11)));
        assert_eq!(retained_sections(&second, &placed()), kept);
        draw(&mut model, &placed());
        assert_eq!(
            (model.card(), places(&model)),
            (Some((1, 9)), PLACES.into())
        );
        // The host names no place: the rows stay.
        draw(&mut model, &first);
        assert_eq!(places(&model), PLACES);
    }

    #[test]
    fn a_place_goes_with_its_row_when_another_comes_above_it() {
        let [_, cast, trailers, ..] = placed();
        let mut model = page();
        draw(&mut model, &[cast.clone(), trailers.clone()]);
        assert_eq!(places(&model), PLACES[1..3]);
        let related = at(row("related", SectionShape::Poster, 30), 12, 5);
        let old = [cast.clone(), trailers.clone()];
        let new = [related, at(cast, 15, 0), trailers];
        assert_eq!(retained_sections(&old, &new), [Some(1), Some(2)]);
        draw(&mut model, &new);
        assert_eq!(places(&model), [(12, 7), (15, 12), PLACES[2]]);
        // A card that isn't there: the row stays.
        let gone = [at(row("related", SectionShape::Poster, 30), 30, 0)];
        draw(&mut model, &gone);
        assert_eq!(places(&model), [(12, 7)]);
    }

    fn buttons<const N: usize>(kinds: [ActionKind; N]) -> [ActionItem; N] {
        kinds.map(|kind| ActionItem {
            kind,
            label: String::new(),
            detail: None,
            progress: None,
        })
    }

    /// A whole drawing, as the view gives it to the model.
    fn draw_page(
        model: &mut Detail,
        actions: &[ActionItem],
        sections: &[Section],
        focus: Option<FocusPlace>,
    ) -> bool {
        model.set_actions(&focusable_kinds(actions));
        draw(model, sections);
        let placed = focus.is_some_and(|place| place_focus(model, actions, place));
        model.settle();
        placed
    }

    #[test]
    fn focus_goes_to_the_hosts_place_as_the_call_after_the_drawing_puts_it() {
        let status = ActionKind::Status { icon: Icon::Clock };
        let actions = buttons([status, ActionKind::Cancel, ActionKind::More]);
        let sections = placed();
        // The pill counts: button 2 is the second that takes focus. In the first drawing, and in one that finds focus on
        // a card.
        for keys in [0, 3] {
            let (mut same, mut after) = (page(), page());
            for model in [&mut same, &mut after] {
                if keys > 0 {
                    draw_page(model, &actions, &sections, None);
                    press(model, Action::Down, keys);
                }
            }
            let place = FocusPlace::Action(2);
            assert!(draw_page(&mut same, &actions, &sections, Some(place)));
            draw_page(&mut after, &actions, &sections, None);
            assert!(after.focus_action(1));
            assert_eq!((same.expanded(), &same), (Some(1), &after));
        }
        // A card: in the slot the drawing puts it in, or by the fewest steps from the card its row rests on.
        for (section, column, first) in [(1, 9, 6), (1, 14, 7), (0, 3, 3), (5, 0, 0)] {
            let mut model = page();
            let card = FocusPlace::Card { section, column };
            assert!(draw_page(&mut model, &actions, &sections, Some(card)));
            assert_eq!(model.card(), Some((section, column)));
            assert_eq!(model.rail(section).first(), first);
        }
    }

    #[test]
    fn focus_stays_when_the_hosts_place_is_not_there() {
        let status = ActionKind::Status { icon: Icon::Clock };
        let actions = buttons([status, ActionKind::Cancel, ActionKind::More]);
        let mut sections = placed().to_vec();
        sections.push(row("details", SectionShape::Poster, 0));
        let mut model = page();
        draw_page(&mut model, &actions, &sections, None);
        press(&mut model, Action::Down, 3);
        press(&mut model, Action::Right, 1);
        sections[1].remember = None;
        let mut stays = model.clone();
        draw_page(&mut stays, &actions, &sections, None);
        assert_eq!(stays.card(), Some((1, 10)));
        let card = |section, column| FocusPlace::Card { section, column };
        for place in [
            // The pill, a button and a section too far, a card too far, a section without cards.
            FocusPlace::Action(0),
            FocusPlace::Action(3),
            card(7, 0),
            card(1, 20),
            card(6, 0),
        ] {
            let mut model = model.clone();
            assert!(!draw_page(&mut model, &actions, &sections, Some(place)));
            assert_eq!(model, stays, "{place:?}");
        }
        // The pill alone in the action row: the first section has focus, as without the host's place.
        let pill = buttons([status]);
        let mut model = page();
        let place = FocusPlace::Action(0);
        assert!(!draw_page(&mut model, &pill, &sections, Some(place)));
        assert_eq!(model.tab(), Some((0, 1)));
    }
}
