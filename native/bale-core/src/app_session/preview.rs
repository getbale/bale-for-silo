//! Made-up servers and accounts, for the debug server's previews of the pages about them: no store, no login and no network.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use super::lock;
use super::saved_list::{InMemory, ListError, SavedList};
use crate::api::Stop;

/// They last as long as the program: a page can come back to its list.
static LISTS: Mutex<Option<HashMap<u64, Arc<SavedList>>>> = Mutex::new(None);

pub fn list(number: u64) -> Option<Arc<SavedList>> {
    lock(&LISTS).as_ref()?.get(&number).cloned()
}

/// A new list, by its number; None: it can't be made.
pub fn open() -> Option<u64> {
    let list = made_up().ok()?;
    let mut lists = lock(&LISTS);
    let lists = lists.get_or_insert_default();
    let number = lists.len() as u64 + 1;
    lists.insert(number, Arc::new(list));
    Some(number)
}

/// Two servers: one with an open account and one that has to sign in again, and one with another account.
fn made_up() -> Result<SavedList, ListError> {
    let list = SavedList::empty(Box::new(InMemory::default()))?;
    let name = |name: &str| Some(name.to_owned());
    list.add_and_activate("https://media.example.com", name("Second server"), None)?;
    let alex = list.adopt_sign_in(name("preview-user-1"), name("alex"))?;
    list.add_and_activate("https://example.com", name("Example server"), None)?;
    let sam = list.adopt_sign_in(name("preview-user-2"), name("sam"))?;
    list.activate_account(&sam.server_id, None)?;
    let robin = list.adopt_sign_in(name("preview-user-3"), name("robin"))?;
    list.mark_needs_sign_in(&robin.id)?;
    list.activate_account(&sam.server_id, Some(sam.id))?;
    // It is out of date: reading the numbers corrects it, and fills in the other one.
    list.record_profile_count(&alex.id, 1)?;
    Ok(list)
}

/// As [`super::AppSession::read_profile_counts`], after a short pause as a server would answer.
pub fn read_counts(list: &SavedList, stop: &Stop) -> usize {
    if !stop.wait(Duration::from_millis(800)) {
        return 0;
    }
    let state = list.state();
    let count = |name: Option<&str>| match name {
        Some("alex") => Some(2),
        Some("sam") => Some(3),
        _ => None,
    };
    let with_login = state.accounts.iter().filter(|a| !a.needs_sign_in);
    let changed = with_login.filter(|account| {
        count(account.username.as_deref())
            .is_some_and(|count| list.record_profile_count(&account.id, count) == Ok(true))
    });
    changed.count()
}

#[cfg(test)]
mod tests {
    use super::super::saved_list::{active, open_account};
    use super::*;

    #[test]
    fn a_preview_reads_its_numbers_without_the_network() {
        let list = made_up().unwrap();
        let counts = || {
            let state = list.state();
            let count = |a: &crate::saved_servers::SavedAccount| {
                (a.username.clone().unwrap_or_default(), a.profile_count)
            };
            let mut counts: Vec<_> = state.accounts.iter().map(count).collect();
            counts.sort();
            counts
        };
        let of = |alex, sam| {
            [
                ("alex".to_owned(), alex),
                ("robin".to_owned(), None),
                ("sam".to_owned(), sam),
            ]
        };
        assert_eq!(counts(), of(Some(1), None));
        assert_eq!(read_counts(&list, &Stop::default()), 2);
        assert_eq!(counts(), of(Some(2), Some(3)));
        let state = list.state();
        assert_eq!(
            active(&state).and_then(|s| s.fetched_name.as_deref()),
            Some("Example server")
        );
        assert_eq!(
            open_account(&state).and_then(|a| a.username.as_deref()),
            Some("sam")
        );
    }

    #[test]
    fn one_preview_never_changes_another() {
        let (first, second) = (open().unwrap(), open().unwrap());
        let (first, second) = (list(first).unwrap(), list(second).unwrap());
        for server in &first.state().entries {
            first.remove_server(&server.id).unwrap();
        }
        assert!(first.state().entries.is_empty());
        assert_eq!(second.state().entries.len(), 2);
    }
}
