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
//! - PM-Detail-Scroll: the focused section's heading rests on the first-row line; one taller than the room from that
//!   line to the safe bottom rests with its bottom on the safe bottom. The synopsis and the actions are the page's
//!   entry position. Never centred.
//! - Back is the host's (BK-1).

use crate::input::Action;
use crate::rail::Rail;

/// Where focus is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Zone {
    Synopsis,
    Actions,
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
    /// Back: the host's.
    Back,
    /// Up from the first zone: the host's back bar (TB-9).
    LeaveUp,
}

/// A section as the model sees it: its visible slots, its card count, its height (heading to the bottom of its
/// captions) and the gap to the next section.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Section {
    pub slots: usize,
    pub count: usize,
    pub height: f32,
    pub gap: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Detail {
    synopsis: bool,
    actions: usize,
    action: usize,
    sections: Vec<Section>,
    rails: Vec<Rail>,
    /// Each section's heading line, as a page offset from the first section's.
    tops: Vec<f32>,
    row: usize,
    zone: Zone,
    /// From the first-row line to the safe bottom.
    room: f32,
}

impl Detail {
    /// A page whose sections have `room` from the first-row line to the safe bottom; focus on the first action.
    pub fn new(room: f32) -> Self {
        Self {
            synopsis: false,
            actions: 0,
            action: 0,
            sections: Vec::new(),
            rails: Vec::new(),
            tops: Vec::new(),
            row: 0,
            zone: Zone::Actions,
            room,
        }
    }

    /// The synopsis has text (it takes focus) or not; focus on it moves to the actions when it goes.
    pub fn set_synopsis(&mut self, has_text: bool) {
        self.synopsis = has_text;
        if !has_text && self.zone == Zone::Synopsis {
            self.zone = Zone::Actions;
        }
    }

    /// `count` actions; the remembered one stays when it is still there, else the first.
    pub fn set_actions(&mut self, count: usize) {
        self.actions = count;
        if self.action >= count {
            self.action = 0;
        }
    }

    /// New sections. A section whose card count is unchanged keeps its card and scroll; focus on a section that has
    /// no cards now goes back to the actions.
    pub fn set_sections(&mut self, sections: &[Section]) {
        let old: Vec<(usize, Rail)> = self
            .sections
            .iter()
            .zip(&self.rails)
            .map(|(s, r)| (s.count, *r))
            .collect();
        self.rails = sections
            .iter()
            .enumerate()
            .map(|(i, s)| match old.get(i) {
                Some(&(count, rail)) if count == s.count => rail,
                _ => Rail::new(s.slots, s.count),
            })
            .collect();
        self.tops = sections
            .iter()
            .scan(0.0, |top, s| {
                let at = *top;
                *top += s.height + s.gap;
                Some(at)
            })
            .collect();
        self.sections = sections.to_vec();
        if self.zone == Zone::Sections && !self.has_cards(self.row) {
            self.zone = Zone::Actions;
        }
        if self.row >= self.sections.len() {
            self.row = 0;
        }
    }

    pub fn zone(&self) -> Zone {
        self.zone
    }

    /// The focused action, or the one focus comes back to.
    pub fn action(&self) -> usize {
        self.action
    }

    pub fn actions(&self) -> usize {
        self.actions
    }

    /// The action shown expanded: the focused one, none while focus is elsewhere.
    pub fn expanded(&self) -> Option<usize> {
        (self.zone == Zone::Actions && self.action < self.actions).then_some(self.action)
    }

    /// The focused section, or the one focus comes back to.
    pub fn row(&self) -> usize {
        self.row
    }

    pub fn sections(&self) -> usize {
        self.sections.len()
    }

    pub fn rail(&self, section: usize) -> &Rail {
        &self.rails[section]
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

    /// Section `section`'s heading line, as a page offset from the first section's.
    pub fn top(&self, section: usize) -> f32 {
        self.tops[section]
    }

    /// The page's scroll target (PM-Detail-Scroll): 0 at the synopsis and the actions; else the focused section's
    /// heading on the first-row line, or its bottom on the safe bottom when it is taller than the room.
    pub fn offset(&self) -> f32 {
        if self.zone != Zone::Sections {
            return 0.0;
        }
        let (top, height) = (self.tops[self.row], self.sections[self.row].height);
        if height > self.room {
            top + height - self.room
        } else {
            top
        }
    }

    /// Puts focus on an action without a slide (a return to the page).
    pub fn focus_action(&mut self, index: usize) -> bool {
        if index >= self.actions {
            return false;
        }
        self.action = index;
        self.zone = Zone::Actions;
        true
    }

    /// Puts focus on a card without a slide (a return to the page). False when there is no such card.
    pub fn focus_card(&mut self, section: usize, column: usize) -> bool {
        let Some(rail) = self.rails.get_mut(section) else {
            return false;
        };
        if column >= rail.count() {
            return false;
        }
        while rail.focus() != column {
            rail.step(if rail.focus() < column { 1 } else { -1 });
        }
        self.row = section;
        self.zone = Zone::Sections;
        true
    }

    pub fn apply(&mut self, action: Action) -> Move {
        use Action::*;
        match (self.zone, action) {
            (_, Back) => Move::Back,
            (Zone::Synopsis, Select) => Move::Synopsis,
            (Zone::Synopsis, Up) => Move::LeaveUp,
            (Zone::Synopsis, Down) if self.actions > 0 => self.go(Zone::Actions),
            (Zone::Actions, Left) if self.action > 0 => {
                self.action -= 1;
                Move::Moved
            }
            (Zone::Actions, Right) if self.action + 1 < self.actions => {
                self.action += 1;
                Move::Moved
            }
            (Zone::Actions, Select) if self.action < self.actions => Move::Action(self.action),
            (Zone::Actions, Up) if self.synopsis => self.go(Zone::Synopsis),
            (Zone::Actions, Up) => Move::LeaveUp,
            (Zone::Actions, Down) => match self.next_with_cards(0, 1) {
                Some(row) => {
                    self.row = row;
                    self.go(Zone::Sections)
                }
                None => Move::Nothing,
            },
            (Zone::Sections, Left) => moved(self.rails[self.row].step(-1)),
            (Zone::Sections, Right) => moved(self.rails[self.row].step(1)),
            (Zone::Sections, Select) => Move::Card(self.row, self.rails[self.row].focus()),
            (Zone::Sections, Down) => match self.next_with_cards(self.row + 1, 1) {
                Some(row) => {
                    self.row = row;
                    Move::Moved
                }
                None => Move::Nothing,
            },
            (Zone::Sections, Up) => match self
                .row
                .checked_sub(1)
                .and_then(|from| self.next_with_cards(from, -1))
            {
                Some(row) => {
                    self.row = row;
                    Move::Moved
                }
                None if self.actions > 0 => self.go(Zone::Actions),
                None if self.synopsis => self.go(Zone::Synopsis),
                None => Move::LeaveUp,
            },
            _ => Move::Nothing,
        }
    }

    fn go(&mut self, zone: Zone) -> Move {
        self.zone = zone;
        Move::Moved
    }

    fn has_cards(&self, section: usize) -> bool {
        self.sections.get(section).is_some_and(|s| s.count > 0)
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

fn moved(yes: bool) -> Move {
    if yes { Move::Moved } else { Move::Nothing }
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
        }
    }

    fn page() -> Detail {
        let mut page = Detail::new(198.5);
        page.set_synopsis(true);
        page.set_actions(4);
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
    fn the_focused_section_rests_on_the_first_row_line_or_its_bottom_on_the_safe_bottom() {
        let mut page = page();
        assert_eq!(page.offset(), 0.0);
        page.apply(Down);
        assert_eq!(page.offset(), 0.0);
        page.apply(Down);
        // 168 + 16 + 120 + 16 down; 189 is no taller than the room.
        assert_eq!(page.offset(), 320.0);
        page.set_sections(&[section(12, 168.0), section(0, 120.0), section(12, 250.0)]);
        // A new height keeps the card (same count): its bottom rests on the safe bottom.
        assert_eq!(page.card(), Some((2, 0)));
        assert_eq!(page.offset(), 320.0 + 250.0 - 198.5);
        page.apply(Up);
        page.apply(Up);
        assert_eq!(page.offset(), 0.0);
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
}
