//! The grid page's focus and scroll model (ui-pages.md B.2 item 2; behavior-spec PM-Grid, SC-1..3): cards in rows of
//! the rail's slots, under a fixed header. Everything the view draws comes from here, so one focus move has one target
//! and nothing is read back from the screen.
//!
//! Rows rest on two lines (the first two rows' art tops) and scroll by whole pitches: the focused row is always one of
//! the two resting rows. The resting row is a row number, so a new target is computed from the previous target and
//! never from an offset sampled in the middle of a slide (SC-3).

use std::ops::Range;

use crate::input::Action;
use crate::layout::Layout;
use crate::rail::Rail;

/// The grid's lines on the page, in epx (ui-pages.md B.2 item 2, ui-tokens `pages.grid`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GridLines {
    /// The header's title line: its top and its bottom, which is the landing's logo-slot bottom.
    pub title_top: f32,
    pub title_bottom: f32,
    /// The first resting row's art top: one L gap under the title line.
    pub first_art: f32,
    /// The second resting row's art top: on the landing row's art top.
    pub second_art: f32,
    /// From one row's art top to the next.
    pub pitch: f32,
    /// Between a row's caption line and the next row's art.
    pub row_gap: f32,
    /// Search's rail of titles to request (ui-pages.md B.2 item 5): its heading's top without anything above it, which is
    /// also where it rests with focus; and from the art top of what is above it, a row of cards or the People rail's
    /// heading, S under the line that ends that.
    pub first_heading: f32,
    pub under_row: f32,
    pub under_people: f32,
    /// The page title's size and line (12u on 14u).
    pub title_size: f32,
    pub title_line: f32,
}

impl GridLines {
    pub fn new(l: &Layout) -> Self {
        let unit = l.platform.height / 270.0;
        let title_line = l.logo.bottom;
        let line = (14.0 * unit / l.platform.step + 0.001).floor() * l.platform.step;
        let size = (12.0 * unit / l.platform.step + 0.001).floor() * l.platform.step;
        let first_art = title_line + l.gap_l;
        let second_art = l.first_row_line + l.heading_to_art;
        let pitch = second_art - first_art;
        Self {
            title_top: title_line - line,
            title_bottom: title_line,
            first_art,
            second_art,
            pitch,
            row_gap: pitch - (l.poster.height + l.gap_s + l.caption.line),
            first_heading: l.first_row_line,
            under_row: l.poster.height + l.gap_s + l.body.line + l.gap_s,
            // A name may take two lines.
            under_people: l.heading_to_art + l.cast.height + l.gap_s + 2.0 * l.body.line + l.gap_s,
            title_size: size,
            title_line: line,
        }
    }
}

/// Search's line: one L under the top bar (ui-tokens `pages.search.header_top`).
pub fn search_line_top(layout: &Layout) -> f32 {
    layout.bar_top + layout.bar_height + layout.gap_l
}

/// Between which lines Search's message is centred when titles to request rest below it without a result: the header's
/// bottom and their heading.
pub fn message_band(layout: &Layout) -> (f32, f32) {
    (
        search_line_top(layout) + layout.button_height,
        layout.first_row_line,
    )
}

/// What an input did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Move {
    /// An edge, or nothing to do: nothing on screen changes.
    Nothing,
    /// Focus moved to another card or control.
    Moved,
    /// The focused card or control was activated.
    Selected,
    /// Up from the top of the page: the host's top bar may take focus.
    LeaveUp,
    /// Back: the host goes back (BK-1.3, a pushed page).
    Back,
    /// A picked an A–Z entry (0 All, 1 #, then A–Z) and the column closed (PM-Grid-3); `from_card`: it was opened from
    /// a card, so focus goes to the new first card, otherwise it is back on "Jump to letter".
    Letter { entry: usize, from_card: bool },
}

/// The A–Z column's entries: All, #, A–Z.
pub const LETTERS: usize = 28;

/// Where the A–Z column was opened from, where Left and Back return to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Opener {
    Card,
    Control(usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Alphabet {
    highlight: usize,
    from: Opener,
}

/// What can take focus under the header.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Body {
    /// The cards (and a footer under them, when there is one).
    #[default]
    Cards,
    /// Buttons stacked under a message: an error's Retry (and Clear filters), an empty page's Clear filters.
    Buttons(usize),
    /// Nothing: the skeleton or an empty page.
    Nothing,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Grid {
    columns: usize,
    count: usize,
    focus: usize,
    /// The row resting on the first line, once any scroll has ended.
    top: usize,
    /// A footer under the last row takes focus (a failed next page's Retry).
    footer: bool,
    on_footer: bool,
    /// Each card's slot, when sections start new rows (a library's shelves); empty when card `i` is in slot `i`.
    slots: Vec<usize>,
    body: Body,
    /// The header's controls (PM-Grid-1), and the one focused while focus is there.
    controls: usize,
    control: usize,
    in_header: bool,
    /// The header has focus only because nothing under it can (a load, an empty page).
    forced: bool,
    /// The focused one of `Body::Buttons`.
    button: usize,
    /// Library Browse's A–Z column (PM-Grid-3): whether it opens, from which control, its chosen entry, and while
    /// open its highlight and opener.
    letters: bool,
    jump: Option<usize>,
    chosen: usize,
    alphabet: Option<Alphabet>,
    /// Slots before the first card: a header that takes the first row (a person's info box and its heading line),
    /// so the first cards rest on the second line and scroll it away.
    lead: usize,
    /// A focus stop above the controls (a person's bio), and whether it has focus.
    above: bool,
    on_above: bool,
    /// The control Up from the cards lands on (the selected filter), else the first.
    entry: Option<usize>,
    /// Search's People rail (PM-Search-1): a row of people in the leading row, between the header and the cards, and
    /// whether it has focus.
    people: Rail,
    on_people: bool,
    /// Search's rail of titles to request (PM-Search-2), under the last row of cards, and whether it has focus.
    requests: Rail,
    on_requests: bool,
    /// How many cards there were when more were last asked for from this focus.
    asked_at: Option<usize>,
}

impl Grid {
    pub fn new(columns: usize, count: usize) -> Self {
        Self {
            columns: columns.max(1),
            count,
            focus: 0,
            top: 0,
            footer: false,
            on_footer: false,
            slots: Vec::new(),
            body: Body::Cards,
            controls: 0,
            control: 0,
            in_header: false,
            forced: false,
            button: 0,
            letters: false,
            jump: None,
            chosen: 0,
            alphabet: None,
            lead: 0,
            above: false,
            on_above: false,
            entry: None,
            people: Rail::new(columns.max(1), 0),
            on_people: false,
            requests: Rail::new(columns.max(1), 0),
            on_requests: false,
            asked_at: None,
        }
    }

    /// Search's People rail: `count` people in the leading row, the first focused when focus comes. With none, the
    /// leading row goes and focus on the rail moves to the entry control (the selected filter).
    pub fn set_people(&mut self, count: usize) {
        self.people = Rail::new(self.columns, count);
        if count == 0 && self.on_people {
            self.on_people = false;
            if self.controls > 0 {
                self.in_header = true;
                self.forced = false;
                self.control = self.entry_control();
            }
        }
        self.set_lead(count > 0);
    }

    /// The People rail: its focused person and first visible one, once any scroll has ended.
    pub fn people(&self) -> &Rail {
        &self.people
    }

    /// Whether the People rail has focus.
    pub fn on_people(&self) -> bool {
        self.on_people
    }

    /// Puts focus on person `index` of the People rail, in the rail's first slot as far as its end allows (a return
    /// from that person's page, RT-5).
    pub fn focus_person(&mut self, index: usize) -> bool {
        if index >= self.people.count() {
            return false;
        }
        self.people.place(index, 0);
        self.enter_people();
        true
    }

    fn enter_people(&mut self) {
        self.on_people = true;
        self.on_requests = false;
        self.in_header = false;
        self.on_above = false;
        self.on_footer = false;
        self.forced = false;
        self.top = 0;
    }

    /// Search's rail of titles to request: `count` of them under what the page has, the first focused when focus comes.
    /// Nothing above it moves. Focus on a rail that goes is on what is above it.
    pub fn set_requests(&mut self, count: usize) {
        self.requests = Rail::new(self.columns, count);
        if count == 0 && self.on_requests {
            self.leave_requests();
        }
    }

    /// The rail of titles to request: its focused title and first visible one, once any scroll has ended.
    pub fn requests(&self) -> &Rail {
        &self.requests
    }

    /// Whether the rail of titles to request has focus.
    pub fn on_requests(&self) -> bool {
        self.on_requests
    }

    /// Puts focus on title `index` of the rail, in its visible slot `slot` as far as the rail's end allows (a return from
    /// that title's page, RT-3).
    pub fn focus_request(&mut self, index: usize, slot: usize) -> bool {
        if index >= self.requests.count() {
            return false;
        }
        self.requests.place(index, slot);
        self.enter_requests();
        true
    }

    /// The cards keep their focus and their place, which Up goes back to.
    fn enter_requests(&mut self) {
        self.on_requests = true;
        self.on_people = false;
        self.in_header = false;
        self.on_above = false;
        self.on_footer = false;
        self.forced = false;
    }

    /// Up from the rail: the card that had focus, without cards the People rail, else the chosen filter. False: there is
    /// nothing above it.
    fn leave_requests(&mut self) -> bool {
        self.on_requests = false;
        if self.body == Body::Cards && self.count > 0 {
            self.rest();
        } else if self.people.count() > 0 {
            self.enter_people();
        } else if self.controls > 0 {
            self.in_header = true;
            self.forced = false;
            self.control = self.entry_control();
        } else {
            return false;
        }
        true
    }

    /// Where the rail's heading is, from the page's top with nothing scrolled.
    pub fn requests_top(&self, lines: &GridLines) -> f32 {
        if let Some(last) = self.rows().checked_sub(1) {
            lines.first_art + last as f32 * lines.pitch + lines.under_row
        } else if self.people.count() > 0 {
            lines.first_art + lines.under_people
        } else {
            lines.first_heading
        }
    }

    /// Whether the rail is on screen or at most `rows` rows of cards further down.
    pub fn is_near_requests(&self, rows: usize) -> bool {
        self.requests.count() > 0 && self.rows() < self.top + 3 + rows
    }

    /// Whether a header takes the first row: the cards start on the second (a person's page).
    pub fn set_lead(&mut self, lead: bool) {
        self.lead = if lead { self.columns } else { 0 };
        self.rest();
    }

    /// Whether there is a focus stop above the controls. Focus on it that goes moves to the controls.
    pub fn set_above(&mut self, above: bool) {
        self.above = above;
        if !above && self.on_above {
            self.on_above = false;
        }
    }

    /// The card that has focus, if a card has it: not while a control, the stop above them, the footer, the A–Z
    /// column or a button under a message has it. One thing looks focused at a time.
    pub fn focused_card(&self) -> Option<usize> {
        (self.body == Body::Cards
            && self.count > 0
            && !self.in_header
            && !self.on_above
            && !self.on_people
            && !self.on_requests
            && !self.on_footer
            && self.alphabet.is_none())
        .then_some(self.focus)
    }

    /// Whether the stop above the controls has focus.
    pub fn on_above(&self) -> bool {
        self.on_above
    }

    /// The control that Up from the cards, or Down from above, lands on.
    pub fn set_entry(&mut self, entry: Option<usize>) {
        self.entry = entry;
    }

    fn entry_control(&self) -> usize {
        self.entry
            .filter(|&entry| entry < self.controls)
            .unwrap_or(0)
    }

    pub fn columns(&self) -> usize {
        self.columns
    }

    pub fn count(&self) -> usize {
        self.count
    }

    pub fn focus(&self) -> usize {
        self.focus
    }

    /// The slot of card `index`: its row is `slot / columns`, its column `slot % columns`.
    pub fn slot(&self, index: usize) -> usize {
        self.lead + self.slots.get(index).copied().unwrap_or(index)
    }

    /// The card in `slot`, if one is there.
    fn at_slot(&self, slot: usize) -> Option<usize> {
        let slot = slot.checked_sub(self.lead)?;
        if self.slots.is_empty() {
            return (slot < self.count).then_some(slot);
        }
        self.slots.binary_search(&slot).ok()
    }

    pub fn row(&self) -> usize {
        self.slot(self.focus) / self.columns
    }

    /// The row resting on the first line.
    pub fn top(&self) -> usize {
        self.top
    }

    pub fn rows(&self) -> usize {
        if self.count == 0 {
            return 0;
        }
        self.slot(self.count - 1) / self.columns + 1
    }

    /// More cards came (a next page): focus and scroll stay where they are.
    pub fn grow(&mut self, count: usize) {
        self.count = self.count.max(count);
    }

    /// New cards replace the old ones: focus starts on the first, unscrolled. The header, and focus in it, stay.
    pub fn reset(&mut self, count: usize) {
        *self = Self {
            controls: self.controls,
            control: self.control,
            in_header: self.in_header,
            forced: self.forced,
            body: self.body,
            button: self.button,
            letters: self.letters,
            jump: self.jump,
            chosen: self.chosen,
            lead: self.lead,
            above: self.above,
            on_above: self.on_above,
            entry: self.entry,
            people: self.people,
            on_people: self.on_people,
            requests: self.requests,
            on_requests: self.on_requests,
            ..Self::new(self.columns, count)
        };
    }

    /// Puts the cards in sections of `sizes` cards (in order), each starting a new row. Call after `reset`.
    pub fn set_sections(&mut self, sizes: &[usize]) {
        let mut slots = Vec::with_capacity(self.count);
        let mut slot = 0usize;
        for &size in sizes.iter().filter(|&&size| size > 0) {
            slot = slot.div_ceil(self.columns) * self.columns;
            for _ in 0..size {
                slots.push(slot);
                slot += 1;
            }
        }
        slots.truncate(self.count);
        while slots.len() < self.count {
            slots.push(slots.last().map_or(0, |last| last + 1));
        }
        self.slots = slots;
        self.rest();
    }

    /// What can take focus under the header. With nothing there, focus goes to the header (when it has controls);
    /// when that was the only reason it was there, it comes back down once something can take it.
    pub fn set_body(&mut self, body: Body) {
        if body != self.body {
            self.button = 0;
        }
        if body != Body::Cards {
            self.alphabet = None;
        }
        self.body = body;
        if self.body_focusable() {
            if self.forced {
                self.in_header = false;
                self.forced = false;
            }
        } else if self.controls > 0 && !self.in_header && !self.on_people && !self.on_requests {
            self.in_header = true;
            self.forced = true;
            self.control = self.entry_control();
        }
    }

    /// The header's controls changed: focus in it stays on the same place, or the last control.
    pub fn set_controls(&mut self, controls: usize) {
        self.controls = controls;
        if controls == 0 {
            self.in_header = false;
            self.forced = false;
            self.control = 0;
        } else {
            self.control = self.control.min(controls - 1);
        }
        self.set_body(self.body);
    }

    /// Whether focus is on a header control, and which.
    pub fn in_header(&self) -> bool {
        self.in_header
    }

    pub fn control(&self) -> usize {
        self.control
    }

    /// Puts focus on header control `index`, as a closed panel returns it to the pill that opened it.
    pub fn focus_control(&mut self, index: usize) -> bool {
        if index >= self.controls {
            return false;
        }
        self.on_people = false;
        self.on_requests = false;
        self.in_header = true;
        self.forced = false;
        self.control = index;
        // A page whose leading row scrolls away (Search's People rail, a person's info box) shows it again.
        if self.lead > 0 {
            self.top = 0;
        }
        true
    }

    /// Puts focus under the header: the remembered card, or the first button under a message (a failed search's
    /// Retry, ST-2). False when nothing there can take it.
    pub fn focus_body(&mut self) -> bool {
        if !self.body_focusable() {
            return false;
        }
        self.in_header = false;
        self.on_people = false;
        self.on_requests = false;
        self.on_above = false;
        self.on_footer = false;
        self.forced = false;
        self.alphabet = None;
        self.button = 0;
        if self.body == Body::Cards {
            self.rest();
        }
        true
    }

    fn body_focusable(&self) -> bool {
        match self.body {
            Body::Cards => self.count > 0,
            Body::Buttons(n) => n > 0,
            Body::Nothing => false,
        }
    }

    /// Shows or takes away the footer under the last row. Focus on a footer that goes returns to its card.
    pub fn set_footer(&mut self, footer: bool) {
        self.footer = footer;
        if !footer && self.on_footer {
            self.on_footer = false;
            self.rest();
        }
    }

    /// Whether the footer has focus rather than a card.
    pub fn on_footer(&self) -> bool {
        self.on_footer
    }

    /// The page scroll target, in epx: the resting row on the first line.
    pub fn offset(&self, pitch: f32) -> f32 {
        self.top as f32 * pitch
    }

    /// [`Self::offset`], or with focus on the rail of titles to request the one that brings its heading to rest where a
    /// landing's row has it.
    pub fn scroll(&self, lines: &GridLines) -> f32 {
        if self.on_requests {
            self.requests_top(lines) - lines.first_heading
        } else {
            self.offset(lines.pitch)
        }
    }

    /// Puts focus on a card, as a return to the page or a screen reader does, with the row on the nearest resting
    /// line. False when there is no such card.
    pub fn focus_card(&mut self, index: usize) -> bool {
        if index >= self.count {
            return false;
        }
        self.on_footer = false;
        self.in_header = false;
        self.on_above = false;
        self.on_people = false;
        self.on_requests = false;
        self.forced = false;
        self.focus = index;
        self.rest();
        true
    }

    /// Back restores which of the two resting rows held the card, even after a reload.
    pub fn restore_card(&mut self, index: usize, line: usize) {
        if self.focus_card(index) {
            self.top = self.row().saturating_sub(line);
            self.rest();
        }
    }

    pub fn apply(&mut self, action: Action) -> Move {
        if let Some(alphabet) = self.alphabet {
            return self.apply_alphabet(alphabet, action);
        }
        if self.on_above {
            return self.apply_above(action);
        }
        if self.on_people {
            return self.apply_people(action);
        }
        if self.on_requests {
            return self.apply_requests(action);
        }
        if self.in_header {
            return self.apply_header(action);
        }
        // Up from the top of what is under the header: the header first, when it has controls, else the stop above.
        let up = |grid: &mut Self| {
            if grid.people.count() > 0 {
                grid.enter_people();
                return Move::Moved;
            }
            if grid.controls == 0 {
                if grid.above {
                    grid.on_above = true;
                    return Move::Moved;
                }
                return Move::LeaveUp;
            }
            grid.in_header = true;
            grid.forced = false;
            grid.control = grid.entry_control();
            Move::Moved
        };
        match self.body {
            Body::Cards if self.count > 0 => {}
            Body::Buttons(n) if n > 0 => {
                return match action {
                    Action::Select => Move::Selected,
                    Action::Back => Move::Back,
                    Action::Up if self.button > 0 => {
                        self.button -= 1;
                        Move::Moved
                    }
                    Action::Down if self.button + 1 < n => {
                        self.button += 1;
                        Move::Moved
                    }
                    Action::Up => up(self),
                    _ => Move::Nothing,
                };
            }
            _ => {
                return match action {
                    Action::Up => up(self),
                    Action::Back => Move::Back,
                    _ => Move::Nothing,
                };
            }
        }
        if self.on_footer {
            return match action {
                Action::Select => Move::Selected,
                Action::Back => Move::Back,
                Action::Up => {
                    self.on_footer = false;
                    self.rest();
                    Move::Moved
                }
                _ => Move::Nothing,
            };
        }
        let slot = self.slot(self.focus);
        let column = slot % self.columns;
        let target = match action {
            Action::Select => return Move::Selected,
            Action::Back => return Move::Back,
            Action::Up if self.row() == self.lead / self.columns => return up(self),
            // Nothing directly above (a shorter section's row) stays put, as nothing directly below does.
            Action::Up => self.at_slot(slot - self.columns),
            // The footer is below every card of the last row.
            Action::Down if self.footer && self.row() + 1 == self.rows() => {
                self.on_footer = true;
                // The last row on the first line, the footer on the second.
                self.top = self.row();
                return Move::Moved;
            }
            Action::Down => match self.at_slot(slot + self.columns) {
                // Under the last row, also where that has no card below this one (PM-Search-2).
                None if self.requests.count() > 0 => {
                    self.enter_requests();
                    return Move::Moved;
                }
                // Nothing directly below stays put: never sideways onto a short row (PM-Grid-2).
                below => below,
            },
            Action::Left => (column > 0).then(|| self.at_slot(slot - 1)).flatten(),
            Action::Right => {
                let next = (column + 1 < self.columns)
                    .then(|| self.at_slot(slot + 1))
                    .flatten();
                // The row's last occupied column opens the A–Z column (PM-Grid-3).
                if next.is_none() && self.letters {
                    self.open_alphabet(Opener::Card);
                    return Move::Moved;
                }
                next
            }
        };
        match target {
            Some(index) => {
                self.focus = index;
                self.rest();
                Move::Moved
            }
            None => Move::Nothing,
        }
    }

    fn apply_header(&mut self, action: Action) -> Move {
        match action {
            Action::Select if self.letters && self.jump == Some(self.control) => {
                self.open_alphabet(Opener::Control(self.control));
                Move::Moved
            }
            Action::Select => Move::Selected,
            Action::Back => Move::Back,
            Action::Up if self.above => {
                self.in_header = false;
                self.on_above = true;
                Move::Moved
            }
            Action::Up => Move::LeaveUp,
            Action::Left if self.control > 0 => {
                self.control -= 1;
                Move::Moved
            }
            Action::Right if self.control + 1 < self.controls => {
                self.control += 1;
                Move::Moved
            }
            // Search's People rail first (PM-Search-1).
            Action::Down if self.people.count() > 0 => {
                self.enter_people();
                Move::Moved
            }
            // Back to the remembered card (PM-Grid-1), or the Retry under the header.
            Action::Down if self.body_focusable() => {
                self.in_header = false;
                self.forced = false;
                if self.body == Body::Cards {
                    self.rest();
                }
                Move::Moved
            }
            Action::Down if self.requests.count() > 0 => {
                self.enter_requests();
                Move::Moved
            }
            _ => Move::Nothing,
        }
    }

    /// The stop above the controls: Select activates it, Down goes to the entry control (or the cards).
    fn apply_above(&mut self, action: Action) -> Move {
        match action {
            Action::Select => Move::Selected,
            Action::Back => Move::Back,
            Action::Up => Move::LeaveUp,
            Action::Down if self.controls > 0 => {
                self.on_above = false;
                self.in_header = true;
                self.forced = false;
                self.control = self.entry_control();
                Move::Moved
            }
            Action::Down if self.body_focusable() => {
                self.on_above = false;
                if self.body == Body::Cards {
                    self.rest();
                }
                Move::Moved
            }
            _ => Move::Nothing,
        }
    }

    /// Search's People rail: Left and Right walk it, Up goes to the selected filter (or the host's field), Down to the
    /// first-row card under the focused person, the nearest one when that row is shorter (TvSearchScreen.kt).
    fn apply_people(&mut self, action: Action) -> Move {
        match action {
            Action::Select => Move::Selected,
            Action::Back => Move::Back,
            Action::Left if self.people.step(-1) => Move::Moved,
            Action::Right if self.people.step(1) => Move::Moved,
            Action::Up if self.controls > 0 => {
                self.on_people = false;
                self.in_header = true;
                self.forced = false;
                self.control = self.entry_control();
                Move::Moved
            }
            Action::Up => Move::LeaveUp,
            Action::Down if self.body_focusable() => {
                self.on_people = false;
                if self.body == Body::Cards {
                    let column = self.people.focus() - self.people.first();
                    let first_row = (0..self.count)
                        .take_while(|&i| self.slot(i) < self.lead + self.columns)
                        .last()
                        .unwrap_or(0);
                    self.focus = (0..=first_row)
                        .min_by_key(|&i| (self.slot(i) - self.lead).abs_diff(column))
                        .unwrap_or(0);
                    self.rest();
                }
                Move::Moved
            }
            Action::Down if self.requests.count() > 0 => {
                self.enter_requests();
                Move::Moved
            }
            _ => Move::Nothing,
        }
    }

    /// Search's rail of titles to request: Left and Right walk it, Up goes back to what is above it.
    fn apply_requests(&mut self, action: Action) -> Move {
        match action {
            Action::Select => Move::Selected,
            Action::Back => Move::Back,
            Action::Left if self.requests.step(-1) => Move::Moved,
            Action::Right if self.requests.step(1) => Move::Moved,
            Action::Up if self.leave_requests() => Move::Moved,
            Action::Up => Move::LeaveUp,
            _ => Move::Nothing,
        }
    }

    fn apply_alphabet(&mut self, alphabet: Alphabet, action: Action) -> Move {
        let close = |grid: &mut Self| {
            grid.alphabet = None;
            if let Opener::Control(control) = alphabet.from {
                grid.in_header = true;
                grid.forced = false;
                grid.control = control.min(grid.controls.saturating_sub(1));
            }
        };
        match action {
            Action::Up if alphabet.highlight > 0 => {
                self.alphabet = Some(Alphabet {
                    highlight: alphabet.highlight - 1,
                    ..alphabet
                });
                Move::Moved
            }
            Action::Down if alphabet.highlight + 1 < LETTERS => {
                self.alphabet = Some(Alphabet {
                    highlight: alphabet.highlight + 1,
                    ..alphabet
                });
                Move::Moved
            }
            Action::Left | Action::Back => {
                close(self);
                Move::Moved
            }
            Action::Select => {
                close(self);
                self.chosen = alphabet.highlight;
                Move::Letter {
                    entry: alphabet.highlight,
                    from_card: alphabet.from == Opener::Card,
                }
            }
            _ => Move::Nothing,
        }
    }

    fn open_alphabet(&mut self, from: Opener) {
        self.alphabet = Some(Alphabet {
            highlight: self.chosen,
            from,
        });
    }

    /// Library Browse's A–Z column (PM-Grid-3): whether it can open, the "Jump to letter" control, and the chosen entry
    /// (the grid's current letter; 0, All, when none). Closes it when it can no longer open.
    pub fn set_letters(&mut self, letters: bool, jump: Option<usize>, chosen: usize) {
        self.letters = letters;
        self.jump = jump.filter(|&jump| jump < self.controls);
        self.chosen = chosen.min(LETTERS - 1);
        if !letters {
            self.alphabet = None;
        }
    }

    /// The highlighted entry while the A–Z column is open.
    pub fn alphabet(&self) -> Option<usize> {
        self.alphabet.map(|alphabet| alphabet.highlight)
    }

    /// The A–Z column's chosen entry.
    pub fn chosen(&self) -> usize {
        self.chosen
    }

    /// The focused button under the message.
    pub fn button(&self) -> usize {
        self.button
    }

    /// Keeps the focused row on one of the two resting lines, moving the scroll as little as possible from the last
    /// target.
    fn rest(&mut self) {
        let row = self.row();
        let last_row = self.rows().saturating_sub(1);
        let first = row.saturating_sub(1);
        let last = row.min(last_row.saturating_sub(1));
        self.top = self.top.clamp(first, last.max(first));
        // With a leading header, the first cards bring it back whole.
        if self.lead > 0 && row == self.lead / self.columns {
            self.top = 0;
        }
    }

    /// The rows on screen at rest: the two resting rows and the one starting in the bottom margin under the fade.
    pub fn on_screen_rows(&self) -> Range<usize> {
        self.top..(self.top + 3).min(self.rows())
    }

    /// The rows that hold visuals: those on screen and one more on each side, ready for the next step.
    pub fn realised_rows(&self) -> Range<usize> {
        self.top.saturating_sub(1)..(self.top + 4).min(self.rows())
    }

    /// The cards of `rows`.
    pub fn cards(&self, rows: Range<usize>) -> Range<usize> {
        let (start, end) = (
            (rows.start * self.columns).saturating_sub(self.lead),
            (rows.end * self.columns).saturating_sub(self.lead),
        );
        if self.slots.is_empty() {
            return start.min(self.count)..end.min(self.count);
        }
        let first = self.slots.partition_point(|&slot| slot < start);
        let last = self.slots.partition_point(|&slot| slot < end);
        first..last.max(first)
    }

    /// The last card on screen at rest.
    pub fn last_visible(&self) -> Option<usize> {
        self.cards(self.on_screen_rows()).last()
    }

    /// The cards whose pictures are wanted: those realised, and `prefetch` rows further in each direction.
    pub fn wanted(&self, prefetch: usize) -> Range<usize> {
        let rows = self.realised_rows();
        let rows = rows.start.saturating_sub(prefetch)..(rows.end + prefetch).min(self.rows());
        self.cards(rows)
    }

    /// Whether to ask for the next page now: focus is within `rows` rows of the last loaded row. Once for each place of the
    /// focus, and again when a page came and the end is still near: History's pages can bring a card or two.
    pub fn asks_for_more(&mut self, rows: usize, is_new_focus: bool) -> bool {
        if is_new_focus {
            self.asked_at = None;
        }
        let asks = self.near_end(rows) && self.asked_at != Some(self.count);
        if asks {
            self.asked_at = Some(self.count);
        }
        asks
    }

    fn near_end(&self, rows: usize) -> bool {
        self.count > 0 && self.rows() - 1 - self.row() <= rows
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::XBOX;
    use Action::*;

    fn run(grid: &mut Grid, actions: &[Action]) -> Move {
        actions
            .iter()
            .fold(Move::Nothing, |_, &action| grid.apply(action))
    }

    #[test]
    fn lines_match_the_committed_tokens() {
        let lines = GridLines::new(&Layout::new(XBOX));
        assert_eq!((lines.title_top, lines.title_bottom), (110.5, 138.5));
        assert_eq!((lines.first_art, lines.second_art), (162.5, 350.5));
        assert_eq!((lines.pitch, lines.row_gap), (188.0, 25.5));
        assert_eq!((lines.title_size, lines.title_line), (24.0, 28.0));
    }

    #[test]
    fn left_and_right_stop_at_the_row_ends() {
        let mut grid = Grid::new(8, 20);
        assert_eq!(grid.apply(Left), Move::Nothing);
        assert_eq!(run(&mut grid, &[Right; 7]), Move::Moved);
        assert_eq!(grid.focus(), 7);
        assert_eq!(grid.apply(Right), Move::Nothing);
        assert_eq!(grid.focus(), 7);
        run(&mut grid, &[Down, Left]);
        assert_eq!(grid.focus(), 14);
        // The short last row ends at its last card.
        let mut grid = Grid::new(8, 19);
        grid.focus_card(16);
        assert_eq!(run(&mut grid, &[Right, Right, Right]), Move::Nothing);
        assert_eq!(grid.focus(), 18);
    }

    #[test]
    fn up_and_down_never_move_sideways() {
        let mut grid = Grid::new(8, 19);
        grid.focus_card(13);
        let before = grid.clone();
        // Nothing directly below column 5 of the second row.
        assert_eq!(grid.apply(Down), Move::Nothing);
        assert_eq!(grid, before);
        grid.focus_card(18);
        assert_eq!(grid.apply(Down), Move::Nothing);
        assert_eq!(grid.apply(Up), Move::Moved);
        assert_eq!(grid.focus(), 10);
    }

    #[test]
    fn up_from_the_first_row_leaves_and_back_goes_back() {
        let mut grid = Grid::new(8, 20);
        grid.apply(Right);
        assert_eq!(grid.apply(Up), Move::LeaveUp);
        assert_eq!(grid.focus(), 1);
        assert_eq!(grid.apply(Back), Move::Back);
        assert_eq!(grid.apply(Select), Move::Selected);
        let mut empty = Grid::new(8, 0);
        assert_eq!(empty.apply(Up), Move::LeaveUp);
        assert_eq!(empty.apply(Back), Move::Back);
        for action in [Down, Left, Right, Select] {
            assert_eq!(empty.apply(action), Move::Nothing);
        }
    }

    #[test]
    fn rows_rest_on_two_lines_and_scroll_by_whole_pitches() {
        let mut grid = Grid::new(8, 80);
        // The second row is on the second line: no scroll.
        grid.apply(Down);
        assert_eq!((grid.row(), grid.top(), grid.offset(188.0)), (1, 0, 0.0));
        // The third row scrolls one pitch and rests on the second line.
        grid.apply(Down);
        assert_eq!((grid.row(), grid.top()), (2, 1));
        grid.apply(Down);
        assert_eq!((grid.top(), grid.offset(188.0)), (2, 376.0));
        // Going back up first walks to the first line without scrolling, then scrolls.
        grid.apply(Up);
        assert_eq!((grid.row(), grid.top()), (2, 2));
        grid.apply(Up);
        assert_eq!((grid.row(), grid.top()), (1, 1));
        // Sideways moves never scroll.
        let before = grid.top();
        run(&mut grid, &[Right, Right, Left]);
        assert_eq!(grid.top(), before);
    }

    #[test]
    fn the_last_row_rests_on_the_second_line() {
        let mut grid = Grid::new(8, 40);
        run(&mut grid, &[Down; 10]);
        assert_eq!((grid.row(), grid.top()), (4, 3));
        // One row only: nothing scrolls.
        let mut grid = Grid::new(8, 5);
        assert_eq!(run(&mut grid, &[Down, Down]), Move::Nothing);
        assert_eq!(grid.top(), 0);
    }

    #[test]
    fn a_target_follows_the_previous_target() {
        let mut grid = Grid::new(8, 80);
        // Three quick Downs: each target is one pitch past the last one, whatever the slide shows meanwhile.
        let tops: Vec<_> = (0..4)
            .map(|_| {
                grid.apply(Down);
                grid.top()
            })
            .collect();
        assert_eq!(tops, [0, 1, 2, 3]);
    }

    #[test]
    fn a_return_rests_the_card_on_the_nearest_line() {
        let mut grid = Grid::new(8, 80);
        assert!(grid.focus_card(45));
        assert_eq!((grid.row(), grid.top()), (5, 4));
        assert!(grid.focus_card(3));
        assert_eq!(grid.top(), 0);
        assert!(!grid.focus_card(80));
    }

    #[test]
    fn windows_follow_the_resting_rows() {
        let mut grid = Grid::new(8, 80);
        assert_eq!(grid.on_screen_rows(), 0..3);
        assert_eq!(grid.realised_rows(), 0..4);
        assert_eq!(grid.last_visible(), Some(23));
        assert_eq!(grid.wanted(1), 0..40);
        grid.focus_card(40);
        assert_eq!((grid.top(), grid.realised_rows()), (4, 3..8));
        assert_eq!(grid.wanted(1), 16..72);
        let grid = Grid::new(8, 10);
        assert_eq!((grid.realised_rows(), grid.wanted(2)), (0..2, 0..10));
        assert_eq!(Grid::new(8, 0).last_visible(), None);
    }

    #[test]
    fn paging_triggers_near_the_last_row() {
        let mut grid = Grid::new(8, 48);
        assert!(!grid.near_end(4));
        grid.apply(Down);
        assert!(grid.near_end(4));
        assert!(!Grid::new(8, 0).near_end(4));
    }

    #[test]
    fn short_pages_are_followed_by_more_until_the_end_is_far() {
        let mut grid = Grid::new(8, 3);
        assert!(grid.asks_for_more(4, true));
        // The page is on its way, or brought nothing.
        assert!(!grid.asks_for_more(4, false));
        grid.grow(6);
        assert!(grid.asks_for_more(4, false));
        assert!(!grid.asks_for_more(4, false));
        grid.grow(48);
        assert!(!grid.asks_for_more(4, false));
        grid.apply(Down);
        assert!(grid.asks_for_more(4, true));
        // A new list is asked on from its own start.
        grid.reset(48);
        grid.focus_card(20);
        assert!(grid.asks_for_more(4, false));
    }

    #[test]
    fn down_from_the_last_row_reaches_a_footer_and_up_returns() {
        let mut grid = Grid::new(8, 20);
        grid.set_footer(true);
        grid.focus_card(13);
        // Nothing below the second row's sixth card, and it is not the last row: no footer either.
        assert_eq!(grid.apply(Down), Move::Nothing);
        run(&mut grid, &[Left; 4]);
        assert_eq!(grid.apply(Down), Move::Moved);
        assert_eq!((grid.focus(), grid.row()), (17, 2));
        assert_eq!(grid.apply(Down), Move::Moved);
        assert!(grid.on_footer());
        assert_eq!(grid.top(), 2);
        for action in [Left, Right, Down] {
            assert_eq!(grid.apply(action), Move::Nothing);
        }
        assert_eq!(grid.apply(Select), Move::Selected);
        assert_eq!(grid.apply(Up), Move::Moved);
        assert_eq!((grid.on_footer(), grid.focus(), grid.top()), (false, 17, 1));
        grid.apply(Down);
        grid.set_footer(false);
        assert_eq!((grid.on_footer(), grid.top()), (false, 1));
    }

    #[test]
    fn programmatic_focus_wants_art_for_the_new_window() {
        let mut grid = Grid::new(6, 300);
        assert!(!grid.wanted(1).contains(&240));
        assert!(grid.focus_card(240));
        assert!(grid.wanted(1).contains(&240));
        assert!(!grid.wanted(1).contains(&0));
    }

    #[test]
    fn return_keeps_the_resting_line_and_clamps_at_the_end() {
        let mut grid = Grid::new(8, 80);
        grid.restore_card(26, 0);
        assert_eq!((grid.focus(), grid.top()), (26, 3));
        grid.restore_card(26, 1);
        assert_eq!((grid.focus(), grid.top()), (26, 2));
        grid.restore_card(79, 0);
        assert_eq!((grid.focus(), grid.top()), (79, 8));
    }

    #[test]
    fn more_cards_keep_focus_and_new_ones_reset_it() {
        let mut grid = Grid::new(8, 24);
        run(&mut grid, &[Down, Down, Right]);
        let (focus, top) = (grid.focus(), grid.top());
        grid.grow(48);
        assert_eq!((grid.focus(), grid.top(), grid.count()), (focus, top, 48));
        grid.reset(3);
        assert_eq!((grid.focus(), grid.top(), grid.count()), (0, 0, 3));
    }

    #[test]
    fn shelves_start_new_rows_and_moves_never_go_sideways() {
        // Shelves of 3, 2 and 4 cards in rows of 3: [0 1 2] [3 4 _] [5 6 7] [8].
        let mut grid = Grid::new(3, 9);
        grid.set_sections(&[3, 0, 2, 4]);
        assert_eq!(
            (0..9).map(|i| grid.slot(i)).collect::<Vec<_>>(),
            [0, 1, 2, 3, 4, 6, 7, 8, 9]
        );
        assert_eq!(grid.rows(), 4);
        assert_eq!(grid.cards(1..2), 3..5);
        grid.focus_card(2);
        // Nothing below the third column of the first shelf.
        assert_eq!(grid.apply(Down), Move::Nothing);
        grid.focus_card(4);
        assert_eq!(grid.apply(Right), Move::Nothing);
        assert_eq!(grid.apply(Down), Move::Moved);
        assert_eq!(grid.focus(), 6);
        grid.focus_card(7);
        // Nothing above the third column of the second shelf's short row.
        assert_eq!(grid.apply(Up), Move::Nothing);
        assert_eq!(grid.apply(Left), Move::Moved);
        assert_eq!(grid.apply(Up), Move::Moved);
        assert_eq!(grid.focus(), 4);
    }

    #[test]
    fn shelves_of_one_card_rest_on_the_same_two_lines() {
        let mut grid = Grid::new(8, 4);
        grid.set_sections(&[1, 1, 1, 1]);
        let rests = [Down, Down, Down, Up, Up, Up].map(|action| {
            grid.apply(action);
            (grid.focus(), grid.top())
        });
        assert_eq!(rests, [(1, 0), (2, 1), (3, 2), (2, 2), (1, 1), (0, 0)]);
    }

    #[test]
    fn the_header_takes_up_and_gives_back_the_remembered_card() {
        let mut grid = Grid::new(8, 20);
        grid.set_controls(2);
        grid.focus_card(3);
        assert_eq!(grid.apply(Up), Move::Moved);
        assert!(grid.in_header());
        assert_eq!(grid.control(), 0);
        assert_eq!(grid.apply(Left), Move::Nothing);
        assert_eq!(grid.apply(Right), Move::Moved);
        assert_eq!(grid.apply(Right), Move::Nothing);
        assert_eq!(grid.apply(Select), Move::Selected);
        assert_eq!(grid.apply(Up), Move::LeaveUp);
        assert_eq!(grid.apply(Down), Move::Moved);
        assert_eq!((grid.in_header(), grid.focus()), (false, 3));
        // No controls: Up from the first row leaves the page.
        grid.set_controls(0);
        assert_eq!(grid.apply(Up), Move::LeaveUp);
    }

    #[test]
    fn with_nothing_under_it_the_header_holds_focus_until_cards_come() {
        let mut grid = Grid::new(8, 0);
        grid.set_controls(3);
        grid.set_body(Body::Nothing);
        assert_eq!((grid.in_header(), grid.control()), (true, 0));
        assert_eq!(grid.apply(Down), Move::Nothing);
        grid.reset(10);
        grid.set_body(Body::Cards);
        assert!(!grid.in_header());
        // Chosen by the viewer (a Sort pill whose change reloads the grid): it stays.
        assert!(grid.focus_control(1));
        grid.set_body(Body::Nothing);
        grid.reset(10);
        grid.set_body(Body::Cards);
        assert_eq!((grid.in_header(), grid.control()), (true, 1));
        // Retry under the header: Up and Down move between them.
        grid.set_body(Body::Buttons(1));
        assert_eq!(grid.apply(Down), Move::Moved);
        assert_eq!(grid.apply(Select), Move::Selected);
        assert_eq!(grid.apply(Up), Move::Moved);
        assert!(grid.in_header());
    }

    #[test]
    fn right_from_a_rows_last_card_opens_the_letters_and_left_returns() {
        let mut grid = Grid::new(8, 12);
        grid.set_letters(true, None, 3);
        // A full row's last column, then the short last row's last card.
        assert!(grid.focus_card(7));
        assert_eq!(grid.apply(Right), Move::Moved);
        assert_eq!(grid.alphabet(), Some(3));
        assert_eq!(grid.apply(Up), Move::Moved);
        assert_eq!(grid.alphabet(), Some(2));
        assert_eq!(grid.apply(Right), Move::Nothing);
        assert_eq!(grid.apply(Left), Move::Moved);
        assert_eq!((grid.alphabet(), grid.focus()), (None, 7));
        assert!(grid.focus_card(11));
        assert_eq!(grid.apply(Right), Move::Moved);
        assert_eq!(
            grid.apply(Select),
            Move::Letter {
                entry: 3,
                from_card: true
            }
        );
        assert_eq!((grid.alphabet(), grid.chosen()), (None, 3));
        // Without letters Right at the edge stays put.
        grid.set_letters(false, None, 0);
        assert_eq!(grid.apply(Right), Move::Nothing);
    }

    #[test]
    fn jump_to_letter_opens_the_column_and_back_returns_to_it() {
        let mut grid = Grid::new(8, 12);
        grid.set_controls(4);
        grid.set_letters(true, Some(3), 0);
        assert!(grid.focus_control(3));
        assert_eq!(grid.apply(Select), Move::Moved);
        assert_eq!(grid.alphabet(), Some(0));
        assert_eq!(grid.apply(Up), Move::Nothing);
        for _ in 0..40 {
            grid.apply(Down);
        }
        assert_eq!(grid.alphabet(), Some(LETTERS - 1));
        assert_eq!(grid.apply(Back), Move::Moved);
        assert!(grid.in_header());
        assert_eq!(grid.control(), 3);
        grid.apply(Select);
        assert_eq!(
            grid.apply(Select),
            Move::Letter {
                entry: 0,
                from_card: false
            }
        );
        assert!(grid.in_header());
    }

    #[test]
    fn stacked_buttons_move_with_up_and_down() {
        let mut grid = Grid::new(8, 0);
        grid.set_controls(2);
        grid.set_body(Body::Buttons(2));
        assert!(!grid.in_header());
        assert_eq!(grid.apply(Down), Move::Moved);
        assert_eq!(grid.button(), 1);
        assert_eq!(grid.apply(Down), Move::Nothing);
        assert_eq!(grid.apply(Up), Move::Moved);
        assert_eq!(grid.apply(Up), Move::Moved);
        assert!(grid.in_header());
    }

    #[test]
    fn a_leading_header_row_puts_the_cards_on_the_second_line_and_scrolls_away() {
        // A person's page: 8 columns, 20 titles, the info box in the first row.
        let mut grid = Grid::new(8, 20);
        grid.set_lead(true);
        grid.set_controls(3);
        grid.set_entry(Some(1));
        grid.set_above(true);
        grid.set_body(Body::Cards);
        // The first card is on the second line, unscrolled.
        assert_eq!((grid.slot(0), grid.row(), grid.top()), (8, 1, 0));
        assert_eq!(grid.rows(), 4);
        assert_eq!(grid.cards(0..2), 0..8);
        assert_eq!(grid.cards(1..3), 0..16);
        // Down: the second row of cards on the second line, the first on the first: the header scrolled one pitch.
        grid.apply(Down);
        assert_eq!(
            (grid.focus(), grid.top(), grid.offset(188.0)),
            (8, 1, 188.0)
        );
        // Back up to the first cards: the header comes back.
        grid.apply(Up);
        assert_eq!((grid.focus(), grid.top()), (0, 0));
        // Up from the first cards: the selected filter, then the bio, then the top bar.
        assert_eq!(grid.apply(Up), Move::Moved);
        assert_eq!((grid.in_header(), grid.control()), (true, 1));
        assert_eq!(grid.apply(Up), Move::Moved);
        assert!(grid.on_above() && !grid.in_header());
        assert_eq!(grid.apply(Select), Move::Selected);
        assert_eq!(grid.apply(Up), Move::LeaveUp);
        // Down from the bio: the selected filter again, then the remembered card.
        grid.apply(Left);
        assert!(grid.on_above());
        grid.apply(Down);
        assert_eq!((grid.in_header(), grid.control()), (true, 1));
        grid.apply(Down);
        assert_eq!((grid.in_header(), grid.focus()), (false, 0));
        // Without a bio the filters lead to the top bar.
        grid.set_above(false);
        run(&mut grid, &[Up]);
        assert_eq!(grid.apply(Up), Move::LeaveUp);
    }

    #[test]
    fn a_leading_header_row_keeps_short_rows_and_sections_in_place() {
        let mut grid = Grid::new(4, 6);
        grid.set_lead(true);
        grid.set_body(Body::Cards);
        grid.focus_card(5);
        assert_eq!((grid.slot(5), grid.row()), (9, 2));
        // Nothing directly above column 1 of the last row? Card 1 is: column 1 of the first card row.
        assert_eq!(grid.apply(Up), Move::Moved);
        assert_eq!(grid.focus(), 1);
        grid.reset(6);
        grid.set_sections(&[3, 3]);
        assert_eq!((grid.slot(0), grid.slot(3)), (4, 8));
        assert_eq!(grid.cards(2..3), 3..6);
    }

    #[test]
    fn only_one_thing_looks_focused_on_a_persons_page() {
        let mut grid = Grid::new(8, 11);
        grid.set_lead(true);
        grid.set_controls(3);
        grid.set_above(true);
        grid.set_body(Body::Cards);
        assert_eq!(grid.focused_card(), Some(0));
        // The selected pill, then the bio: no card looks focused on either.
        grid.apply(Up);
        assert!(grid.in_header());
        assert_eq!(grid.focused_card(), None);
        grid.apply(Up);
        assert!(grid.on_above() && !grid.in_header());
        assert_eq!(grid.focused_card(), None);
        // Back down to the cards: the card again, and nothing above.
        run(&mut grid, &[Down, Down]);
        assert!(!grid.on_above() && !grid.in_header());
        assert_eq!(grid.focused_card(), Some(0));
        // A failed next page's Retry, and an error's buttons, take it from the cards too.
        grid.set_footer(true);
        grid.focus_card(10);
        run(&mut grid, &[Down]);
        assert!(grid.on_footer());
        assert_eq!(grid.focused_card(), None);
        grid.set_body(Body::Buttons(1));
        assert_eq!(grid.focused_card(), None);
    }

    #[test]
    fn cards_that_all_leave_give_focus_to_the_selected_control() {
        // Search in Movies: a search that finds only people takes the card with focus away.
        let mut grid = Grid::new(8, 1);
        grid.set_controls(3);
        grid.set_entry(Some(1));
        grid.set_body(Body::Cards);
        grid.set_body(Body::Nothing);
        assert_eq!((grid.in_header(), grid.control()), (true, 1));
    }

    #[test]
    fn a_page_opened_on_its_first_control_stays_there_when_the_cards_come() {
        // PM-Grid-1: a person's page opens on "All" while its works load, and keeps it when they arrive.
        let mut grid = Grid::new(8, 0);
        grid.set_lead(true);
        grid.set_body(Body::Nothing);
        grid.set_controls(3);
        assert!(grid.focus_control(0));
        grid.reset(20);
        grid.set_body(Body::Cards);
        assert_eq!((grid.in_header(), grid.control()), (true, 0));
        assert_eq!(grid.focused_card(), None);
        // Down: the first card.
        assert_eq!(grid.apply(Down), Move::Moved);
        assert_eq!(grid.focused_card(), Some(0));
    }

    #[test]
    fn searchs_people_rail_sits_between_the_filters_and_the_results() {
        // 8 columns, 20 results, 3 filters (the second selected), 12 people.
        let mut grid = Grid::new(8, 0);
        grid.set_controls(3);
        grid.set_entry(Some(1));
        grid.reset(20);
        grid.set_body(Body::Cards);
        grid.set_people(12);
        // The results start on the second line, under the rail.
        assert_eq!((grid.slot(0), grid.top()), (8, 0));
        // Up from the first results: the rail; again: the selected filter; again: the host's field.
        assert_eq!(grid.apply(Up), Move::Moved);
        assert!(grid.on_people() && grid.focused_card().is_none());
        assert_eq!(grid.apply(Up), Move::Moved);
        assert_eq!((grid.in_header(), grid.control()), (true, 1));
        assert_eq!(grid.apply(Up), Move::LeaveUp);
        // Down from the filters: the rail, on the person it had.
        grid.apply(Down);
        assert!(grid.on_people());
        // Right walks the rail; past the eighth slot it scrolls by one.
        run(
            &mut grid,
            &[
                Right, Right, Right, Right, Right, Right, Right, Right, Right,
            ],
        );
        assert_eq!((grid.people().focus(), grid.people().first()), (9, 2));
        // Down: the first-row card under that person (slot 7).
        assert_eq!(grid.apply(Down), Move::Moved);
        assert_eq!((grid.focused_card(), grid.top()), (Some(7), 0));
        // The second row of results scrolls the rail away by one whole step.
        grid.apply(Down);
        assert_eq!((grid.focus(), grid.top()), (15, 1));
        // A shorter first row: the nearest card.
        grid.reset(3);
        grid.set_body(Body::Cards);
        assert!(grid.focus_person(11));
        assert_eq!(grid.people().first(), 4);
        grid.apply(Down);
        assert_eq!(grid.focused_card(), Some(2));
        // The people go while the rail has focus: the selected filter takes it.
        grid.apply(Up);
        grid.set_people(0);
        assert_eq!(
            (grid.on_people(), grid.in_header(), grid.control()),
            (false, true, 1)
        );
        assert_eq!(grid.slot(0), 0);
        // No results: the rail still takes focus from the filters, and Down from it does nothing.
        grid.set_people(4);
        grid.reset(0);
        grid.set_body(Body::Nothing);
        grid.apply(Down);
        assert!(grid.on_people());
        assert_eq!(grid.apply(Down), Move::Nothing);
        assert!(grid.on_people());
    }

    #[test]
    fn focus_put_on_a_control_brings_a_leading_row_back() {
        // Search: the rail scrolled away, then the host takes focus back to its field by way of the selected filter.
        let mut grid = Grid::new(8, 20);
        grid.set_controls(3);
        grid.set_body(Body::Cards);
        grid.set_people(5);
        grid.focus_card(10);
        assert_eq!(grid.top(), 1);
        assert!(grid.focus_control(1));
        assert_eq!((grid.top(), grid.focused_card()), (0, None));
    }

    /// Search with 3 filters, the second chosen, `cards` results, `people` and `requests`.
    fn search(cards: usize, people: usize, requests: usize) -> Grid {
        let mut grid = Grid::new(8, 0);
        grid.set_controls(3);
        grid.set_entry(Some(1));
        grid.reset(cards);
        grid.set_body(if cards > 0 {
            Body::Cards
        } else {
            Body::Nothing
        });
        grid.set_people(people);
        grid.set_requests(requests);
        grid.focus_control(1);
        grid
    }

    #[test]
    fn the_rail_of_titles_to_request_is_below_every_column_of_the_results() {
        // Two rows, the second with three cards.
        let mut grid = search(11, 0, 12);
        run(&mut grid, &[Down, Down, Right]);
        assert_eq!((grid.focused_card(), grid.top()), (Some(9), 0));
        assert_eq!(grid.apply(Down), Move::Moved);
        assert!(grid.on_requests() && grid.focused_card().is_none());
        assert_eq!(grid.requests().focus(), 0);
        // Up is back on the result, and the rail remembers its title.
        assert_eq!(run(&mut grid, &[Right, Right, Up]), Move::Moved);
        assert_eq!((grid.focused_card(), grid.top()), (Some(9), 0));
        grid.apply(Down);
        assert_eq!(grid.requests().focus(), 2);
        // From the row above, where the last one has no card.
        grid.focus_card(6);
        assert_eq!(grid.apply(Down), Move::Moved);
        assert!(grid.on_requests());
        grid.apply(Up);
        assert_eq!(grid.focused_card(), Some(6));
        // Where it has one, that is next.
        grid.focus_card(1);
        grid.apply(Down);
        assert_eq!(grid.focused_card(), Some(9));
    }

    #[test]
    fn the_rail_of_titles_to_request_walks_like_any_rail() {
        let mut grid = search(3, 0, 10);
        assert!(grid.focus_request(0, 0));
        assert_eq!(grid.apply(Left), Move::Nothing);
        assert_eq!(run(&mut grid, &[Right; 9]), Move::Moved);
        assert_eq!((grid.requests().focus(), grid.requests().first()), (9, 2));
        assert_eq!(grid.apply(Right), Move::Nothing);
        assert_eq!(grid.apply(Down), Move::Nothing);
        assert_eq!(grid.apply(Select), Move::Selected);
        assert_eq!(grid.apply(Back), Move::Back);
        assert!(grid.on_requests());
        // A return puts the title in the slot it had.
        assert!(grid.focus_request(5, 4));
        assert_eq!((grid.requests().focus(), grid.requests().first()), (5, 1));
        assert!(!grid.focus_request(10, 0));
    }

    #[test]
    fn without_results_the_people_or_the_filters_are_above_the_titles_to_request() {
        let mut grid = search(0, 4, 5);
        run(&mut grid, &[Down, Right, Down]);
        assert!(grid.on_requests());
        grid.apply(Up);
        assert!(grid.on_people() && !grid.on_requests());
        assert_eq!(grid.people().focus(), 1);

        let mut grid = search(0, 0, 5);
        assert_eq!(grid.apply(Down), Move::Moved);
        assert!(grid.on_requests() && !grid.in_header());
        assert_eq!(grid.apply(Up), Move::Moved);
        assert_eq!((grid.in_header(), grid.control()), (true, 1));
        assert!(!grid.on_requests());
    }

    #[test]
    fn nothing_moves_when_the_titles_to_request_come_or_go() {
        let mut grid = search(20, 3, 0);
        grid.focus_card(17);
        let before = (grid.focused_card(), grid.top(), grid.clone());
        // The last row's Down has nothing below it until then.
        assert_eq!(grid.apply(Down), Move::Nothing);
        grid.set_requests(4);
        assert_eq!((grid.focused_card(), grid.top()), (before.0, before.1));
        grid.set_requests(0);
        assert_eq!(grid, before.2);
        // With focus on it, that goes back up.
        grid.set_requests(4);
        grid.apply(Down);
        grid.set_requests(0);
        assert_eq!((grid.focused_card(), grid.top()), (before.0, before.1));
        // While focus is on the filters, no results take it there.
        let grid = search(0, 0, 4);
        assert!(grid.in_header() && !grid.on_requests());
    }

    #[test]
    fn the_titles_to_request_rest_where_the_renders_have_them() {
        // docs/ui/ui-layout-search.py: UNDER_ROW, UNDER_PEOPLE and RESTING, and ROW1 less its shift.
        let lines = GridLines::new(&Layout::new(XBOX));
        let art = Layout::new(XBOX).heading_to_art;
        let at_rest = |grid: &Grid| {
            let heading = grid.requests_top(&lines) - grid.scroll(&lines);
            (heading, heading + art)
        };
        let last_row = |grid: &Grid| {
            let row = (grid.rows() - 1) as f32 * lines.pitch;
            lines.first_art + row - grid.scroll(&lines)
        };
        // One row, focus elsewhere and on the rail.
        let mut grid = search(3, 0, 16);
        assert_eq!(at_rest(&grid), (333.0, 369.0));
        assert_eq!(last_row(&grid), 162.5);
        grid.focus_request(0, 0);
        assert_eq!(at_rest(&grid), (314.5, 350.5));
        assert_eq!(last_row(&grid), 144.0);
        // The end of a long list: under the screen until focus is there, then the same.
        let mut grid = search(300, 0, 16);
        grid.focus_card(299);
        assert_eq!(last_row(&grid), 350.5);
        assert_eq!(at_rest(&grid), (521.0, 557.0));
        grid.apply(Down);
        assert_eq!(at_rest(&grid), (314.5, 350.5));
        assert_eq!(last_row(&grid), 144.0);
        // Results under the People rail.
        let mut grid = search(3, 5, 16);
        assert_eq!(at_rest(&grid), (521.0, 557.0));
        grid.focus_request(0, 0);
        assert_eq!(at_rest(&grid), (314.5, 350.5));
        // People alone, and nothing.
        let mut grid = search(0, 3, 16);
        assert_eq!(at_rest(&grid), (338.5, 374.5));
        grid.focus_request(0, 0);
        assert_eq!(at_rest(&grid), (314.5, 350.5));
        let mut grid = search(0, 0, 16);
        assert_eq!(at_rest(&grid), (314.5, 350.5));
        grid.focus_request(0, 0);
        assert_eq!(at_rest(&grid), (314.5, 350.5));
    }

    #[test]
    fn the_message_over_the_titles_to_request_is_where_the_render_has_it() {
        // ui-layout-search.py page(): `middle`, `top`.
        let layout = Layout::new(XBOX);
        let (top, bottom) = message_band(&layout);
        assert_eq!((top, bottom), (119.0, 314.5));
        let block = layout.heading.line + layout.gap_s + layout.caption.line;
        assert_eq!((top + bottom - block) / 2.0, 194.75);
    }

    #[test]
    fn the_titles_to_request_are_near_only_at_the_end_of_the_results() {
        // Ten rows. The third one from the first line is in the bottom margin.
        let mut grid = search(80, 0, 16);
        assert!(!grid.is_near_requests(1));
        grid.focus_card(56);
        assert_eq!(grid.top(), 6);
        assert!(grid.is_near_requests(2) && !grid.is_near_requests(1));
        grid.focus_card(79);
        assert!(grid.is_near_requests(0));
        assert!(search(0, 0, 1).is_near_requests(0));
        assert!(!search(0, 0, 0).is_near_requests(9));
    }
}
