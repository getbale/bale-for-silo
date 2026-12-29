//! The places in a drawing of the title page: the card each row rests on and the visible slot that card sits in, and
//! where focus goes. The host names them, and focus on a card stays on it by itself. The view gives a drawing to the
//! focus model ([`crate::detail`]) through here, where Linux tests it.

use crate::detail::Detail;
use crate::detail_page::{ActionItem, Section, lead};
use crate::detail_rows::model_section;
use crate::layout::Layout;

/// What a drawing has for the focus model.
#[derive(Clone, Copy)]
pub struct Drawing<'a> {
    pub actions: &'a [ActionItem],
    pub sections: &'a [Section],
    /// Where the host puts focus; None: it stays.
    pub focus: Option<FocusPlace>,
}

/// Gives `model` the drawing's sections, and every row and focus their places. A row the host names no card of stays
/// where it was. `old`: the sections of the drawing before. `height`: a section's, from its heading to the end of its
/// captions or of its last fact. False when the host puts focus nowhere, or on a place that isn't there: it stays.
///
/// Focus that stays is on the same card, wherever that is now, in the visible slot it had ([`FocusedCard`]). The card
/// the host remembers for that row doesn't count, unless it comes with its slot: the host learns where focus is from
/// events that are posted, so it may be a press behind.
pub fn place_drawing(
    model: &mut Detail,
    layout: &Layout,
    old: &[Section],
    new: Drawing,
    height: impl Fn(&Section) -> f32,
) -> bool {
    let focused = FocusedCard::of(model, old);
    let rows: Vec<_> = new
        .sections
        .iter()
        .map(|section| model_section(layout, section, height(section)))
        .collect();
    model.set_sections(&rows);
    let focus = new.focus.filter(|place| place.is_there(model, new.actions));
    let stays = match focus {
        Some(_) => None,
        None => focused.and_then(|card| card.place(model, new.sections)),
    };
    for (index, section) in new.sections.iter().enumerate() {
        if let Some((row, column, slot)) = stays
            && row == index
        {
            model.remember(row, column, Some(slot));
        } else if let Some(column) = section.remember {
            model.remember(index, column, section.remember_slot);
        }
    }
    focus.is_some_and(|place| place_focus(model, new.actions, place))
}

/// The card under focus, as the next drawing finds it: by its id, in the section of the same kind.
struct FocusedCard<'a> {
    id: &'a str,
    column: usize,
    slot: usize,
}

impl<'a> FocusedCard<'a> {
    /// `sections`: the ones `model` has. None when focus is on no card, on one without an id, or in a section without a
    /// kind.
    fn of(model: &Detail, sections: &'a [Section]) -> Option<Self> {
        let (row, column) = model.card()?;
        let section = sections.get(row).filter(|s| s.kind.is_some())?;
        let id = &section.cards.get(column)?.id;
        let slot = column - model.rail(row).first();
        (!id.is_empty()).then_some(Self { id, column, slot })
    }

    /// Its row, column and slot in the new `sections`, which `model` has by now. None when it is gone, or the host puts
    /// a card of its row in a slot.
    fn place(&self, model: &Detail, sections: &[Section]) -> Option<(usize, usize, usize)> {
        let (row, _) = model.card()?;
        let section = &sections[row];
        let cards = &section.cards;
        if section.remember_slot.is_some() && section.remember.is_some_and(|c| c < cards.len()) {
            return None;
        }
        // One id may be there twice (a person with two roles): the nearest to where it was.
        let same = (0..cards.len()).filter(|&column| cards[column].id == self.id);
        let column = same.min_by_key(|column| column.abs_diff(self.column))?;
        Some((row, column, self.slot))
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
    Synopsis,
}

impl FocusPlace {
    /// Whether there is such a card or button, or a text, and it takes focus.
    fn is_there(self, model: &Detail, actions: &[ActionItem]) -> bool {
        match self {
            Self::Card { section, column } => model.is_card(section, column),
            Self::Action(index) => (lead(actions)..actions.len()).contains(&index),
            Self::Synopsis => model.has_synopsis(),
        }
    }
}

/// Puts focus on `place`. False when it isn't there or takes none: focus stays.
pub fn place_focus(model: &mut Detail, actions: &[ActionItem], place: FocusPlace) -> bool {
    match place {
        FocusPlace::Card { section, column } => model.focus_card(section, column),
        FocusPlace::Action(index) => index
            .checked_sub(lead(actions))
            .is_some_and(|index| model.focus_action(index)),
        FocusPlace::Synopsis => model.focus_synopsis(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::detail::Zone;
    use crate::detail_keep::{carry, retained_sections};
    use crate::detail_page::{ActionKind, focusable_kinds};
    use crate::detail_page::{SeasonTab, SectionCard, SectionShape};
    use crate::detail_rows::rail_height;
    use crate::icon::Icon;
    use crate::input::Action;
    use crate::layout::XBOX;
    use std::ops::{Deref, DerefMut, Range};

    /// What the view keeps of the page: the focus model, and the sections of the last drawing.
    #[derive(Clone, Debug, PartialEq)]
    struct View {
        model: Detail,
        sections: Vec<Section>,
    }

    impl Deref for View {
        type Target = Detail;
        fn deref(&self) -> &Detail {
            &self.model
        }
    }

    impl DerefMut for View {
        fn deref_mut(&mut self) -> &mut Detail {
            &mut self.model
        }
    }

    /// A page with three buttons and no sections yet.
    fn page() -> View {
        let mut model = Detail::new(198.5, 242.0);
        model.set_actions(&["play", "restart", "more"]);
        View {
            model,
            sections: Vec::new(),
        }
    }

    fn place(
        view: &mut View,
        actions: &[ActionItem],
        sections: &[Section],
        focus: Option<FocusPlace>,
    ) -> bool {
        let layout = Layout::new(XBOX);
        let height = |section: &Section| rail_height(&layout, section);
        let new = Drawing {
            actions,
            sections,
            focus,
        };
        let placed = place_drawing(&mut view.model, &layout, &view.sections, new, height);
        view.sections = sections.to_vec();
        placed
    }

    /// A drawing in which the host puts focus nowhere.
    fn draw(view: &mut View, sections: &[Section]) {
        place(view, &[], sections, None);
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
        view: &mut View,
        actions: &[ActionItem],
        sections: &[Section],
        focus: Option<FocusPlace>,
    ) -> bool {
        view.set_actions(&focusable_kinds(actions));
        let placed = place(view, actions, sections, focus);
        view.settle();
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
    fn focus_goes_to_the_synopsis_while_it_has_a_text() {
        let actions = buttons([ActionKind::Cancel, ActionKind::More]);
        let place = Some(FocusPlace::Synopsis);
        let mut model = page();
        assert!(!draw_page(&mut model, &actions, &placed(), place));
        assert_eq!(model.zone(), Zone::Actions);
        model.set_synopsis(true);
        assert!(draw_page(&mut model, &actions, &placed(), place));
        assert_eq!(model.zone(), Zone::Synopsis);
        // The button that Down returns to is the first.
        press(&mut model, Action::Down, 1);
        assert_eq!(model.expanded(), Some(0));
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

    /// `cards` of the cards of a long row, by their ids: "cast7".
    fn named(kind: &str, shape: SectionShape, cards: Range<usize>) -> Section {
        let card = |n| SectionCard {
            id: format!("{kind}{n}"),
            ..SectionCard::default()
        };
        Section {
            cards: cards.map(card).collect(),
            ..row(kind, shape, 0)
        }
    }

    /// The episodes with `loaded` of their four seasons, eight in each.
    fn seasons(loaded: Range<usize>) -> Section {
        let cards = loaded.start * 8..loaded.end * 8;
        let mut section = named("episodes", SectionShape::Wide, cards.clone());
        section.tabs = vec![SeasonTab::default(); 4];
        for (card, n) in section.cards.iter_mut().zip(cards) {
            card.season = Some(n / 8);
        }
        section
    }

    fn cast() -> Section {
        named("cast", SectionShape::Cast, 0..20)
    }

    /// The card under focus and its visible slot.
    fn focused(view: &View) -> Option<(&str, usize)> {
        let (row, column) = view.card()?;
        let slot = column - view.rail(row).first();
        Some((&view.sections[row].cards[column].id, slot))
    }

    /// `view` after a drawing that goes by the host's places alone.
    fn as_told(view: &View, sections: &[Section], focus: Option<(usize, usize)>) -> View {
        let layout = Layout::new(XBOX);
        let mut view = view.clone();
        let rows = sections.iter();
        let rows = rows.map(|s| model_section(&layout, s, rail_height(&layout, s)));
        view.set_sections(&rows.collect::<Vec<_>>());
        for (index, section) in sections.iter().enumerate() {
            if let Some(column) = section.remember {
                view.remember(index, column, section.remember_slot);
            }
        }
        if let Some((section, column)) = focus {
            view.focus_card(section, column);
        }
        view.sections = sections.to_vec();
        view
    }

    fn drawn(view: &View, sections: &[Section]) -> View {
        let mut view = view.clone();
        draw(&mut view, sections);
        view
    }

    #[test]
    fn focus_stays_on_its_card_when_a_season_arrives_before_it() {
        let mut view = page();
        draw(&mut view, &[seasons(2..3), cast()]);
        press(&mut view, Action::Down, 2);
        press(&mut view, Action::Right, 4);
        press(&mut view, Action::Left, 1);
        let focus = Some(("episodes19", 2));
        assert_eq!((view.card(), focused(&view)), (Some((0, 3)), focus));
        // The host hasn't read of the last press yet, and names the card before; by itself that moves focus back.
        let behind = [at(seasons(1..3), 12, None), cast()];
        assert_eq!(
            focused(&as_told(&view, &behind, None)),
            Some(("episodes20", 2))
        );
        let after = drawn(&view, &behind);
        assert_eq!((after.card(), focused(&after)), (Some((0, 11)), focus));
        assert_eq!(after.selected_tab(0), 2);
        // Seasons that come and go on either side of it, with a card to remember or without.
        for (loaded, column) in [(1..3, 11), (0..4, 19), (2..4, 3), (1..4, 11), (2..3, 3)] {
            for remember in [None, Some(0), Some(column), Some(column + 1)] {
                let mut row = seasons(loaded.clone());
                row.remember = remember;
                draw(&mut view, &[row, cast()]);
                assert_eq!((view.card(), focused(&view)), (Some((0, column)), focus));
            }
        }
    }

    #[test]
    fn the_episodes_stay_in_their_places_on_the_screen_when_a_season_comes_or_goes() {
        let loaded = [1..2, 0..2, 1..3, 0..4, 1..4];
        for (old, new) in loaded
            .iter()
            .flat_map(|old| loaded.iter().map(move |new| (old, new)))
        {
            let mut view = page();
            draw(&mut view, &[seasons(old.clone())]);
            press(&mut view, Action::Down, 2);
            for _ in 0..old.len() * 8 {
                let after = drawn(&view, &[seasons(new.clone())]);
                let stays = focused(&after) == focused(&view);
                // A season that goes can leave too few cards beside the focused one, or take it along.
                assert!(stays || new.start > old.start || new.end < old.end);
                if stays {
                    let (row, now) = (view.rail(0), after.rail(0));
                    let (from, to) = (&view.sections[0], &after.sections[0]);
                    let carried = carry(from, to, row.realised(), Some(row.focus()));
                    // Counted from the shifted column the strip is where it was, and so is every card in it.
                    let shift = carried.shift.expect("the focused card stays");
                    assert_eq!(now.first() as isize - shift, row.first() as isize);
                    let moved = |(&was, &is): (&usize, &usize)| is as isize - was as isize;
                    assert!(carried.cards.iter().map(moved).all(|by| by == shift));
                }
                press(&mut view, Action::Right, 1);
            }
        }
    }

    #[test]
    fn a_remembered_card_moves_the_focused_row_only_with_its_slot() {
        let trailers = named("trailers", SectionShape::Wide, 0..9);
        let mut view = page();
        draw(&mut view, &[cast(), trailers.clone()]);
        press(&mut view, Action::Down, 1);
        press(&mut view, Action::Right, 9);
        press(&mut view, Action::Left, 2);
        let slot = 7 - view.rail(0).first();
        assert_eq!(focused(&view), Some(("cast7", slot)));
        // Without its slot: focus and its row stay, the other row goes.
        let behind = [at(cast(), 8, None), at(trailers.clone(), 5, None)];
        let after = drawn(&view, &behind);
        assert_eq!(focused(&after), Some(("cast7", slot)));
        assert_eq!(after.rail(1).focus(), 5);
        // A card that isn't there, even with a slot.
        let gone = [at(cast(), 20, 0), trailers.clone()];
        assert_eq!(focused(&drawn(&view, &gone)), Some(("cast7", slot)));
        // With its slot: focus goes with the row.
        let moved = [at(cast(), 12, 1), trailers];
        let after = drawn(&view, &moved);
        assert_eq!(focused(&after), Some(("cast12", 1)));
        assert_eq!(after, as_told(&view, &moved, None));
    }

    #[test]
    fn focus_stays_on_its_card_when_a_row_arrives_above_it() {
        let related = named("related", SectionShape::Poster, 0..30);
        let mut view = page();
        draw(&mut view, &[cast(), related.clone()]);
        press(&mut view, Action::Down, 2);
        press(&mut view, Action::Right, 9);
        press(&mut view, Action::Left, 1);
        let focus = Some(("related8", 8 - view.rail(1).first()));
        let collections = named("collections", SectionShape::Poster, 0..12);
        let new = [at(cast(), 6, 2), collections, at(related, 9, None)];
        draw(&mut view, &new);
        assert_eq!((view.card(), focused(&view)), (Some((2, 8)), focus));
        // The rows without focus are where the host has them.
        assert_eq!(places(&view)[..2], [(6, 4), (0, 0)]);
    }

    #[test]
    fn focus_goes_where_the_host_says_when_its_card_is_gone() {
        let mut view = page();
        draw(&mut view, &[seasons(1..3), cast()]);
        press(&mut view, Action::Down, 2);
        press(&mut view, Action::Right, 5);
        let mut fewer = cast();
        fewer.cards.remove(5);
        // Another season alone, with the card to rest on, that card's slot, or neither; the row is gone.
        for sections in [
            vec![at(seasons(2..3), 3, None), cast()],
            vec![at(seasons(2..3), 3, 0), cast()],
            vec![seasons(2..3), cast()],
            vec![cast()],
        ] {
            assert_eq!(drawn(&view, &sections), as_told(&view, &sections, None));
        }
        press(&mut view, Action::Down, 1);
        press(&mut view, Action::Right, 5);
        assert_eq!(view.card(), Some((1, 5)));
        for row in [at(fewer.clone(), 3, None), fewer] {
            let sections = [seasons(1..3), row];
            assert_eq!(drawn(&view, &sections), as_told(&view, &sections, None));
        }
    }

    #[test]
    fn focus_on_an_episode_goes_to_the_tab_of_a_season_that_has_none() {
        let mut view = page();
        draw(&mut view, &[seasons(1..3), cast()]);
        press(&mut view, Action::Down, 2);
        press(&mut view, Action::Right, 2);
        // The picked season's cards are on their way: focus is in their row, and goes to the first when they come.
        let mut row = seasons(0..0);
        row.selected = 3;
        let waits = drawn(&view, &[row.clone(), cast()]);
        assert_eq!((waits.zone(), waits.tab()), (Zone::Sections, None));
        let came = drawn(&waits, &[at(seasons(3..4), 0, 0), cast()]);
        assert_eq!(focused(&came), Some(("episodes24", 0)));
        // It has none, known at once or after a while.
        row.empty = Some("No episodes available".to_owned());
        for view in [&view, &waits] {
            let mut empty = drawn(view, &[row.clone(), cast()]);
            assert_eq!(empty.tab(), Some((0, 3)));
            press(&mut empty, Action::Down, 1);
            assert_eq!(empty.card(), Some((1, 0)));
        }
    }

    #[test]
    fn a_card_without_an_id_or_a_kind_has_its_place_from_the_host() {
        let no_kind = |section: Section| Section {
            kind: None,
            ..section
        };
        let no_ids = |mut section: Section| {
            section.cards.iter_mut().for_each(|card| card.id.clear());
            section
        };
        for shape in [no_kind as fn(Section) -> Section, no_ids] {
            let mut view = page();
            draw(&mut view, &[shape(cast())]);
            press(&mut view, Action::Down, 1);
            press(&mut view, Action::Right, 3);
            let sections = [at(shape(cast()), 2, None)];
            let after = drawn(&view, &sections);
            assert_eq!(after.card(), Some((0, 2)));
            assert_eq!(after, as_told(&view, &sections, None));
        }
    }

    #[test]
    fn a_host_that_names_focus_in_every_drawing_has_it_there() {
        let loaded = [1..2, 0..2, 1..3, 0..4, 3..4];
        for (old, new) in loaded
            .iter()
            .flat_map(|old| loaded.iter().map(move |new| (old, new)))
        {
            let mut view = page();
            draw(&mut view, &[seasons(old.clone()), cast()]);
            press(&mut view, Action::Down, 2);
            for _ in 0..8 {
                // The host's card, a press behind or far off, is also the one its row remembers.
                for column in 0..new.len() * 8 {
                    let sections = [at(seasons(new.clone()), column, None), cast()];
                    let mut after = view.clone();
                    let focus = FocusPlace::Card { section: 0, column };
                    assert!(place(&mut after, &[], &sections, Some(focus)));
                    assert_eq!(after, as_told(&view, &sections, Some((0, column))));
                    assert_eq!(after.card(), Some((0, column)));
                }
                press(&mut view, Action::Right, 1);
            }
        }
    }

    #[test]
    fn focus_leaves_its_card_for_the_hosts_place_if_that_is_there() {
        let actions = buttons([ActionKind::Play, ActionKind::More]);
        let mut view = page();
        draw_page(&mut view, &actions, &[seasons(1..2), cast()], None);
        press(&mut view, Action::Down, 2);
        press(&mut view, Action::Right, 3);
        let sections = [at(seasons(0..2), 10, None), at(cast(), 4, None)];
        let mut to_button = view.clone();
        let place = Some(FocusPlace::Action(1));
        assert!(draw_page(&mut to_button, &actions, &sections, place));
        assert_eq!(to_button.expanded(), Some(1));
        // The row it left rests on the card the host remembers.
        assert_eq!(to_button.rail(0).focus(), 10);
        let card = |section, column| Some(FocusPlace::Card { section, column });
        let mut to_card = view.clone();
        assert!(draw_page(&mut to_card, &actions, &sections, card(1, 4)));
        assert_eq!(focused(&to_card).map(|(id, _)| id), Some("cast4"));
        for gone in [Some(FocusPlace::Action(2)), card(0, 16), card(2, 0)] {
            let mut stays = view.clone();
            assert!(!draw_page(&mut stays, &actions, &sections, gone));
            assert_eq!(focused(&stays), Some(("episodes11", 3)));
        }
    }

    #[test]
    fn focus_stays_on_its_own_one_of_two_cards_with_the_same_id() {
        let mut twice = cast();
        twice.cards[6].id = twice.cards[2].id.clone();
        let mut view = page();
        draw(&mut view, &[twice.clone()]);
        press(&mut view, Action::Down, 1);
        for column in 0..20 {
            assert_eq!(drawn(&view, &[twice.clone()]), view);
            assert_eq!(view.card(), Some((0, column)));
            press(&mut view, Action::Right, 1);
        }
    }

    #[test]
    fn the_rows_go_where_the_host_says_while_focus_is_on_no_card() {
        let old = [seasons(1..2), cast()];
        let new = [at(seasons(0..2), 9, None), at(cast(), 7, 0)];
        for keys in [0, 1] {
            let mut view = page();
            draw(&mut view, &old);
            press(&mut view, Action::Down, keys);
            assert_eq!(view.card(), None);
            let after = drawn(&view, &new);
            assert_eq!(after, as_told(&view, &new, None));
            assert_eq!(places(&after), [(9, 9), (7, 7)]);
        }
    }
}
