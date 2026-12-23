//! The §6.7 focus-memory store (`FocusMemory`) and Browse's return resolution (`resolve_return`). Ids are kept
//! as UTF-16 code units, exactly as C# holds them, so every comparison is .NET's ordinal comparison.

use super::clamp_i64;
use super::layout::SlotLayout;

/// A row or card identity in UTF-16 code units.
pub type Id = Vec<u16>;

/// TvMediaRow.kt: Explore all is a focusable slot after the cards (`BrowseFocus.ExploreAllKey`).
pub fn explore_all_key() -> Id {
    "\0explore-all".encode_utf16().collect()
}

/// A row to go back to: its id, each card's identity in it and whether it ends in an Explore all tile.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub id: Id,
    pub cards: Vec<Id>,
    pub explore_all: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FocusMemoryItem {
    pub item_id: Id,
    pub index_hint: i32,
    pub slot_hint: i32,
}

/// Where a remembered rail puts its focus: the item, its slot and the row's offset.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FocusPosition {
    pub index: i32,
    pub slot: i32,
    pub offset: f64,
}

/// Focus for one page entry: identities and hints only, independent of any visual tree.
#[derive(Clone, Debug, Default)]
pub struct FocusMemory {
    /// Insertion order, like the C# dictionary's enumeration while nothing is removed.
    zones: Vec<(Id, FocusMemoryItem)>,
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

    /// Remembers a card of a rail and the slot it is shown in, after a viewer move or an explicit restore takes focus.
    /// Not `focused`: the rail's place alone, while focus is elsewhere (RT-1 through RT-3).
    pub fn remember_card(
        &mut self,
        row: &[u16],
        item: Id,
        index: i32,
        slot: i32,
        layout: &SlotLayout,
        focused: bool,
    ) {
        let slot = clamp_i64(i64::from(slot), 0, i64::from(layout.visible_slots) - 1) as i32;
        let memory = FocusMemoryItem {
            item_id: item,
            index_hint: index,
            slot_hint: slot,
        };
        if focused {
            self.focused_zone = Some(row.to_vec());
        }
        match self.zones.iter_mut().find(|(z, _)| z == row) {
            Some(entry) => entry.1 = memory,
            None => self.zones.push((row.to_vec(), memory)),
        }
    }

    /// The remembered card of `row` (by id, else index hint clamped), kept in its slot where the row allows. Default
    /// for a row without memory or items.
    pub fn resolve_item(&self, row: &[u16], items: &[Id], layout: &SlotLayout) -> FocusPosition {
        let Some(memory) = self.zone(row) else {
            return FocusPosition::default();
        };
        if items.is_empty() {
            return FocusPosition::default();
        }
        let by_id = items.iter().position(|id| *id == memory.item_id);
        let count = items.len() as i64;
        let index = by_id.map_or_else(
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
    let mut keys: Vec<&[u16]> = section.cards.iter().map(Vec::as_slice).collect();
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
            cards: ids(cards),
            explore_all,
        }
    }

    fn ids(names: &[&str]) -> Vec<Id> {
        names.iter().map(|name| id(name)).collect()
    }

    #[test]
    fn back_follows_the_card_by_identity_and_keeps_its_slot() {
        let layout = SlotLayout::home_landscape();
        let (recent, other) = (id("recent"), id("other"));
        let mut memory = FocusMemory::default();
        memory.remember_card(&other, id("a"), 1, 1, &layout, true);
        memory.remember_card(&recent, id("c"), 2, 2, &layout, true);
        assert_eq!(memory.focused_zone(), Some(&recent));

        let reordered = ids(&["a", "b", "d", "e", "c", "f"]);
        let position = memory.resolve_item(&recent, &reordered, &layout);
        assert_eq!((position.index, position.slot), (4, 2));
        assert_eq!(position.offset, 2.0 * layout.pitch());
        let position = memory.resolve_item(&other, &ids(&["c", "a"]), &layout);
        assert_eq!(
            (position.index, position.slot, position.offset),
            (1, 1, 0.0)
        );

        // Gone, so the card at its old place; a rail nothing is remembered of starts at its first card.
        let position = memory.resolve_item(&recent, &ids(&["a", "b", "d"]), &layout);
        assert_eq!((position.index, position.slot), (2, 2));
        let position = memory.resolve_item(&id("new"), &ids(&["b"]), &layout);
        assert_eq!(position, FocusPosition::default());
    }

    #[test]
    fn the_last_card_keeps_its_slot_in_a_shorter_rail() {
        let layout = SlotLayout::home_poster();
        let recent = id("recent");
        let mut cards: Vec<Id> = (0..=20).map(|i| id(&format!("m{i}"))).collect();
        let mut memory = FocusMemory::default();
        memory.remember_card(&recent, id("m20"), 20, 7, &layout, true);
        let position = memory.resolve_item(&recent, &cards, &layout);
        assert_eq!(
            (position.index, position.slot, position.offset),
            (20, 7, 1404.0)
        );

        // Three cards fewer on return: it is still found by its id, at the new end.
        cards.drain(17..20);
        let position = memory.resolve_item(&recent, &cards, &layout);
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
