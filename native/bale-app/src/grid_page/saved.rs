//! Sort and Filter of the saved lists. They outlive a visit, and Favorites shares them with its place on For You
//! (TvPersonalListControlsViewModel), but nothing keeps them past the app.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use bale_core::grid_calls::{Filter, PersonalList};

use super::filter;

pub type Shared = Rc<RefCell<Filter>>;

#[derive(Default)]
pub struct SavedLists {
    /// Each with its viewer. Another viewer starts anew.
    lists: HashMap<PersonalList, (String, Shared)>,
}

impl SavedLists {
    pub fn of(&mut self, list: PersonalList, viewer: &str) -> Shared {
        let known = self.lists.get(&list).filter(|(of, _)| of == viewer);
        if let Some((_, filter)) = known {
            return Rc::clone(filter);
        }
        let filter = Shared::new(RefCell::new(filter::keeping_order()));
        let entry = (viewer.to_owned(), Rc::clone(&filter));
        self.lists.insert(list, entry);
        filter
    }
}
