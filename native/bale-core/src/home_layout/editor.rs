//! What Customize Home edits (silo-apple HomeSectionsEditorModel.swift): the whole list of rows, in memory. Hidden rows keep
//! their places in it, so that moving visible rows never disturbs the server's order around them.

use std::collections::hash_map::RandomState;
use std::hash::BuildHasher;

use super::overrides::overrides;
use super::{HomeLayout, ITEM_LIMIT, Override, Row, Source, next_append_position};
use crate::dotnet::eq_ignore_case;

#[derive(Debug)]
pub struct Editor {
    rows: Vec<Row>,
    /// As they were read.
    read: Vec<Row>,
    saved: Vec<Override>,
}

impl Editor {
    pub fn new(layout: HomeLayout) -> Self {
        Self {
            read: layout.rows.clone(),
            rows: layout.rows,
            saved: layout.saved,
        }
    }

    /// In the profile's order, hidden rows in their places.
    pub fn rows(&self) -> &[Row] {
        &self.rows
    }

    pub fn visible(&self) -> impl Iterator<Item = &Row> {
        self.rows.iter().filter(|row| !row.hidden)
    }

    /// As the page shows them: the visible ones, then the hidden ones.
    pub fn shown(&self) -> impl Iterator<Item = &Row> {
        let hidden = self.rows.iter().filter(|row| row.hidden);
        self.visible().chain(hidden)
    }

    pub fn row(&self, id: &str) -> Option<&Row> {
        self.rows.iter().find(|row| row.id == id)
    }

    pub fn has_changes(&self) -> bool {
        self.rows != self.read
    }

    /// Puts back what [`Self::rows`] gave earlier.
    pub fn restore(&mut self, rows: Vec<Row>) {
        self.rows = rows;
    }

    /// All that is to be saved. `new_id` is asked once for every change that has no id yet, in their order.
    pub fn overrides(&self, new_id: impl FnMut() -> String) -> Vec<Override> {
        overrides(&self.rows, &self.read, &self.saved, new_id)
    }

    // ---- Edits. False: nothing changed.

    /// One place up (-1) or down (1) among the visible rows, never past their ends.
    pub fn step(&mut self, id: &str, by: i32) -> bool {
        self.reorder_visible(id, |visible, at| {
            let to = at.checked_add_signed(by as isize);
            let to = to.filter(|to| *to < visible.len());
            to.inspect(|to| visible.swap(at, *to)).is_some()
        })
    }

    /// A hidden row is shown, and comes first of all.
    pub fn move_to_top(&mut self, id: &str) -> bool {
        match self.rows.iter().position(|row| row.id == id) {
            Some(index) if self.rows[index].hidden => {
                self.rows[..=index].rotate_right(1);
                self.rows[0].hidden = false;
                true
            }
            _ => self.reorder_visible(id, |visible, at| {
                visible[..=at].rotate_right(1);
                at > 0
            }),
        }
    }

    /// To the end of the visible rows.
    pub fn move_to_bottom(&mut self, id: &str) -> bool {
        self.reorder_visible(id, |visible, at| {
            visible[at..].rotate_left(1);
            at + 1 < visible.len()
        })
    }

    pub fn set_hidden(&mut self, id: &str, hidden: bool) -> bool {
        let row = self.rows.iter_mut().find(|row| row.id == id);
        let Some(row) = row.filter(|row| row.hidden != hidden) else {
            return false;
        };
        row.hidden = hidden;
        true
    }

    /// Only a row that the profile added.
    pub fn delete(&mut self, id: &str) -> bool {
        let count = self.rows.len();
        self.rows.retain(|row| !(row.is_custom && row.id == id));
        self.rows.len() < count
    }

    /// A visible row shows it already.
    pub fn has(&self, source: &Source) -> bool {
        self.visible().any(|row| row.shows(source))
    }

    /// Adds a row at the end, with this id. A hidden one that shows the same under the same title, and is otherwise as a new
    /// one, is shown in its place. The answer is the id of the row that shows it now.
    pub fn add(&mut self, title: &str, source: &Source, id: String) -> String {
        let is_same = |row: &&mut Row| {
            row.hidden
                && row.item_limit == ITEM_LIMIT
                && !row.featured
                && row.shows(source)
                && eq_ignore_case(Some(&row.name()), title)
        };
        if let Some(row) = self.rows.iter_mut().find(is_same) {
            row.hidden = false;
            return row.id.clone();
        }
        self.rows.push(Row {
            id: id.clone(),
            section_type: source.section_type().to_owned(),
            title: title.to_owned(),
            default_title: title.to_owned(),
            featured: false,
            item_limit: ITEM_LIMIT,
            hidden: false,
            is_custom: true,
            customized: true,
            position: next_append_position(self.rows.iter().map(|row| row.position)),
            config: source.config(),
        });
        id
    }

    /// HomeSectionsEditorModel.reorderVisibleSlots: `change` gets the places of the visible rows in the list and this row's
    /// among them, and says whether it changed their order.
    fn reorder_visible(
        &mut self,
        id: &str,
        change: impl FnOnce(&mut [usize], usize) -> bool,
    ) -> bool {
        let places = 0..self.rows.len();
        let slots: Vec<usize> = places.filter(|&i| !self.rows[i].hidden).collect();
        let Some(at) = slots.iter().position(|&i| self.rows[i].id == id) else {
            return false;
        };
        let mut order = slots.clone();
        if !change(&mut order, at) {
            return false;
        }
        let before = self.rows.clone();
        for (slot, row) in slots.into_iter().zip(order) {
            self.rows[slot].clone_from(&before[row]);
        }
        true
    }
}

/// An id for a new row: a random UUID, as the server's own are.
pub fn new_id() -> String {
    // The keys of each hasher are another random number.
    let random = || RandomState::new().hash_one(0);
    let (high, low) = (random(), random());
    let version = (high & !0xF000) | 0x4000;
    let variant = (low & (u64::MAX >> 2)) | (1 << 63);
    format!(
        "{:08x}-{:04x}-{:04x}-{:04x}-{:012x}",
        version >> 32,
        (version >> 16) & 0xFFFF,
        version & 0xFFFF,
        variant >> 48,
        variant & 0xFFFF_FFFF_FFFF,
    )
}

#[cfg(test)]
mod tests;
