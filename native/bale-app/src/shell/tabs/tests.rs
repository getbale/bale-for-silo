use super::*;

fn library(id: &str, kind: &str, order: Option<i64>) -> UserLibrary {
    UserLibrary {
        id: Some(id.into()),
        name: Some(id.into()),
        kind: Some(kind.into()),
        sort_order: order,
    }
}

fn ids(tab: &LibraryTab) -> Vec<&str> {
    tab.libraries.iter().map(|one| one.id.as_str()).collect()
}

#[test]
fn a_type_has_one_tab_with_its_libraries_in_the_servers_order() {
    let tabs = library_tabs(vec![
        library("shows", "series", Some(3)),
        library("last", "movie", None),
        library("kids", "movies", Some(2)),
        library("films", "movies", Some(1)),
        library("books", "audiobooks", Some(4)),
    ]);
    let kinds: Vec<_> = tabs.iter().map(|tab| tab.kind).collect();
    let expected = [
        LibraryType::Movies,
        LibraryType::Series,
        LibraryType::Audiobooks,
    ];
    assert_eq!(kinds, expected);
    assert_eq!(ids(&tabs[0]), ["films", "kids", "last"]);
}

#[test]
fn a_mixed_library_stands_under_movies_and_series() {
    let tabs = library_tabs(vec![library("all", " Mixed ", Some(1))]);
    let kinds: Vec<_> = tabs.iter().map(|tab| tab.kind).collect();
    assert_eq!(kinds, [LibraryType::Movies, LibraryType::Series]);
    assert!(tabs.iter().all(|tab| tab.libraries[0].is_mixed));
}

#[test]
fn every_name_of_a_type_counts_and_no_other() {
    let types = [
        ("movie movies video VIDEO", LibraryType::Movies),
        ("series show shows tv", LibraryType::Series),
        (
            "music album albums artist artists audio",
            LibraryType::Music,
        ),
        ("audiobook audiobooks", LibraryType::Audiobooks),
    ];
    for (names, kind) in types {
        for name in names.split(' ') {
            let tabs = library_tabs(vec![library("a", name, None)]);
            assert_eq!(tabs.len(), 1, "{name}");
            assert_eq!(tabs[0].kind, kind, "{name}");
        }
    }
    assert!(
        library_tabs(vec![
            library("a", "comics", Some(1)),
            library("b", "", None)
        ])
        .is_empty()
    );
    assert!(library_tabs(Vec::new()).is_empty());
}

#[test]
fn the_bar_has_the_fixed_tabs_and_audiobooks_only_when_they_are_wanted() {
    let none = [Tab::Search, Tab::Home, Tab::ForYou, Tab::Calendar];
    assert_eq!(shown(&[], true), none);
    let tabs = library_tabs(vec![
        library("books", "audiobook", None),
        library("songs", "music", None),
    ]);
    let titles = |audiobooks| -> Vec<_> {
        let tabs = shown(&tabs, audiobooks).into_iter();
        tabs.map(Tab::title).collect()
    };
    let with = [
        "Search",
        "Home",
        "Music",
        "Audiobooks",
        "For You",
        "Calendar",
    ];
    assert_eq!(titles(true), with);
    assert_eq!(
        titles(false),
        ["Search", "Home", "Music", "For You", "Calendar"]
    );
}
