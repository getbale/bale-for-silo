//! What stays of the title page's rows from one drawing to the next (behavior-spec PM-Series-6: the episodes that arrive
//! replace the skeleton cards in place): the rows that keep their view, and in them the cards that keep theirs.

use std::collections::BTreeMap;

use crate::detail_page::{Section, SectionCard, SectionShape};

/// The new section that each old one's view goes on with, if any; each new one at most once. The one that draws the same,
/// wherever a late row has moved it, else the same row with other cards ([`carry`]). The place its rail rests in is not
/// drawn: the view moves there.
pub fn retained_sections(old: &[Section], new: &[Section]) -> Vec<Option<usize>> {
    let mut used = vec![false; new.len()];
    let mut take = |section: &Section, goes_on: fn(&Section, &Section) -> bool| {
        let at = (0..new.len()).find(|&at| !used[at] && goes_on(section, &new[at]))?;
        used[at] = true;
        Some(at)
    };
    let same = |section| take(section, Section::draws_like);
    let mut kept: Vec<_> = old.iter().map(same).collect();
    for (section, kept) in old.iter().zip(&mut kept) {
        if kept.is_none() {
            *kept = take(section, Section::is_same_row);
        }
    }
    kept
}

/// How the cards of a row go over into its next drawing.
#[derive(Debug, Default, PartialEq)]
pub struct Carried {
    /// The cards that stay: the column each had, and the one it has now.
    pub cards: BTreeMap<usize, usize>,
    /// By how many columns the focused card has moved, else the first one that stays: a strip counted from there leaves
    /// them where they are on the screen. None: no card stays.
    pub shift: Option<isize>,
}

/// Which of the cards at `drawn`, the columns of `old` that the page has drawn, `new` draws the same, and where.
/// `focused`: the column under focus.
pub fn carry(
    old: &Section,
    new: &Section,
    drawn: impl IntoIterator<Item = usize>,
    focused: Option<usize>,
) -> Carried {
    let mut cards = BTreeMap::new();
    let mut shift = 0;
    for column in drawn {
        let stays = |at: &usize| {
            new.cards
                .get(*at)
                .is_some_and(|card| card.draws_like(&old.cards[column]))
                && !cards.values().any(|taken| taken == at)
        };
        // Mostly as far on as the one before it.
        let next = column.checked_add_signed(shift).filter(stays);
        if let Some(at) = next.or_else(|| (0..new.cards.len()).find(stays)) {
            shift = at as isize - column as isize;
            cards.insert(column, at);
        }
    }
    let anchor = focused
        .and_then(|column| cards.get_key_value(&column))
        .or_else(|| cards.first_key_value());
    let shift = anchor.map(|(&was, &is)| is as isize - was as isize);
    Carried { cards, shift }
}

impl Section {
    /// All but the card its rail rests on and that card's slot are the same.
    fn draws_like(&self, other: &Self) -> bool {
        let Self {
            kind,
            title,
            count,
            shape,
            cards,
            facts,
            tabs,
            selected,
            remember: _,
            remember_slot: _,
            skeletons,
            awaited,
            empty,
        } = self;
        (kind, title, count, shape) == (&other.kind, &other.title, &other.count, &other.shape)
            && (tabs, selected, skeletons, awaited, empty)
                == (
                    &other.tabs,
                    &other.selected,
                    &other.skeletons,
                    &other.awaited,
                    &other.empty,
                )
            && (cards, facts) == (&other.cards, &other.facts)
    }

    /// The same rail with other cards, season tabs or skeleton cards: what is drawn around them is the same.
    fn is_same_row(&self, other: &Self) -> bool {
        let rail = |section: &Self| {
            section.shape != SectionShape::Facts && !section.awaited && section.shown()
        };
        self.kind.is_some()
            && (&self.kind, &self.title, &self.count, self.shape)
                == (&other.kind, &other.title, &other.count, other.shape)
            && self.tabs.is_empty() == other.tabs.is_empty()
            // The count shows only for more cards than there are slots.
            && (self.count.is_none() || self.cards.len() == other.cards.len())
            && rail(self)
            && rail(other)
    }
}

impl SectionCard {
    /// The same card with the same looks. Its name and its season are told, not drawn.
    fn draws_like(&self, other: &Self) -> bool {
        let Self {
            id,
            name: _,
            face,
            art,
            role,
            season: _,
            explore,
            gap,
        } = self;
        (id, face, art, role, explore, gap)
            == (
                &other.id,
                &other.face,
                &other.art,
                &other.role,
                &other.explore,
                &other.gap,
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::card_art::CardArt;
    use crate::detail_page::GapWords;
    use crate::detail_page::SeasonTab;
    use std::ops::Range;

    #[test]
    fn late_rows_keep_matching_sections_and_reject_changed_pictures() {
        let cast = Section {
            shape: SectionShape::Cast,
            ..Default::default()
        };
        let mut row = Section {
            cards: vec![SectionCard::default()],
            ..Default::default()
        };
        let old = [cast.clone(), row.clone(), row.clone()];
        let new = [Section::default(), cast, row.clone()];
        assert_eq!(retained_sections(&old, &new), [Some(1), Some(2), None]);
        row.cards[0].art = CardArt::Cover("changed".into());
        assert_eq!(retained_sections(&old, &[row]), [None, None, None]);
    }

    const CHANGES: [fn(&mut Section); 11] = [
        |s| s.cards[2].id = "id".into(),
        |s| s.tabs[0].count = "3 left".into(),
        |s| s.selected = 1,
        |s| s.skeletons = (0, 8),
        |s| s.empty = Some("No episodes".into()),
        |s| s.kind = Some("cast".into()),
        |s| s.title = "Cast".into(),
        |s| s.count = Some("3".into()),
        |s| s.shape = SectionShape::Cast,
        |s| s.awaited = true,
        |s| s.tabs.clear(),
    ];

    fn kept(old: &Section, change: impl Fn(&mut Section)) -> bool {
        let mut new = old.clone();
        change(&mut new);
        retained_sections(std::slice::from_ref(old), &[new]) == [Some(0)]
    }

    #[test]
    fn a_row_without_a_kind_that_differs_in_anything_but_its_place_is_drawn_again() {
        let old = Section {
            cards: vec![SectionCard::default(); 3],
            tabs: vec![SeasonTab::default()],
            ..Default::default()
        };
        assert!(kept(&old, |_| {}));
        assert!(kept(&old, |s| s.remember = Some(2)));
        assert!(kept(&old, |s| (s.remember, s.remember_slot) = (Some(2), Some(1))));
        for (k, change) in CHANGES.into_iter().enumerate() {
            assert!(!kept(&old, change), "change {k}");
        }
        assert!(!kept(&old, |s| s.facts = vec![("Studio".into(), "Name".into())]));
    }

    #[test]
    fn a_row_keeps_its_view_while_what_surrounds_its_cards_stays() {
        let old = episodes(0..3);
        for (k, change) in CHANGES.into_iter().enumerate() {
            assert_eq!(kept(&old, change), k < 5, "change {k}");
        }
        // Without its cards it stays for its tabs, and goes when it has none.
        assert!(kept(&old, |s| s.cards.clear()));
        let related = Section {
            kind: Some("related".into()),
            cards: old.cards.clone(),
            ..Section::default()
        };
        assert!(kept(&related, |s| s.cards.truncate(1)));
        assert!(!kept(&related, |s| s.cards.clear()));
        // Its count shows or not by how many cards it has.
        let counted = Section {
            count: Some("3".into()),
            ..related
        };
        assert!(kept(&counted, |s| s.cards[0].id.clear()));
        assert!(!kept(&counted, |s| s.cards.truncate(1)));
        // The facts are one drawing.
        let facts = Section {
            kind: Some("details".into()),
            shape: SectionShape::Facts,
            facts: vec![("Studio".into(), "Name".into())],
            ..Section::default()
        };
        assert!(kept(&facts, |_| {}));
        assert!(!kept(&facts, |s| s.facts[0].1.clear()));
    }

    #[test]
    fn a_row_that_draws_the_same_goes_before_one_of_the_same_kind() {
        let (old, other) = (episodes(0..3), episodes(0..4));
        let new = [other.clone(), old.clone()];
        assert_eq!(
            retained_sections(std::slice::from_ref(&old), &new),
            [Some(1)]
        );
        assert_eq!(
            retained_sections(&[old.clone(), old], &new),
            [Some(1), Some(0)]
        );
    }

    /// `cards` of the episodes of a series with one season.
    fn episodes(cards: Range<usize>) -> Section {
        let card = |n| SectionCard {
            id: format!("episode{n}"),
            ..SectionCard::default()
        };
        Section {
            kind: Some("episodes".into()),
            title: "Episodes".into(),
            shape: SectionShape::Wide,
            cards: cards.map(card).collect(),
            tabs: vec![SeasonTab::default()],
            ..Section::default()
        }
    }

    /// What stays of `old`'s cards at `drawn`, as pairs of columns, and how far the row's place moves.
    fn stay(
        (old, drawn): (&Section, Range<usize>),
        new: &Section,
        focused: Option<usize>,
    ) -> (Vec<(usize, usize)>, Option<isize>) {
        let carried = carry(old, new, drawn, focused);
        (carried.cards.into_iter().collect(), carried.shift)
    }

    #[test]
    fn the_cards_stay_when_others_come_or_go_beside_them() {
        let old = episodes(20..30);
        let on = |by: usize| (3..9).map(|c| (c, c + by)).collect::<Vec<_>>();
        assert_eq!(stay((&old, 3..9), &old, None), (on(0), Some(0)));
        assert_eq!(
            stay((&old, 3..9), &episodes(20..45), Some(5)),
            (on(0), Some(0))
        );
        assert_eq!(
            stay((&old, 3..9), &episodes(8..45), Some(5)),
            (on(12), Some(12))
        );
        // The first two of them are gone with the season before.
        let gone = (vec![(5, 0), (6, 1), (7, 2), (8, 3)], Some(-5));
        assert_eq!(stay((&old, 3..9), &episodes(25..45), Some(8)), gone);
        // None is left, or there is none.
        let none = (Vec::new(), None);
        assert_eq!(stay((&old, 3..9), &episodes(40..45), Some(5)), none);
        assert_eq!(stay((&old, 3..9), &episodes(0..0), Some(5)), none);
        assert_eq!(stay((&old, 0..0), &old, None), none);
    }

    #[test]
    fn a_card_that_looks_different_is_drawn_again_and_the_others_stay() {
        let old = episodes(0..6);
        let but = |column: usize| {
            let others = (0..6).filter(|&c| c != column);
            (others.map(|c| (c, c)).collect::<Vec<_>>(), Some(0))
        };
        let changes: [fn(&mut SectionCard); 6] = [
            |card| card.id = "another".into(),
            |card| card.face.title = "Title".into(),
            |card| card.art = CardArt::Cover("changed".into()),
            |card| card.role = "Role".into(),
            |card| card.explore = true,
            |card| card.gap = Some(GapWords::default()),
        ];
        for change in changes {
            let mut new = old.clone();
            change(&mut new.cards[2]);
            // Also the one under focus.
            for focused in [Some(2), Some(4), None] {
                assert_eq!(stay((&old, 0..6), &new, focused), but(2));
            }
        }
        // What the page tells of a card isn't drawn.
        let mut new = old.clone();
        (new.cards[2].name, new.cards[2].season) = ("Name".into(), Some(1));
        assert_eq!(stay((&old, 0..6), &new, None), but(6));
    }

    #[test]
    fn the_row_stays_where_the_focused_card_is() {
        let old = episodes(0..6);
        let mut new = old.clone();
        new.cards.insert(3, SectionCard::default());
        let cards = vec![(0, 0), (1, 1), (2, 2), (3, 4), (4, 5), (5, 6)];
        for (focused, shift) in [(Some(1), 0), (Some(3), 1), (Some(5), 1), (None, 0)] {
            assert_eq!(
                stay((&old, 0..6), &new, focused),
                (cards.clone(), Some(shift))
            );
        }
        // The order may change as well.
        new = old.clone();
        new.cards.swap(1, 4);
        let cards = vec![(0, 0), (1, 4), (2, 2), (3, 3), (4, 1), (5, 5)];
        assert_eq!(stay((&old, 0..6), &new, Some(1)), (cards, Some(3)));
    }

    #[test]
    fn cards_that_look_alike_keep_their_order() {
        let alike = Section {
            cards: vec![SectionCard::default(); 9],
            ..episodes(0..0)
        };
        let same = |columns: Range<usize>| columns.map(|c| (c, c)).collect::<Vec<_>>();
        assert_eq!(stay((&alike, 4..9), &alike, Some(6)), (same(4..9), Some(0)));
        let fewer = Section {
            cards: vec![SectionCard::default(); 6],
            ..alike.clone()
        };
        let (cards, _) = stay((&alike, 4..9), &fewer, Some(6));
        let places: std::collections::BTreeSet<_> = cards.iter().map(|&(_, at)| at).collect();
        assert_eq!((cards.len(), places.len()), (5, 5));
    }
}
