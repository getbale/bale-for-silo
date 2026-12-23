//! Which card a return to a page's rows lands on (`resolve_return`, behavior-spec RT-3). Ids are kept as UTF-16 code
//! units, exactly as C# holds them, so every comparison is .NET's ordinal comparison.

use super::clamp_i64;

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
