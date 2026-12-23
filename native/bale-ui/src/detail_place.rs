//! The places the host names in a drawing of the title page: the card each row rests on and the visible slot that card
//! sits in. The view gives a drawing to the focus model ([`crate::detail`]) through here, where Linux tests it.

use crate::detail::Detail;
use crate::detail_page::Section;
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::detail_page::{SeasonTab, SectionCard, SectionShape, retained_sections};
    use crate::detail_rows::rail_height;
    use crate::input::Action;
    use crate::layout::XBOX;

    /// A page with `actions` buttons and no sections yet.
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
}
