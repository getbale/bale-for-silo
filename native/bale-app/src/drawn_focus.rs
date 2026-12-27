//! The focus of a page that is drawn like Settings, which both sides move: the viewer on the drawn page, and the page when
//! a row goes or comes. What the drawn page says of a move is on its way for a moment, so an older one must not count.

/// A category, and a row in it.
pub type Place = (usize, Option<usize>);

#[derive(Debug, Default)]
pub struct DrawnFocus {
    /// Where the drawn page has focus.
    at: Place,
    /// The drawn page was told to move focus there, and hasn't said yet that it has: what it says of other places is older.
    awaited: Option<Place>,
}

impl DrawnFocus {
    /// The drawn page is a new one, with its focus here.
    pub fn starts_at(place: Place) -> Self {
        Self {
            at: place,
            awaited: None,
        }
    }

    /// Focus belongs here. True: the drawn page has to be told.
    pub fn put(&mut self, place: Place) -> bool {
        let is_new = place != self.at;
        if is_new {
            self.at = place;
            self.awaited = Some(place);
        }
        is_new
    }

    /// The drawn page says that focus came here. False: that was before the page moved it.
    pub fn came(&mut self, place: Place) -> bool {
        if self.awaited.is_some_and(|awaited| awaited != place) {
            return false;
        }
        self.chosen(place);
        true
    }

    /// The viewer chose something here, so focus is here.
    pub fn chosen(&mut self, place: Place) {
        self.awaited = None;
        self.at = place;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_the_drawn_page_said_before_a_move_does_not_count() {
        let mut focus = DrawnFocus::starts_at((0, None));
        assert!(!focus.put((0, None)));
        assert!(focus.put((0, Some(2))));
        assert!(!focus.came((0, Some(1))));
        assert!(focus.came((0, Some(2))));
        // From now on the viewer moves it.
        assert!(focus.came((0, Some(3))));
        assert!(!focus.put((0, Some(3))));
    }

    #[test]
    fn a_choice_says_where_focus_is() {
        let mut focus = DrawnFocus::starts_at((0, None));
        assert!(focus.put((1, Some(0))));
        focus.chosen((2, Some(1)));
        assert!(!focus.put((2, Some(1))));
        assert!(focus.came((2, Some(0))));
    }
}
