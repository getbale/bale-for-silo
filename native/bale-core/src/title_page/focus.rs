//! Where focus is on the page, the card each of its rows was left on, and where focus goes in a drawing (behavior-spec.md
//! RT-1 to RT-4, FR-6 and FR-7). `bale_ui.dll` moves focus; the page only says where it goes when its card has another place
//! or what had it is gone.

use std::collections::BTreeMap;

use crate::catalog::title_json::{Place, Section, SectionKind, TitleJson};

#[derive(Clone, Debug, PartialEq)]
pub enum Spot {
    Card(CardSpot),
    /// A button, by its kind.
    Action(String),
    /// A season's tab, by its number.
    Tab(i64),
    Synopsis,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CardSpot {
    pub row: SectionKind,
    pub item: String,
    /// Its place in the drawing that was on screen, for when the card is gone.
    pub column: usize,
    /// The visible slot it was in.
    pub slot: usize,
}

/// The card a row was left on.
#[derive(Debug)]
struct Memory {
    item: String,
    column: usize,
    slot: usize,
    /// The next drawing puts the card in its slot; later ones leave the row where it is.
    is_due: bool,
}

#[derive(Debug, Default)]
pub struct Focus {
    at: Option<Spot>,
    rows: BTreeMap<SectionKind, Memory>,
}

/// What a drawing doesn't say about the page's rows.
pub struct Rows {
    pub is_series: bool,
    /// Those whose cards are still being read.
    pub to_come: Vec<SectionKind>,
}

impl Focus {
    pub fn moved(&mut self, to: Option<Spot>) {
        self.at = to;
    }

    pub fn is_on_tab(&self, number: i64) -> bool {
        self.at == Some(Spot::Tab(number))
    }

    pub fn remembered(&self, row: SectionKind) -> Option<&str> {
        self.rows.get(&row).map(|memory| memory.item.as_str())
    }

    /// Focus is on this card, so its row is left on it.
    pub fn remember(&mut self, card: &CardSpot) {
        let memory = Memory {
            item: card.item.clone(),
            column: card.column,
            slot: card.slot,
            is_due: false,
        };
        self.rows.insert(card.row, memory);
    }

    /// Puts a row on a card, in this visible slot of its next drawing.
    pub fn rest(&mut self, row: SectionKind, item: &str, slot: usize) {
        let memory = Memory {
            item: item.to_owned(),
            column: 0,
            slot,
            is_due: true,
        };
        self.rows.insert(row, memory);
    }

    pub fn forget(&mut self, row: SectionKind) {
        self.rows.remove(&row);
    }

    /// The row's card goes by another id from now on.
    pub fn rename(&mut self, row: SectionKind, item: &str) {
        if let Some(memory) = self.rows.get_mut(&row) {
            item.clone_into(&mut memory.item);
        }
    }

    /// Puts the episodes on the remembered one: cards come and go before it. Gives the rows that were put in a slot, for
    /// [`Focus::drawn`].
    pub fn place_rows(&self, sections: &mut [Section]) -> Vec<SectionKind> {
        let mut placed = Vec::new();
        for section in sections {
            if section.kind != SectionKind::Episodes {
                continue;
            }
            let Some(memory) = self.rows.get(&section.kind) else {
                continue;
            };
            section.remember = section.column_of(&memory.item, memory.column);
            if section.remember.is_some() && memory.is_due {
                section.remember_slot = Some(memory.slot);
                placed.push(section.kind);
            }
        }
        placed
    }

    /// A slot is for one drawing only.
    pub fn drawn(&mut self, placed: &[SectionKind]) {
        for row in placed {
            if let Some(memory) = self.rows.get_mut(row) {
                memory.is_due = false;
            }
        }
    }

    /// Where focus goes; None when it stays where it is. `rows` is None when only the hero and the buttons are drawn.
    pub fn place(&self, drawing: &TitleJson, rows: Option<&Rows>) -> Option<Place> {
        match self.at.as_ref()? {
            Spot::Card(card) => self.card_place(card, drawing, rows?),
            Spot::Action(kind) if drawing.action(kind).is_none() => play(drawing),
            Spot::Action(_) | Spot::Tab(_) | Spot::Synopsis => None,
        }
    }

    /// Where the card is now; else the card that took its place, else the nearest row, else Play. None while its row is
    /// still being read.
    fn card_place(&self, card: &CardSpot, drawing: &TitleJson, rows: &Rows) -> Option<Place> {
        let sections = &drawing.sections;
        let has_cards = |section: &Section| section.stops() > 0;
        let is_row = |section: &Section| section.kind == card.row && has_cards(section);
        if let Some(section) = sections.iter().position(is_row) {
            let row = &sections[section];
            let column = row.column_of(&card.item, card.column).or(row.remember);
            let column = column.unwrap_or_else(|| card.column.min(row.stops() - 1));
            return Some(Place::Card { section, column });
        }
        if rows.to_come.contains(&card.row) {
            return None;
        }
        let order = |kind: SectionKind| kind.order(rows.is_series);
        let gone = order(card.row);
        let mut below = sections.iter();
        let below = below.position(|row| has_cards(row) && order(row.kind) > gone);
        let mut above = sections.iter();
        let nearest = below
            .or_else(|| above.rposition(|row| has_cards(row) && order(row.kind) < gone))
            .map(|section| Place::Card {
                section,
                column: self.resting_column(&sections[section]),
            });
        nearest.or_else(|| play(drawing))
    }

    fn resting_column(&self, row: &Section) -> usize {
        let memory = self.rows.get(&row.kind);
        let column = memory.and_then(|memory| row.column_of(&memory.item, memory.column));
        column.unwrap_or(0)
    }
}

fn play(drawing: &TitleJson) -> Option<Place> {
    let action = drawing.action("play")?;
    Some(Place::Action { action })
}
