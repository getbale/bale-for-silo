//! The §6.7 focus-memory store (`FocusMemory`) and Browse's return resolution (`resolve_return`). Ids are kept
//! as UTF-16 code units, exactly as C# holds them, so every comparison is .NET's ordinal comparison.

use std::collections::HashSet;

use super::clamp_i64;
use super::layout::SlotLayout;

/// A row or card identity in UTF-16 code units.
pub type Id = Vec<u16>;

/// TvMediaRow.kt: Explore all is a focusable slot after the deduplicated media cards (`BrowseFocus.ExploreAllKey`).
pub fn explore_all_key() -> Id {
    "\0explore-all".encode_utf16().collect()
}

/// One card of a row as C# sees it: its content id and its identity in the row (`BrowseFocus.CardKey`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Card {
    pub content_id: Id,
    pub key: Id,
}

/// A row as C# sees it: id, cards and whether it ends in an Explore all tile.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub id: Id,
    pub cards: Vec<Card>,
    pub explore_all: bool,
}

/// A row's focusable items (`FocusMemory.Items`): cards deduplicated by key (first wins), each as its content id and
/// its progress key when the key is not the content id, then Explore all.
pub fn items(row: &Row) -> Vec<(Id, Option<Id>)> {
    let mut seen = HashSet::new();
    let mut items: Vec<(Id, Option<Id>)> = row
        .cards
        .iter()
        .filter(|card| seen.insert(card.key.as_slice()))
        .map(|card| {
            let progress = (card.key != card.content_id).then(|| card.key.clone());
            (card.content_id.clone(), progress)
        })
        .collect();
    if row.explore_all {
        items.push((explore_all_key(), None));
    }
    items
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FocusMemoryItem {
    pub item_id: Id,
    pub index_hint: i32,
    pub slot_hint: i32,
    pub progress_key: Option<Id>,
}

/// Where a remembered rail puts its focus: the item, its slot and the row's offset.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FocusPosition {
    pub index: i32,
    pub slot: i32,
    pub offset: f64,
}

/// Focus for one landing page entry: identities and hints only, independent of any visual tree.
#[derive(Clone, Debug, Default)]
pub struct FocusMemory {
    /// Insertion order, like the C# dictionary's enumeration while nothing is removed.
    zones: Vec<(Id, FocusMemoryItem)>,
    row_order: Vec<Id>,
    focused_zone: Option<Id>,
    has_input: bool,
}

impl FocusMemory {
    pub fn focused_zone(&self) -> Option<&Id> {
        self.focused_zone.as_ref()
    }

    pub fn zones(&self) -> &[(Id, FocusMemoryItem)] {
        &self.zones
    }

    pub fn zone(&self, id: &[u16]) -> Option<&FocusMemoryItem> {
        self.zones
            .iter()
            .find(|(z, _)| z == id)
            .map(|(_, item)| item)
    }

    pub fn has_input(&self) -> bool {
        self.has_input
    }

    pub fn note_input(&mut self) {
        self.has_input = true;
    }

    /// After a viewer move or an explicit restore takes focus: `rows` are the page's row ids in order, `row` the
    /// focused one, `item` its card (an entry of [`items`]) at `index`, shown in `slot`.
    pub fn remember(
        &mut self,
        rows: &[Id],
        row: &[u16],
        item: (Id, Option<Id>),
        index: i32,
        slot: i32,
        layout: &SlotLayout,
    ) {
        self.remember_card(row, item, index, slot, layout, true);
        self.row_order = rows.to_vec();
        let order = &self.row_order;
        self.zones.retain(|(z, _)| order.contains(z));
    }

    /// Remember an already ordered rail item. Detail captures the positions of all its rails
    /// before departure, with just the invoking rail owning focus (RT-1 through RT-3).
    pub fn remember_card(
        &mut self,
        row: &[u16],
        item: (Id, Option<Id>),
        index: i32,
        slot: i32,
        layout: &SlotLayout,
        focused: bool,
    ) {
        let slot = clamp_i64(i64::from(slot), 0, i64::from(layout.visible_slots) - 1) as i32;
        let memory = FocusMemoryItem {
            item_id: item.0,
            index_hint: index,
            slot_hint: slot,
            progress_key: item.1,
        };
        if focused {
            self.focused_zone = Some(row.to_vec());
        }
        match self.zones.iter_mut().find(|(z, _)| z == row) {
            Some(entry) => entry.1 = memory,
            None => self.zones.push((row.to_vec(), memory)),
        }
    }

    /// Keep the latest order containing the focused row for the neighbour rule.
    pub fn observe_rows(&mut self, rows: &[Id]) {
        if let Some(id) = &self.focused_zone
            && rows.contains(id)
        {
            self.row_order = rows.to_vec();
        }
    }

    /// Index in the visible rows, or `None` for an empty page: the focused row, else the nearest surviving row
    /// below it in the old order, then above, else the same position.
    pub fn resolve_zone(&self, rows: &[Id]) -> Option<i32> {
        if rows.is_empty() {
            return None;
        }
        let Some(focused) = self.focused_zone.as_ref().filter(|_| self.has_input) else {
            return Some(0);
        };
        let index_of = |id: &Id| rows.iter().position(|row| row == id);
        if let Some(index) = index_of(focused) {
            return Some(index as i32);
        }
        let previous = self.row_order.iter().position(|id| id == focused);
        let previous = previous.map_or(-1, |p| p as i64);
        let start = (previous + 1) as usize;
        if let Some(below) = self.row_order.iter().skip(start).find_map(index_of) {
            return Some(below as i32);
        }
        if previous >= 1
            && let Some(above) = self.row_order[..previous as usize]
                .iter()
                .rev()
                .find_map(index_of)
        {
            return Some(above as i32);
        }
        Some(clamp_i64(previous, 0, rows.len() as i64 - 1) as i32)
    }

    /// The remembered card of `row` (by id, else progress key, else index hint clamped), kept in its slot where
    /// the row allows. Default for a row without memory or items.
    pub fn resolve_item(
        &self,
        row: &[u16],
        items: &[(Id, Option<Id>)],
        layout: &SlotLayout,
    ) -> FocusPosition {
        let Some(memory) = self.zone(row) else {
            return FocusPosition::default();
        };
        if items.is_empty() {
            return FocusPosition::default();
        }
        let by_id = items.iter().position(|(id, _)| *id == memory.item_id);
        let by_key = || {
            let key = memory.progress_key.as_ref()?;
            items
                .iter()
                .position(|(_, progress)| progress.as_ref() == Some(key))
        };
        let count = items.len() as i64;
        let index = by_id.or_else(by_key).map_or_else(
            || clamp_i64(i64::from(memory.index_hint), 0, count - 1),
            |i| i as i64,
        ) as i32;
        let (slot, offset) = layout.offset_for_slot(index, memory.slot_hint, count as i32);
        FocusPosition {
            index,
            slot,
            offset,
        }
    }
}

/// `BrowseReturnTarget`: the section and card to go back to, with index fallbacks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReturnTarget {
    pub section_id: Id,
    pub item_id: Id,
    pub section_index: i32,
    pub item_index: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ReturnPosition {
    pub section_index: i32,
    pub item_index: i32,
}

/// TvSkylineSectionFeed.kt: resolve against the rendered rows (those with cards), by identity before index. Never
/// follows a removed section's card into a copy in another row. A row draws each of its cards, also a title it holds twice:
/// the remembered place wins between the two.
pub fn resolve_return(rows: &[Row], target: Option<&ReturnTarget>) -> Option<ReturnPosition> {
    let visible: Vec<&Row> = rows.iter().filter(|row| !row.cards.is_empty()).collect();
    if visible.is_empty() {
        return None;
    }
    let Some(target) = target else {
        return Some(ReturnPosition::default());
    };
    let found = visible.iter().position(|row| row.id == target.section_id);
    let section_index = found.unwrap_or_else(|| {
        clamp_i64(i64::from(target.section_index), 0, visible.len() as i64 - 1) as usize
    });
    let section = visible[section_index];
    let mut keys: Vec<&[u16]> = section
        .cards
        .iter()
        .map(|card| card.key.as_slice())
        .collect();
    let explore = explore_all_key();
    if section.explore_all {
        keys.push(&explore);
    }
    let remembered = clamp_i64(i64::from(target.item_index), 0, keys.len() as i64 - 1) as usize;
    let item = target.item_id.as_slice();
    let item_index = found
        .filter(|_| keys[remembered] != item)
        .and_then(|_| keys.iter().position(|key| *key == item))
        .unwrap_or(remembered);
    Some(ReturnPosition {
        section_index: section_index as i32,
        item_index: item_index as i32,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(text: &str) -> Id {
        text.encode_utf16().collect()
    }

    fn row(name: &str, cards: &[&str], explore_all: bool) -> Row {
        Row {
            id: id(name),
            cards: cards
                .iter()
                .map(|c| Card {
                    content_id: id(c),
                    key: id(c),
                })
                .collect(),
            explore_all,
        }
    }

    fn ids(rows: &[&Row]) -> Vec<Id> {
        rows.iter().map(|r| r.id.clone()).collect()
    }

    #[test]
    fn back_follows_the_card_by_identity_and_keeps_its_slot() {
        let layout = SlotLayout::home_landscape();
        let recent = row("recent", &["a", "b", "c", "d", "e", "f"], false);
        let other = row("other", &["c", "a"], false);
        let mut memory = FocusMemory::default();
        memory.note_input();
        let order = ids(&[&recent, &other]);
        memory.remember(&order, &other.id, items(&other)[1].clone(), 1, 1, &layout);
        memory.remember(&order, &recent.id, items(&recent)[2].clone(), 2, 2, &layout);

        let reordered = row("recent", &["a", "b", "d", "e", "c", "f"], false);
        let new = row("new", &["b"], false);
        assert_eq!(
            memory.resolve_zone(&ids(&[&new, &other, &reordered])),
            Some(2)
        );
        let position = memory.resolve_item(&reordered.id, &items(&reordered), &layout);
        assert_eq!((position.index, position.slot), (4, 2));
        assert_eq!(position.offset, 2.0 * layout.pitch());
        let position = memory.resolve_item(&other.id, &items(&other), &layout);
        assert_eq!(
            (position.index, position.slot, position.offset),
            (1, 1, 0.0)
        );
    }

    #[test]
    fn a_removed_row_falls_to_the_nearest_below_then_above() {
        let layout = SlotLayout::home_poster();
        let (a, b, c) = (
            row("a", &["1"], false),
            row("b", &["1"], false),
            row("c", &["1"], false),
        );
        let mut memory = FocusMemory::default();
        memory.note_input();
        memory.remember(
            &ids(&[&a, &b, &c]),
            &b.id,
            items(&b)[0].clone(),
            0,
            0,
            &layout,
        );
        assert_eq!(memory.resolve_zone(&ids(&[&c, &a])), Some(0));
        assert_eq!(
            memory.resolve_zone(&ids(&[&row("x", &[], false), &a])),
            Some(1)
        );
        assert_eq!(memory.resolve_zone(&ids(&[&row("x", &[], false)])), Some(0));
        assert_eq!(memory.resolve_zone(&[]), None);
    }

    #[test]
    fn explore_all_is_a_remembered_target() {
        let layout = SlotLayout::home_poster();
        let cards: Vec<String> = (0..20).map(|i| format!("m{i}")).collect();
        let names: Vec<&str> = cards.iter().map(String::as_str).collect();
        let recent = row("recent", &names, true);
        let list = items(&recent);
        assert_eq!(list.len(), 21);
        let mut memory = FocusMemory::default();
        memory.note_input();
        memory.remember(
            &ids(&[&recent]),
            &recent.id,
            list[20].clone(),
            20,
            7,
            &layout,
        );
        let position = memory.resolve_item(&recent.id, &list, &layout);
        assert_eq!(
            (position.index, position.slot, position.offset),
            (20, 7, 1404.0)
        );

        // Three cards fewer on return: Explore all is still found by its key, at the new end.
        let shorter = row("recent", &names[..17], true);
        let position = memory.resolve_item(&shorter.id, &items(&shorter), &layout);
        assert_eq!(
            (position.index, position.slot, position.offset),
            (17, 7, 1080.0)
        );
    }

    #[test]
    fn return_resolution_never_follows_a_removed_section() {
        let rows = [
            row("progress", &["m1"], false),
            row("recent", &["m1", "m2", "m3"], true),
        ];
        let target = ReturnTarget {
            section_id: id("gone"),
            item_id: id("m3"),
            section_index: 4,
            item_index: 2,
        };
        let r = resolve_return(&rows, Some(&target)).unwrap();
        assert_eq!((r.section_index, r.item_index), (1, 2));
        let explore = ReturnTarget {
            section_id: id("recent"),
            item_id: explore_all_key(),
            section_index: 0,
            item_index: 0,
        };
        let r = resolve_return(&rows, Some(&explore)).unwrap();
        assert_eq!((r.section_index, r.item_index), (1, 3));
        assert_eq!(resolve_return(&[], None), None);
    }

    #[test]
    fn return_resolution_counts_every_card_of_a_row_that_holds_a_title_twice() {
        let rows = [row("recent", &["m1", "m1", "m2"], true)];
        let column = |item: Id, item_index| {
            let target = ReturnTarget {
                section_id: id("recent"),
                item_id: item,
                section_index: 0,
                item_index,
            };
            resolve_return(&rows, Some(&target)).unwrap().item_index
        };
        assert_eq!(column(id("m2"), 0), 2);
        assert_eq!(column(explore_all_key(), 0), 3);
        assert_eq!([column(id("m1"), 0), column(id("m1"), 1)], [0, 1]);
        assert_eq!(column(id("m1"), 2), 0);
        assert_eq!(column(id("gone"), 2), 2);
    }
}
