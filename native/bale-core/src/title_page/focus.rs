//! Where focus is on the page, the card each of its rows was left on, and where a drawing sends focus (behavior-spec.md RT-1
//! to RT-4, FR-6 and FR-7). `bale_ui.dll` moves focus and keeps it on its card wherever a drawing has that; the page only says
//! where focus goes when what had it is gone, and when the viewer is back. `bale_ui` posts its events, so the page may still
//! name the card before.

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
    /// The row was left on this card instead, but goes on standing for `item`: an episode that isn't here never becomes
    /// Play's.
    aside: Option<String>,
    column: usize,
    slot: usize,
    /// The next drawing puts the card in its slot; later ones leave the row where it is.
    is_due: bool,
}

impl Memory {
    /// Where that card is, else the one it stands aside of.
    fn column_in(&self, row: &Section) -> Option<usize> {
        let aside = self.aside.as_ref();
        aside
            .and_then(|aside| row.column_of(aside, self.column))
            .or_else(|| row.column_of(&self.item, self.column))
    }
}

#[derive(Debug, Default)]
pub struct Focus {
    at: Option<Spot>,
    /// Where focus was when the viewer left. The first drawing that has it puts focus there, unless the viewer has moved.
    put_back: Option<Spot>,
    rows: BTreeMap<SectionKind, Memory>,
}

/// What a drawing doesn't say about the page.
pub struct Outlook {
    pub is_series: bool,
    /// The rows whose cards are still being read; None when only the hero and the buttons are drawn.
    pub rows_to_come: Option<Vec<SectionKind>>,
    /// Play's episode is still being read, and Start Over comes with it.
    pub buttons_to_come: bool,
}

impl Focus {
    pub fn moved(&mut self, to: Option<Spot>) {
        self.at = to;
    }

    /// The viewer pressed a direction: from here on focus is theirs. A card that hasn't got it back by then doesn't have it.
    pub fn pressed(&mut self) {
        let waiting = self.put_back.take();
        if waiting.is_some() && self.at == waiting {
            self.at = None;
        }
    }

    /// The viewer is back on the page, whose view may be a new one.
    pub fn came_back(&mut self) {
        let has_place = |spot: &Spot| matches!(spot, Spot::Card(_) | Spot::Action(_));
        self.put_back = self.at.clone().filter(has_place);
        for memory in self.rows.values_mut() {
            memory.is_due = true;
        }
    }

    /// Focus is to be put back, and no drawing had its card or button so far.
    pub fn is_waiting(&self) -> bool {
        self.put_back.is_some()
    }

    pub fn is_on_tab(&self, number: i64) -> bool {
        self.at == Some(Spot::Tab(number))
    }

    pub fn is_in(&self, row: SectionKind) -> bool {
        self.card_in(row).is_some()
    }

    /// The card of this row that has focus.
    pub fn card_in(&self, row: SectionKind) -> Option<&str> {
        match &self.at {
            Some(Spot::Card(card)) if card.row == row => Some(&card.item),
            _ => None,
        }
    }

    pub fn remembered(&self, row: SectionKind) -> Option<&str> {
        self.rows.get(&row).map(|memory| memory.item.as_str())
    }

    /// Focus is on this card, so its row is left on it.
    pub fn remember(&mut self, card: &CardSpot) {
        let memory = Memory {
            item: card.item.clone(),
            aside: None,
            column: card.column,
            slot: card.slot,
            is_due: false,
        };
        self.rows.insert(card.row, memory);
    }

    /// Focus is on this card, so its row is left on it, but the remembered one stays that.
    pub fn step_aside(&mut self, card: &CardSpot) {
        if let Some(memory) = self.rows.get_mut(&card.row) {
            memory.aside = Some(card.item.clone());
            memory.column = card.column;
            memory.slot = card.slot;
            memory.is_due = false;
        }
    }

    /// The card a row was left on makes way for this one, which takes its slot, and its focus.
    pub fn replace_aside(&mut self, row: SectionKind, item: &str) {
        let Some(memory) = self.rows.get_mut(&row) else {
            return;
        };
        memory.aside = Some(item.to_owned());
        memory.is_due = true;
        let (column, slot) = (memory.column, memory.slot);
        if self.is_in(row) {
            self.at = Some(Spot::Card(CardSpot {
                row,
                item: item.to_owned(),
                column,
                slot,
            }));
            self.put_back.clone_from(&self.at);
        }
    }

    /// Puts a row on a card, in this visible slot of its next drawing.
    pub fn rest(&mut self, row: SectionKind, item: &str, slot: usize) {
        let memory = Memory {
            item: item.to_owned(),
            aside: None,
            column: 0,
            slot,
            is_due: true,
        };
        self.rows.insert(row, memory);
    }

    /// Puts a row on the card that comes after the one it was left on, in the same slot, and focus with it if that was there.
    pub fn follow(&mut self, row: SectionKind, item: &str, middle: usize) {
        let slot = self.rows.get(&row).map_or(middle, |memory| memory.slot);
        self.rest(row, item, slot);
        if self.is_in(row) {
            self.put_back = Some(Spot::Card(CardSpot {
                row,
                item: item.to_owned(),
                column: 0,
                slot,
            }));
        }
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

    /// Puts the episodes on the remembered one, as cards come and go before it, and after a return every row on the card it
    /// was left on. Gives the rows that were put in a slot, for [`Focus::drawn`].
    pub fn place_rows(&self, sections: &mut [Section]) -> Vec<SectionKind> {
        let mut placed = Vec::new();
        for section in sections {
            let is_episodes = section.kind == SectionKind::Episodes;
            let memory = self.rows.get(&section.kind);
            let Some(memory) = memory.filter(|memory| is_episodes || memory.is_due) else {
                continue;
            };
            let next = (section.stops().checked_sub(1)).filter(|_| !is_episodes);
            let next = next.map(|last| memory.column.min(last));
            section.remember = memory.column_in(section).or(next);
            if section.remember.is_some() && memory.is_due {
                section.remember_slot = Some(memory.slot);
                placed.push(section.kind);
            }
        }
        placed
    }

    /// The view has this drawing. A slot is for one drawing only, and so is focus that was put back.
    pub fn drawn(&mut self, placed: &[SectionKind], is_back: bool, to: Option<Spot>) {
        for row in placed {
            if let Some(memory) = self.rows.get_mut(row) {
                memory.is_due = false;
            }
        }
        if is_back {
            self.put_back = None;
        }
        if to.is_some() {
            self.at = to;
        }
    }

    /// Where focus is put back; None while its card or its button is still to come.
    pub fn place_back(&self, drawing: &TitleJson, page: &Outlook) -> Option<Place> {
        match self.put_back.as_ref()? {
            Spot::Card(card) => self.card_place(card, drawing, page),
            Spot::Action(kind) => {
                let button = drawing.action(kind).map(|action| Place::Action { action });
                button.or_else(|| play(drawing).filter(|_| !page.buttons_to_come))
            }
            Spot::Tab(_) | Spot::Synopsis => None,
        }
    }

    /// Where focus goes because what had it is gone; None when it stays.
    pub fn place(&self, drawing: &TitleJson, page: &Outlook) -> Option<Place> {
        match self.at.as_ref()? {
            Spot::Card(card) => {
                let mut sections = drawing.sections.iter();
                let is_here = sections.any(|row| {
                    row.kind == card.row && row.column_of(&card.item, card.column).is_some()
                });
                self.card_place(card, drawing, page).filter(|_| !is_here)
            }
            Spot::Action(kind) if drawing.action(kind).is_none() => play(drawing),
            Spot::Action(_) | Spot::Tab(_) | Spot::Synopsis => None,
        }
    }

    /// Where the card is now; else the card that took its place, else the nearest row, else Play. None while its row is
    /// still being read.
    fn card_place(&self, card: &CardSpot, drawing: &TitleJson, page: &Outlook) -> Option<Place> {
        let to_come = page.rows_to_come.as_ref()?;
        let sections = &drawing.sections;
        let has_cards = |section: &Section| section.stops() > 0;
        let is_row = |section: &Section| section.kind == card.row && has_cards(section);
        if let Some(section) = sections.iter().position(is_row) {
            let row = &sections[section];
            let column = row.column_of(&card.item, card.column).or(row.remember);
            let column = column.unwrap_or_else(|| card.column.min(row.stops() - 1));
            return Some(Place::Card { section, column });
        }
        if to_come.contains(&card.row) {
            return None;
        }
        let order = |kind: SectionKind| kind.order(page.is_series);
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

    /// What is in this place.
    pub fn spot_at(&self, place: Place, drawing: &TitleJson) -> Spot {
        match place {
            Place::Card { section, column } => {
                let section = &drawing.sections[section];
                let memory = self.rows.get(&section.kind);
                Spot::Card(CardSpot {
                    row: section.kind,
                    item: section.card_id(column).to_owned(),
                    column,
                    slot: memory.map_or(0, |memory| memory.slot),
                })
            }
            Place::Action { action } => Spot::Action(drawing.action_kind(action).to_owned()),
        }
    }

    fn resting_column(&self, row: &Section) -> usize {
        let memory = self.rows.get(&row.kind);
        let column = memory.and_then(|memory| memory.column_in(row));
        column.unwrap_or(0)
    }
}

fn play(drawing: &TitleJson) -> Option<Place> {
    let action = drawing.action("play")?;
    Some(Place::Action { action })
}
