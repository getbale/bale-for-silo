//! The Detail page's focus model (behavior-spec.md "Detail (movie)"; ui-pages.md B.1): the synopsis when it has text,
//! the action row, then the sections (Cast, Trailers, Box set, Related, Details) top to bottom.
//!
//! - PM-Movie-1: page entry on Play (or Resume), the first action; Down from the actions goes to the first section
//!   that has cards (placeholders and sections still loading take no focus), each section on its remembered card.
//! - PM-Movie-2: Up from the actions goes to the synopsis whenever it has text, Select on it opens the reader, Down
//!   returns to the remembered action.
//! - TB-9: Up from the page's first zone (the synopsis, else the actions) goes to the host's back bar.
//! - PM-Detail-Actions: Left/Right move along the action row and stop at its ends; the focused action is the expanded
//!   one, and the remembered action comes back expanded.
//! - Rails swap in place (B.1, decisions #24, provisional; [`crate::stack`]): the info box stays and one rail shows,
//!   on the first-row line, the remembered one while focus is above the rails. A large block that is not a rail (the
//!   Details facts, or a section taller than the room under the info box) scrolls the page up instead, the info box
//!   leaving with it: its top on the info box's top, or its bottom on the safe bottom when it is taller than that
//!   space. Up from it brings the page back to the rails. Never centred.
//! - PM-Series-1/4/7: a section with season tabs (the episodes) takes focus on its tabs from above, on the selected
//!   one, and on its cards from below; Up from the cards goes to the tabs, Down from the tabs to the remembered card.
//!   Left/Right on the tabs move tab by tab and stop at the ends. The selected tab is the focused (or remembered)
//!   episode's season, else the host's. Selecting a season is the host's (PM-Series-2 dwell); Select on a tab and a new
//!   press at either end of the episodes are told, and move nothing.
//! - Episodes whose seasons aren't known yet are on the page and take no focus: Up and Down pass them. They are the page's
//!   first rail, so Up from the rail after them brings them back under the info box.
//! - PM-Series-9: a season without episodes has focus on its tab alone, also when focus was on an episode that goes.
//! - Back is the host's (BK-1).

use crate::input::Action;
use crate::rail::Rail;

/// Where focus is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Zone {
    Synopsis,
    Actions,
    /// The season tabs of section [`Detail::row`].
    Tabs,
    Sections,
}

/// What an input did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Move {
    /// An edge, or nothing to do.
    Nothing,
    /// Focus moved.
    Moved,
    /// Select on the synopsis: open the reader.
    Synopsis,
    /// Select on action `index`.
    Action(usize),
    /// Select on card (section, column).
    Card(usize, usize),
    /// Select on the focused season tab: focus stays there.
    Tab,
    /// Left (-1) or Right (1) at the end of a row with season tabs: nothing moved, but its next season may be on its way.
    Edge(i32),
    /// Back: the host's.
    Back,
    /// Up from the first zone: the host's back bar (TB-9).
    LeaveUp,
}

/// A section as the model sees it: its visible slots, its card count, its height (heading to the bottom of its
/// captions) and the gap to the next section.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Section {
    /// What the section is ("cast", "related"): it is known by this wherever it stands. None: by its place.
    pub kind: Option<String>,
    pub slots: usize,
    pub count: usize,
    pub height: f32,
    pub gap: f32,
    /// A block, not a rail (the Details facts): one stop, and it scrolls the page.
    pub block: bool,
    /// Season tabs (the episodes), 0 for none.
    pub tabs: usize,
    /// The host's selected tab.
    pub selected: usize,
    /// Each card's season tab (the episodes), empty for other sections.
    pub seasons: Vec<usize>,
    /// Shown without cards or tabs, which aren't known yet: it takes no focus.
    pub awaited: bool,
    /// A season without episodes, which a text says: no cards will come, so its tabs alone take focus.
    pub empty: bool,
}

/// What a key does while the page loads or shows an error, as on the other pages (TB-9, ST-1); Select on the error's
/// button is the view's.
pub fn without_content(action: Action) -> Move {
    match action {
        Action::Back => Move::Back,
        Action::Up => Move::LeaveUp,
        _ => Move::Nothing,
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Detail {
    synopsis: bool,
    /// The buttons that take focus, by their kinds' names.
    actions: Vec<&'static str>,
    action: usize,
    sections: Vec<Section>,
    rails: Vec<Rail>,
    /// Per section whose seasons changed, the slot its card was in, until the host says which column that card is now.
    kept_slots: Vec<Option<usize>>,
    row: usize,
    zone: Zone,
    /// The focused season tab, while focus is on the tabs.
    tab: usize,
    /// From the first-row line to the safe bottom.
    room: f32,
    /// From the info box's top (the logo's) to the first-row line: how far a large block's page goes up past the rails.
    lift: f32,
}

impl Detail {
    /// A page whose sections have `room` from the first-row line to the safe bottom, and `lift` from the info box's top
    /// to that line; focus on the first action.
    pub fn new(room: f32, lift: f32) -> Self {
        Self {
            synopsis: false,
            actions: Vec::new(),
            action: 0,
            sections: Vec::new(),
            rails: Vec::new(),
            kept_slots: Vec::new(),
            row: 0,
            zone: Zone::Actions,
            tab: 0,
            room,
            lift,
        }
    }

    /// The synopsis has text (it takes focus) or not; focus on it moves to the actions when it goes.
    pub fn set_synopsis(&mut self, has_text: bool) {
        self.synopsis = has_text;
        if !has_text && self.zone == Zone::Synopsis {
            self.zone = Zone::Actions;
        }
    }

    pub fn has_synopsis(&self) -> bool {
        self.synopsis
    }

    /// The buttons that take focus, by their kinds' names. The remembered one stays, wherever it stands now; one that is
    /// gone gives way to the first.
    pub fn set_actions(&mut self, kinds: &[&'static str]) {
        let remembered = self.actions.get(self.action);
        self.action = kinds
            .iter()
            .position(|kind| Some(kind) == remembered)
            .unwrap_or(0);
        self.actions = kinds.to_vec();
    }

    /// New sections. One of a kind that was there keeps its card and scroll wherever it stands now, as far as its cards
    /// go; one without a kind, in the same place with as many cards. One whose seasons changed keeps the slot its card
    /// was in (PM-Series-6: a neighbouring season arrives before or after it), for [`Self::remember`] and
    /// [`Self::focus_card`]. Focus goes with its section; when that is gone, or has no cards now, back to the actions; to
    /// the season's tab when a text says it has no episodes.
    pub fn set_sections(&mut self, sections: &[Section]) {
        // Where each section stood: by its kind, else in the same place.
        let stood: Vec<Option<usize>> = sections
            .iter()
            .enumerate()
            .map(|(i, s)| match &s.kind {
                Some(_) => self.sections.iter().position(|old| old.kind == s.kind),
                None => (i < self.sections.len()).then_some(i),
            })
            .collect();
        let before = |i: usize| stood[i].map(|at| (&self.sections[at], self.rails[at]));
        let rails = sections
            .iter()
            .enumerate()
            .map(|(i, s)| match before(i) {
                Some((old, rail)) if old.count == s.count => rail,
                // The host names the episode to rest on.
                Some((_, rail)) if s.kind.is_some() && s.tabs == 0 => rail.resized(s.count),
                _ => Rail::new(s.slots, s.count),
            })
            .collect();
        let kept_slots = sections
            .iter()
            .enumerate()
            .map(|(i, s)| {
                let (old, rail) = before(i)?;
                let episodes = old.tabs > 0 && s.tabs > 0 && old.count > 0;
                let moved = episodes && old.seasons != s.seasons;
                moved.then(|| rail.focus() - rail.first())
            })
            .collect();
        // With focus above the rails the first one shows, whichever that is now: only a focused row is followed.
        let in_rails = matches!(self.zone, Zone::Tabs | Zone::Sections);
        let named = self
            .sections
            .get(self.row)
            .is_some_and(|s| s.kind.is_some());
        if in_rails && named {
            match stood.iter().position(|&at| at == Some(self.row)) {
                Some(row) => self.row = row,
                None => (self.row, self.zone) = (0, Zone::Actions),
            }
        } else if self.row >= sections.len() {
            self.row = 0;
        }
        self.rails = rails;
        self.kept_slots = kept_slots;
        self.sections = sections.to_vec();
        let tabs = self.sections.get(self.row).map_or(0, |s| s.tabs);
        if self.zone == Zone::Sections && !self.has_cards(self.row)
            || self.zone == Zone::Tabs && tabs == 0
        {
            self.zone = Zone::Actions;
        }
        self.tab = self.tab.min(tabs.saturating_sub(1));
        let empty = self.sections.get(self.row).is_some_and(|s| s.empty);
        if self.zone == Zone::Sections && empty {
            self.enter(self.row, true);
        }
    }

    /// Rests section `section`'s rail on `column` (the host's remembered card) without moving focus there: in visible
    /// slot `slot` when given (a season picked: its first episode in the first slot, as DetailPage.PlaceEpisode),
    /// else in the slot it was in before the seasons changed, else by the fewest steps.
    pub fn remember(&mut self, section: usize, column: usize, slot: Option<usize>) {
        let kept = self.kept_slots.get_mut(section).and_then(Option::take);
        if let Some(rail) = self.rails.get_mut(section)
            && column < rail.count()
        {
            if let Some(slot) = slot.or(kept) {
                rail.place(column, slot);
            }
            while rail.focus() != column {
                rail.step(if rail.focus() < column { 1 } else { -1 });
            }
        }
    }

    /// Section `section`'s selected season tab: its focused (or remembered) card's season, else the host's.
    pub fn selected_tab(&self, section: usize) -> usize {
        let Some(s) = self.sections.get(section) else {
            return 0;
        };
        self.rails
            .get(section)
            .filter(|rail| rail.count() > 0)
            .and_then(|rail| s.seasons.get(rail.focus()))
            .copied()
            .unwrap_or(s.selected)
    }

    /// The focused season tab: (section, tab).
    pub fn tab(&self) -> Option<(usize, usize)> {
        (self.zone == Zone::Tabs).then_some((self.row, self.tab))
    }

    pub fn zone(&self) -> Zone {
        self.zone
    }

    /// Focus on the actions with none of them left (PM-Req-1, PM-Req-3: a status pill alone) goes to the first section
    /// with cards, else the synopsis; it stays when there is neither (the host's back bar takes it).
    pub fn settle(&mut self) {
        if self.zone != Zone::Actions || !self.actions.is_empty() {
            return;
        }
        if let Some(row) = self.next_with_cards(0, 1) {
            self.enter(row, true);
        } else if self.synopsis {
            self.zone = Zone::Synopsis;
        }
    }

    /// The focused action, or the one focus comes back to.
    pub fn action(&self) -> usize {
        self.action
    }

    pub fn actions(&self) -> usize {
        self.actions.len()
    }

    /// The action shown expanded: the focused one, none while focus is elsewhere.
    pub fn expanded(&self) -> Option<usize> {
        (self.zone == Zone::Actions && self.action < self.actions.len()).then_some(self.action)
    }

    /// The focused section, or the one focus comes back to.
    pub fn row(&self) -> usize {
        self.row
    }

    #[cfg(test)]
    pub fn sections(&self) -> usize {
        self.sections.len()
    }

    pub fn rail(&self, section: usize) -> &Rail {
        &self.rails[section]
    }

    /// Whether section `section` has a card `column`; a block is one card.
    pub fn is_card(&self, section: usize, column: usize) -> bool {
        let rail = self.rails.get(section);
        rail.is_some_and(|rail| column < rail.count())
    }

    /// The card under focus while a section has it.
    pub fn card(&self) -> Option<(usize, usize)> {
        (self.zone == Zone::Sections)
            .then(|| {
                self.rails
                    .get(self.row)
                    .map(|rail| (self.row, rail.focus()))
            })
            .flatten()
    }

    /// A large block, not a rail: the Details facts, or a section taller than the room under the info box.
    pub fn large(&self, section: usize) -> bool {
        self.sections
            .get(section)
            .is_some_and(|s| s.block || s.height > self.room)
    }

    /// How far a section travels when it swaps out, or how far the next one starts below it: its height and gap.
    pub fn step(&self, section: usize) -> f32 {
        self.sections.get(section).map_or(0.0, |s| s.height + s.gap)
    }

    /// Section `section`'s heading line at rest, from the first-row line before the page scrolls: 0 for a rail (it
    /// swaps in place); a large block sits under what shows before it (the rail it follows, or the block before it).
    pub fn top(&self, section: usize) -> f32 {
        if !self.large(section) {
            return 0.0;
        }
        match self.shown_before(section) {
            Some(before) => self.top(before) + self.step(before),
            None => 0.0,
        }
    }

    /// The page's scroll target: 0 while the rails show (they swap in place); a focused large block's top on the info
    /// box's top, or its bottom on the safe bottom when it is taller than that space.
    pub fn offset(&self) -> f32 {
        if self.zone != Zone::Sections || !self.large(self.row) {
            return 0.0;
        }
        let (top, height) = (self.top(self.row), self.sections[self.row].height);
        if height > self.room + self.lift {
            top + height - self.room
        } else {
            top + self.lift
        }
    }

    /// The rail that stays in place while a large block after it has focus (it leaves with the page).
    pub fn held(&self) -> Option<usize> {
        if self.zone != Zone::Sections || !self.large(self.row) {
            return None;
        }
        self.shown_before(self.row).filter(|&s| !self.large(s))
    }

    /// Where section `section` rests from the first-row line, before the page scrolls, and its opacity: the rails swap
    /// in place around the focused (or remembered) one; a large block shows only while it has focus.
    pub fn rest(&self, section: usize) -> crate::stack::Rest {
        let focused = self.row;
        if self.large(section) {
            let on = self.zone == Zone::Sections && focused == section;
            let below = if on { 0.0 } else { self.step(section) };
            return crate::stack::Rest {
                y: self.top(section) + below,
                opacity: if on { 1.0 } else { 0.0 },
            };
        }
        crate::stack::rest(section, focused, self.step(section), self.held())
    }

    /// The section on the page before `section`.
    fn shown_before(&self, section: usize) -> Option<usize> {
        (0..section).rev().find(|&s| self.shows(s))
    }

    /// Puts focus on an action without a slide (a return to the page).
    pub fn focus_action(&mut self, index: usize) -> bool {
        if index >= self.actions.len() {
            return false;
        }
        self.action = index;
        self.zone = Zone::Actions;
        true
    }

    /// Puts focus on the synopsis (a return to the page). False when it has no text.
    pub fn focus_synopsis(&mut self) -> bool {
        if self.synopsis {
            self.zone = Zone::Synopsis;
        }
        self.synopsis
    }

    /// Puts focus on a card without a slide (a return to the page). False when there is no such card.
    pub fn focus_card(&mut self, section: usize, column: usize) -> bool {
        if !self.is_card(section, column) {
            return false;
        }
        self.remember(section, column, None);
        self.row = section;
        self.zone = Zone::Sections;
        true
    }

    /// A key, `repeat` while it is held: only a new press tells of the end of the episodes.
    pub fn press(&mut self, action: Action, repeat: bool) -> Move {
        match self.apply(action) {
            Move::Edge(_) if repeat => Move::Nothing,
            moved => moved,
        }
    }

    fn apply(&mut self, action: Action) -> Move {
        use Action::*;
        match (self.zone, action) {
            (_, Back) => Move::Back,
            (Zone::Synopsis, Select) => Move::Synopsis,
            (Zone::Synopsis, Up) => Move::LeaveUp,
            (Zone::Synopsis, Down) if !self.actions.is_empty() => self.go(Zone::Actions),
            // No focusable action (Request Detail's status pill alone, PM-Req-2): the rail.
            (Zone::Synopsis, Down) => match self.next_with_cards(0, 1) {
                Some(row) => self.enter(row, true),
                None => Move::Nothing,
            },
            (Zone::Actions, Left) if self.action > 0 => {
                self.action -= 1;
                Move::Moved
            }
            (Zone::Actions, Right) if self.action + 1 < self.actions.len() => {
                self.action += 1;
                Move::Moved
            }
            (Zone::Actions, Select) if self.action < self.actions.len() => {
                Move::Action(self.action)
            }
            (Zone::Actions, Up) if self.synopsis => self.go(Zone::Synopsis),
            (Zone::Actions, Up) => Move::LeaveUp,
            (Zone::Actions, Down) => match self.next_with_cards(0, 1) {
                Some(row) => self.enter(row, true),
                None => Move::Nothing,
            },
            (Zone::Tabs, Left) if self.tab > 0 => {
                self.tab -= 1;
                Move::Moved
            }
            (Zone::Tabs, Right) if self.tab + 1 < self.sections[self.row].tabs => {
                self.tab += 1;
                Move::Moved
            }
            (Zone::Tabs, Down) if self.sections[self.row].count > 0 => self.go(Zone::Sections),
            (Zone::Tabs, Down) => match self.next_with_cards(self.row + 1, 1) {
                Some(row) => self.enter(row, true),
                None => Move::Nothing,
            },
            (Zone::Tabs, Up) => self.up_from(self.row),
            (Zone::Tabs, Select) => Move::Tab,
            (Zone::Sections, Left) => self.along(-1),
            (Zone::Sections, Right) => self.along(1),
            (Zone::Sections, Select) => Move::Card(self.row, self.rails[self.row].focus()),
            (Zone::Sections, Down) => match self.next_with_cards(self.row + 1, 1) {
                Some(row) => self.enter(row, true),
                None => Move::Nothing,
            },
            (Zone::Sections, Up) if self.sections[self.row].tabs > 0 => {
                self.tab = self.selected_tab(self.row);
                self.go(Zone::Tabs)
            }
            (Zone::Sections, Up) => self.up_from(self.row),
            _ => Move::Nothing,
        }
    }

    /// One card along the focused row.
    fn along(&mut self, step: i32) -> Move {
        if self.rails[self.row].step(step) {
            Move::Moved
        } else if self.sections[self.row].tabs > 0 {
            Move::Edge(step)
        } else {
            Move::Nothing
        }
    }

    /// Enters section `row`: from above on its tabs (the selected one) when it has them, else on its cards; from
    /// below on its cards when it has any.
    fn enter(&mut self, row: usize, from_above: bool) -> Move {
        self.row = row;
        let s = &self.sections[row];
        if s.tabs > 0 && (from_above || s.count == 0) {
            self.tab = self.selected_tab(row);
            self.go(Zone::Tabs)
        } else {
            self.go(Zone::Sections)
        }
    }

    /// Up from section `row` (its tabs, or its cards when it has none): the section above, else the info box.
    fn up_from(&mut self, row: usize) -> Move {
        let above = row
            .checked_sub(1)
            .and_then(|from| self.next_with_cards(from, -1));
        if let Some(above) = above {
            return self.enter(above, false);
        }
        let zone = if !self.actions.is_empty() {
            Zone::Actions
        } else if self.synopsis {
            Zone::Synopsis
        } else {
            return Move::LeaveUp;
        };
        self.row = (0..row).find(|&s| self.shows(s)).unwrap_or(row);
        self.go(zone)
    }

    fn go(&mut self, zone: Zone) -> Move {
        self.zone = zone;
        Move::Moved
    }

    /// A section that takes focus: it has cards, or season tabs.
    fn has_cards(&self, section: usize) -> bool {
        self.sections
            .get(section)
            .is_some_and(|s| s.count > 0 || s.tabs > 0)
    }

    /// A section on the page: it takes focus, or will.
    fn shows(&self, section: usize) -> bool {
        self.has_cards(section) || self.sections.get(section).is_some_and(|s| s.awaited)
    }

    /// The first section with cards from `from` in `step`'s direction.
    fn next_with_cards(&self, from: usize, step: i32) -> Option<usize> {
        let mut at = from as i64;
        while at >= 0 && (at as usize) < self.sections.len() {
            if self.has_cards(at as usize) {
                return Some(at as usize);
            }
            at += i64::from(step);
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Action::*;

    fn section(count: usize, height: f32) -> Section {
        Section {
            slots: 8,
            count,
            height,
            gap: 16.0,
            ..Section::default()
        }
    }

    /// Episodes of three seasons (4, 3, 5), with their tabs, the host's selection on the second.
    fn episodes() -> Section {
        Section {
            slots: 4,
            count: 12,
            height: 180.0,
            gap: 16.0,
            tabs: 3,
            selected: 1,
            seasons: [0, 0, 0, 0, 1, 1, 1, 2, 2, 2, 2, 2].to_vec(),
            ..Section::default()
        }
    }

    #[test]
    fn series_focus_goes_actions_tabs_episodes_and_back_up() {
        let mut page = page();
        page.set_sections(&[episodes(), section(12, 168.0)]);
        page.remember(0, 5, None);
        assert_eq!(page.apply(Down), Move::Moved);
        // PM-Series-1/4: the tabs on the remembered episode's season.
        assert_eq!(page.tab(), Some((0, 1)));
        assert_eq!(page.apply(Down), Move::Moved);
        assert_eq!(page.card(), Some((0, 5)));
        // Across a season boundary the selected tab follows.
        page.apply(Right);
        page.apply(Right);
        assert_eq!((page.card(), page.selected_tab(0)), (Some((0, 7)), 2));
        assert_eq!(page.apply(Up), Move::Moved);
        assert_eq!(page.tab(), Some((0, 2)));
        // PM-Series-7: stop at the ends.
        assert_eq!(page.apply(Right), Move::Nothing);
        page.apply(Left);
        page.apply(Left);
        assert_eq!(page.apply(Left), Move::Nothing);
        assert_eq!(page.tab(), Some((0, 0)));
        assert_eq!(page.apply(Up), Move::Moved);
        assert_eq!(page.zone(), Zone::Actions);
        // From the cast below, Up lands on the episodes, not the tabs.
        page.apply(Down);
        page.apply(Down);
        page.apply(Down);
        assert_eq!(page.card(), Some((1, 0)));
        page.apply(Up);
        assert_eq!(page.card(), Some((0, 7)));
    }

    #[test]
    fn select_on_a_season_tab_is_told_and_moves_nothing() {
        let mut page = page();
        page.set_sections(&[episodes(), section(12, 168.0)]);
        page.remember(0, 5, Some(1));
        page.apply(Down);
        page.apply(Right);
        let before = page.clone();
        assert_eq!(page.tab(), Some((0, 2)));
        assert_eq!(page.press(Select, false), Move::Tab);
        assert_eq!(page, before);
    }

    #[test]
    fn a_new_press_at_either_end_of_the_episodes_is_told_and_moves_nothing() {
        let mut page = page();
        page.set_sections(&[episodes(), section(3, 168.0)]);
        for (column, key, direction) in [(0, Left, -1), (11, Right, 1)] {
            assert!(page.focus_card(0, column));
            let before = page.clone();
            assert_eq!(page.press(key, false), Move::Edge(direction));
            // Held on from there, or on the way there: only a press is told.
            assert_eq!(page.press(key, true), Move::Nothing);
            assert_eq!(page, before);
        }
        // Not between the ends, on the tabs, or in a row without them.
        assert_eq!(page.press(Left, false), Move::Moved);
        page.apply(Up);
        assert_eq!(page.tab(), Some((0, 2)));
        assert_eq!(page.press(Right, false), Move::Nothing);
        assert!(page.focus_card(1, 0));
        assert_eq!(page.press(Left, false), Move::Nothing);
    }

    #[test]
    fn a_picked_season_puts_its_first_episode_in_the_first_slot() {
        let mut page = page();
        let long = Section {
            count: 60,
            seasons: [vec![0; 57], vec![1; 3]].concat(),
            ..episodes()
        };
        page.set_sections(&[long]);
        page.remember(0, 50, None);
        page.remember(0, 57, Some(0));
        // Its last three: as far as the rail's end allows.
        assert_eq!((page.rail(0).focus(), page.rail(0).first()), (57, 56));
        let longer = Section {
            count: 70,
            seasons: [vec![0; 57], vec![1; 13]].concat(),
            ..episodes()
        };
        page.set_sections(&[longer]);
        page.remember(0, 57, Some(0));
        assert_eq!((page.rail(0).focus(), page.rail(0).first()), (57, 57));
        page.apply(Down);
        page.apply(Down);
        assert_eq!(page.card(), Some((0, 57)));
    }

    /// PM-Series-6: a neighbouring season arrives without moving focus or the offset.
    #[test]
    fn a_neighbouring_season_leaves_the_episode_in_its_slot() {
        let run = |seasons: &[usize]| Section {
            count: seasons.len(),
            seasons: seasons.to_vec(),
            ..episodes()
        };
        let place = |page: &Detail| (page.rail(0).focus(), page.rail(0).first());
        let mut page = page();
        // The opening season alone, its next-up episode in the second slot.
        page.set_sections(&[run(&[1; 13])]);
        page.remember(0, 6, Some(1));
        assert_eq!(place(&page), (6, 5));
        // The season before it, then the one after.
        page.set_sections(&[run(&[vec![0; 80], vec![1; 13]].concat())]);
        page.remember(0, 86, None);
        assert_eq!(place(&page), (86, 85));
        page.set_sections(&[run(&[vec![0; 80], vec![1; 13], vec![2; 22]].concat())]);
        page.remember(0, 86, None);
        assert_eq!(place(&page), (86, 85));
        // Focus on the rail, and the first season let go: the host names the card twice.
        page.apply(Down);
        page.apply(Down);
        page.apply(Right);
        assert_eq!(place(&page), (87, 85));
        page.set_sections(&[run(&[vec![1; 13], vec![2; 22]].concat())]);
        page.remember(0, 7, None);
        assert!(page.focus_card(0, 7));
        assert_eq!((page.card(), place(&page)), (Some((0, 7)), (7, 5)));
        // As many episodes leave as arrive.
        (0..13).for_each(|_| assert_eq!(page.apply(Right), Move::Moved));
        page.apply(Left);
        assert_eq!(place(&page), (19, 17));
        page.set_sections(&[run(&[vec![2; 22], vec![3; 13]].concat())]);
        assert!(page.focus_card(0, 6));
        assert_eq!(place(&page), (6, 4));
    }

    fn named(kind: &str, count: usize) -> Section {
        Section {
            kind: Some(kind.to_owned()),
            ..section(count, 168.0)
        }
    }

    /// The focused card of row `row` and the one in its first slot.
    fn rests(page: &Detail, row: usize) -> (usize, usize) {
        (page.rail(row).focus(), page.rail(row).first())
    }

    #[test]
    fn a_row_keeps_its_card_and_scroll_when_another_arrives_above_it() {
        let mut page = page();
        page.set_sections(&[named("cast", 12), named("related", 20)]);
        page.apply(Down);
        page.apply(Down);
        (0..10).for_each(|_| assert_eq!(page.apply(Right), Move::Moved));
        (0..2).for_each(|_| assert_eq!(page.apply(Left), Move::Moved));
        assert_eq!((page.card(), rests(&page, 1)), (Some((1, 8)), (8, 3)));
        page.set_sections(&[
            named("cast", 12),
            named("collections", 20),
            named("related", 20),
        ]);
        assert_eq!((page.card(), rests(&page, 2)), (Some((2, 8)), (8, 3)));
        assert_eq!(rests(&page, 1), (0, 0));
        page.set_sections(&[named("cast", 12), named("related", 20)]);
        assert_eq!((page.card(), rests(&page, 1)), (Some((1, 8)), (8, 3)));
    }

    #[test]
    fn with_focus_above_the_rails_a_row_remembers_its_card_and_the_new_first_one_shows() {
        let mut page = page();
        page.set_sections(&[named("cast", 12), named("related", 12)]);
        page.apply(Down);
        (0..3).for_each(|_| assert_eq!(page.apply(Right), Move::Moved));
        page.apply(Up);
        let episodes = Section {
            kind: Some("episodes".to_owned()),
            ..episodes()
        };
        page.set_sections(&[episodes, named("cast", 12), named("related", 12)]);
        assert_eq!((page.zone(), page.row()), (Zone::Actions, 0));
        assert_eq!(rests(&page, 1), (3, 0));
    }

    #[test]
    fn a_row_with_other_cards_keeps_its_place_as_far_as_they_go() {
        let mut page = page();
        page.set_sections(&[named("related", 12)]);
        assert!(page.focus_card(0, 11));
        page.apply(Left);
        assert_eq!(rests(&page, 0), (10, 4));
        page.set_sections(&[named("related", 14)]);
        assert_eq!((page.card(), rests(&page, 0)), (Some((0, 10)), (10, 4)));
        page.set_sections(&[named("related", 5)]);
        assert_eq!((page.card(), rests(&page, 0)), (Some((0, 4)), (4, 0)));
    }

    #[test]
    fn focus_on_a_row_that_is_gone_goes_to_the_actions_and_not_to_the_row_in_its_place() {
        let mut page = page();
        page.set_sections(&[
            named("cast", 12),
            named("collections", 9),
            named("related", 12),
        ]);
        assert!(page.focus_card(1, 5));
        page.set_sections(&[named("cast", 12), named("related", 12)]);
        assert_eq!((page.zone(), page.row()), (Zone::Actions, 0));
        assert_eq!(rests(&page, 1), (0, 0));
    }

    #[test]
    fn the_action_row_remembers_a_button_by_what_it_is() {
        let (fresh, started) = (
            ["play", "watchlist", "more"],
            ["play", "restart", "watchlist", "more"],
        );
        let mut page = page();
        page.set_actions(&fresh);
        page.apply(Right);
        // Start Over comes before the focused Watchlist, and goes while focus is on a rail.
        page.set_actions(&started);
        assert_eq!(page.expanded(), Some(2));
        page.apply(Down);
        page.set_actions(&fresh);
        page.apply(Up);
        assert_eq!(page.expanded(), Some(1));
        // The focused button itself goes: Play.
        page.set_actions(&started);
        page.apply(Left);
        assert_eq!(page.expanded(), Some(1));
        page.set_actions(&fresh);
        assert_eq!(page.expanded(), Some(0));
    }

    #[test]
    fn up_reaches_the_back_bar_while_the_page_loads_and_from_its_error() {
        assert_eq!(without_content(Up), Move::LeaveUp);
        assert_eq!(without_content(Back), Move::Back);
        for key in [Down, Left, Right, Select] {
            assert_eq!(without_content(key), Move::Nothing);
        }
    }

    /// Without kinds: a row is matched by its place, and a late one takes the place of the next.
    #[test]
    fn a_late_row_does_not_get_the_slot_of_the_row_it_moved() {
        let row = |cards: usize| Section {
            seasons: vec![0; cards],
            ..section(cards, 168.0)
        };
        let mut page = page();
        page.set_sections(&[episodes(), row(12), row(1)]);
        assert!(page.focus_card(1, 5));
        page.set_sections(&[episodes(), row(3), row(12), row(1)]);
        assert!(page.focus_card(2, 5));
        assert_eq!((page.rail(2).focus(), page.rail(2).first()), (5, 0));
    }

    #[test]
    fn a_season_still_loading_keeps_focus_on_the_tabs() {
        let mut page = page();
        let loading = Section {
            count: 0,
            seasons: Vec::new(),
            ..episodes()
        };
        page.set_sections(&[loading, section(12, 168.0)]);
        page.apply(Down);
        assert_eq!(page.tab(), Some((0, 1)));
        assert_eq!(page.apply(Down), Move::Moved);
        assert_eq!(page.card(), Some((1, 0)));
        page.apply(Up);
        assert_eq!(page.tab(), Some((0, 1)));
        // The season arrives: focus stays on the tabs.
        page.set_sections(&[episodes(), section(12, 168.0)]);
        assert_eq!(page.tab(), Some((0, 1)));
    }

    /// The episodes before their seasons are known.
    fn awaited() -> Section {
        Section {
            kind: Some("episodes".to_owned()),
            slots: 4,
            height: 180.0,
            gap: 16.0,
            awaited: true,
            ..Section::default()
        }
    }

    fn known_episodes() -> Section {
        Section {
            kind: Some("episodes".to_owned()),
            ..episodes()
        }
    }

    #[test]
    fn episodes_still_to_come_show_first_and_up_and_down_pass_them() {
        let mut page = page();
        page.set_sections(&[awaited(), named("cast", 12), named("related", 12)]);
        let shown = |page: &Detail| (0..3).position(|s| page.rest(s).opacity == 1.0);
        assert_eq!((page.zone(), shown(&page)), (Zone::Actions, Some(0)));
        assert_eq!(page.apply(Down), Move::Moved);
        assert_eq!((page.card(), shown(&page)), (Some((1, 0)), Some(1)));
        page.apply(Down);
        page.apply(Up);
        assert_eq!(page.card(), Some((1, 0)));
        // Up from the first rail that takes focus: the actions, and the page as it was entered.
        assert_eq!(page.apply(Up), Move::Moved);
        assert_eq!((page.zone(), shown(&page)), (Zone::Actions, Some(0)));
        // Nothing to focus there, also when the host asks for it.
        let before = page.clone();
        assert!(!page.focus_card(0, 0));
        assert_eq!(page, before);
        // Alone on the page.
        page.set_sections(&[awaited()]);
        assert_eq!(page.apply(Down), Move::Nothing);
        assert_eq!(page.zone(), Zone::Actions);
    }

    #[test]
    fn focus_stays_where_it_is_when_the_episodes_come() {
        // On the actions: the episodes show in the place that waited for them.
        let mut above = page();
        above.set_sections(&[awaited(), named("cast", 12)]);
        above.apply(Right);
        above.apply(Down);
        above.apply(Up);
        above.set_sections(&[known_episodes(), named("cast", 12)]);
        assert_eq!((above.expanded(), above.row()), (Some(1), 0));
        above.apply(Down);
        assert_eq!(above.tab(), Some((0, 0)));
        // On the cast: its card, and the cast is still what shows.
        let mut below = page();
        below.set_sections(&[awaited(), named("cast", 12)]);
        below.apply(Down);
        (0..3).for_each(|_| assert_eq!(below.apply(Right), Move::Moved));
        below.set_sections(&[known_episodes(), named("cast", 12)]);
        assert_eq!((below.card(), below.rest(1).opacity), (Some((1, 3)), 1.0));
        below.apply(Up);
        assert_eq!(below.card(), Some((0, 0)));
        // A title without episodes after all.
        below.set_sections(&[named("cast", 12)]);
        assert_eq!(below.zone(), Zone::Actions);
    }

    #[test]
    fn a_large_block_after_episodes_still_to_come_sits_under_them() {
        let mut page = page();
        page.set_sections(&[awaited(), facts()]);
        assert_eq!(page.top(1), 196.0);
        page.apply(Down);
        assert_eq!(page.card(), Some((1, 0)));
        // They leave with the page.
        assert_eq!((page.held(), page.offset()), (Some(0), 196.0 + 242.0));
        page.apply(Up);
        assert_eq!(
            (page.zone(), page.row(), page.offset()),
            (Zone::Actions, 0, 0.0)
        );
    }

    fn facts() -> Section {
        Section {
            slots: 1,
            count: 1,
            height: 150.0,
            gap: 16.0,
            block: true,
            ..Section::default()
        }
    }

    fn page() -> Detail {
        let mut page = Detail::new(198.5, 242.0);
        page.set_synopsis(true);
        page.set_actions(&["play", "trailer", "watchlist", "more"]);
        page.set_sections(&[section(12, 168.0), section(0, 120.0), section(12, 189.0)]);
        page
    }

    #[test]
    fn entry_is_play_and_up_reaches_the_synopsis() {
        let mut page = page();
        assert_eq!(
            (page.zone(), page.action(), page.expanded()),
            (Zone::Actions, 0, Some(0))
        );
        page.apply(Right);
        page.apply(Right);
        assert_eq!(page.apply(Up), Move::Moved);
        assert_eq!((page.zone(), page.expanded()), (Zone::Synopsis, None));
        assert_eq!(page.apply(Select), Move::Synopsis);
        assert_eq!(page.apply(Up), Move::LeaveUp);
        // Down returns to the remembered action, expanded again.
        assert_eq!(page.apply(Down), Move::Moved);
        assert_eq!(page.expanded(), Some(2));
    }

    #[test]
    fn without_a_synopsis_up_leaves_from_the_actions_to_the_back_bar() {
        let mut page = page();
        page.set_synopsis(false);
        assert_eq!(page.apply(Up), Move::LeaveUp);
        assert_eq!(page.zone(), Zone::Actions);
    }

    #[test]
    fn the_action_row_stops_at_its_ends() {
        let mut page = page();
        assert_eq!(page.apply(Left), Move::Nothing);
        (0..3).for_each(|_| assert_eq!(page.apply(Right), Move::Moved));
        assert_eq!(page.apply(Right), Move::Nothing);
        assert_eq!(page.apply(Select), Move::Action(3));
    }

    #[test]
    fn sections_skip_the_empty_one_and_remember_their_cards() {
        let mut page = page();
        page.apply(Right);
        assert_eq!(page.apply(Down), Move::Moved);
        assert_eq!((page.card(), page.expanded()), (Some((0, 0)), None));
        (0..3).for_each(|_| assert_eq!(page.apply(Right), Move::Moved));
        assert_eq!(page.apply(Down), Move::Moved);
        assert_eq!(page.card(), Some((2, 0)));
        assert_eq!(page.apply(Down), Move::Nothing);
        assert_eq!(page.apply(Up), Move::Moved);
        assert_eq!(page.card(), Some((0, 3)));
        assert_eq!(page.apply(Select), Move::Card(0, 3));
        assert_eq!(page.apply(Up), Move::Moved);
        assert_eq!((page.zone(), page.expanded()), (Zone::Actions, Some(1)));
        assert_eq!(page.apply(Back), Move::Back);
    }

    #[test]
    fn rails_swap_in_place_and_the_page_never_scrolls_for_them() {
        let mut page = page();
        assert_eq!((page.offset(), page.row()), (0.0, 0));
        assert_eq!(page.apply(Down), Move::Moved);
        assert_eq!((page.offset(), page.top(0), page.held()), (0.0, 0.0, None));
        // Down skips the empty section; the next rail takes the same place.
        assert_eq!(page.apply(Down), Move::Moved);
        assert_eq!((page.row(), page.offset(), page.top(2)), (2, 0.0, 0.0));
        assert_eq!(page.step(2), 205.0);
        assert_eq!(page.apply(Up), Move::Moved);
        assert_eq!((page.row(), page.offset()), (0, 0.0));
    }

    #[test]
    fn down_into_the_details_block_scrolls_the_page_and_up_brings_the_rails_back() {
        let mut page = page();
        page.set_sections(&[section(12, 168.0), section(12, 189.0), facts()]);
        page.apply(Down);
        page.apply(Down);
        assert_eq!((page.row(), page.offset(), page.held()), (1, 0.0, None));
        assert_eq!(page.apply(Down), Move::Moved);
        assert!(page.large(2));
        // Under the rail it follows (189 + 16), its top on the info box's top (242 above the first-row line).
        assert_eq!(page.top(2), 205.0);
        assert_eq!(page.offset(), 205.0 + 242.0);
        assert_eq!(page.held(), Some(1));
        assert_eq!(page.card(), Some((2, 0)));
        let shown = |page: &Detail| (0..3).map(|s| page.rest(s).opacity).collect::<Vec<_>>();
        assert_eq!(shown(&page), [0.0, 1.0, 1.0]);
        assert_eq!(page.rest(1).y, 0.0);
        assert_eq!(page.apply(Down), Move::Nothing);
        assert_eq!(page.apply(Up), Move::Moved);
        assert_eq!((page.row(), page.offset(), page.held()), (1, 0.0, None));
        assert_eq!(shown(&page), [0.0, 1.0, 0.0]);
        assert_eq!(page.rest(0).y, -184.0);
    }

    #[test]
    fn a_section_taller_than_the_room_is_a_large_block_resting_on_the_safe_bottom_when_taller_than_the_page()
     {
        let mut page = page();
        page.set_sections(&[section(12, 168.0), section(12, 250.0)]);
        page.apply(Down);
        page.apply(Down);
        assert!(page.large(1));
        assert_eq!(page.offset(), 184.0 + 242.0);
        page.set_sections(&[section(12, 168.0), section(12, 500.0)]);
        // Taller than the room and the lift together: its bottom on the safe bottom.
        assert_eq!(page.offset(), 184.0 + 500.0 - 198.5);
    }

    #[test]
    fn a_section_that_loses_its_cards_hands_focus_back_to_the_actions() {
        let mut page = page();
        page.apply(Down);
        page.set_sections(&[section(0, 168.0)]);
        assert_eq!(page.zone(), Zone::Actions);
        assert_eq!(page.apply(Down), Move::Nothing);
        assert!(!page.focus_card(0, 0));
        page.set_sections(&[section(3, 168.0)]);
        assert!(page.focus_card(0, 2));
        assert_eq!(page.card(), Some((0, 2)));
        assert!(page.focus_action(3));
        assert_eq!(page.expanded(), Some(3));
    }

    /// PM-Req-1/3: a status pill alone (no focusable action) puts focus on the rail, else the synopsis; Up from the
    /// rail goes to the synopsis and Down from it back to the rail. An action that comes back takes focus again only
    /// when the host puts it there.
    #[test]
    fn request_detail_without_actions_enters_on_the_rail() {
        let mut page = Detail::new(198.5, 242.0);
        page.set_synopsis(true);
        page.set_actions(&["request"]);
        page.set_sections(&[section(12, 168.0)]);
        page.settle();
        assert_eq!(page.expanded(), Some(0));
        // Request answered: the pill alone.
        page.set_actions(&[]);
        page.settle();
        assert_eq!(page.card(), Some((0, 0)));
        assert_eq!(page.apply(Up), Move::Moved);
        assert_eq!(page.zone(), Zone::Synopsis);
        assert_eq!(page.apply(Down), Move::Moved);
        assert_eq!(page.card(), Some((0, 0)));

        let mut bare = Detail::new(198.5, 242.0);
        bare.set_synopsis(true);
        bare.set_sections(&[]);
        bare.settle();
        assert_eq!(bare.zone(), Zone::Synopsis);
        assert_eq!(bare.apply(Down), Move::Nothing);

        let mut nothing = Detail::new(198.5, 242.0);
        nothing.settle();
        assert_eq!((nothing.zone(), nothing.expanded()), (Zone::Actions, None));
    }
}
