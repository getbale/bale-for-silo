use bale_core::account_calls::profiles::UserLibrary;
use bale_core::app_storage::memory;

use super::*;
use crate::page::Call as _;
use crate::test_visit::saved::account;

fn tabs() -> Vec<LibraryTab> {
    let library = |id: &str, kind: &str| UserLibrary {
        id: Some(id.into()),
        name: None,
        kind: Some(kind.into()),
        sort_order: None,
    };
    library_tabs(vec![library("films", "movies"), library("shows", "series")])
}

#[test]
fn a_tabs_library_is_kept_for_the_account_and_the_profile() {
    let stores = memory::open();
    let sam = account("sam", "first", 1);
    keep(&stores, &sam, Some("one"), LibraryType::Movies, "kids").unwrap();
    let read = |account, profile| chosen(&stores, account, Some(profile), &tabs()).unwrap();
    let kept = Chosen::from([(LibraryType::Movies, "kids".to_owned())]);
    assert_eq!(read(&sam, "one"), kept);
    assert!(read(&sam, "two").is_empty());
    let robin = account("robin", "first", 1);
    assert!(read(&robin, "one").is_empty());
}

#[test]
fn a_choice_and_the_tabs_outlive_the_visit_and_the_rest_ends_with_it() {
    let libraries = Call::Libraries { profile: None };
    let keeps = Call::KeepLibrary {
        profile: None,
        tab: LibraryType::Movies,
        library: "kids".into(),
    };
    let probe = Call::HasCollections {
        library: "kids".into(),
    };
    let requests = Call::Requests { viewer: 1 };
    let outlives = |call: &Call| (call.outlives_the_visit(), call.ends_with_the_page());
    assert_eq!(outlives(&libraries), (true, true));
    assert_eq!(outlives(&Call::Profiles), (true, true));
    assert_eq!(outlives(&keeps), (true, false));
    assert_eq!(outlives(&probe), (false, false));
    assert_eq!(outlives(&requests), (false, false));
    // Only the question about requests takes the place of the one before it.
    assert_eq!(requests.group(), Some(REQUESTS));
    assert_eq!(probe.group(), None);
}
