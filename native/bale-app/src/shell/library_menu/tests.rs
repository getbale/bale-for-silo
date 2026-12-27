use super::*;

fn library(id: &str) -> Library {
    Library {
        id: id.into(),
        name: Some(format!("{id} name")),
        is_mixed: false,
    }
}

fn menu(kind: LibraryType, ids: &[&str], current: usize) -> LibraryMenu {
    let libraries = ids.iter().map(|id| library(id)).collect();
    LibraryMenu::new(LibraryTab { kind, libraries }, current)
}

fn known(ids: &[&str]) -> WithCollections {
    Some(ids.iter().map(|&id| id.to_owned()).collect())
}

const ALL: [&str; 3] = ["Recommended", "Browse", "Collections"];

#[test]
fn one_library_has_its_sections_in_the_only_column() {
    let menu = menu(LibraryType::Movies, &["a"], 0);
    assert_eq!(menu.counts(&None), [3, 0]);
    assert_eq!(menu.entry(), 0);
    assert_eq!(menu.labels(0, &None), ALL);
    assert!(menu.labels(1, &None).is_empty());
    let browse = Row::Section(library("a"), Section::Browse);
    assert_eq!(menu.row(0, 1, &None), Some(browse));
    assert_eq!(menu.row(1, 0, &None), None);
    assert_eq!(menu.row(0, 3, &None), None);
    assert_eq!(menu.header(), "A NAME");
    assert_eq!(menu.section_header(), "");
}

#[test]
fn several_libraries_have_the_sections_of_one_beside_them() {
    let mut menu = menu(LibraryType::Series, &["a", "b"], 1);
    assert_eq!(menu.counts(&None), [2, 3]);
    assert_eq!(menu.entry(), 1);
    assert_eq!(menu.labels(0, &None), ["a name", "b name"]);
    assert_eq!(menu.labels(1, &None), ALL);
    assert_eq!(menu.row(0, 0, &None), Some(Row::Library(library("a"))));
    assert_eq!(menu.header(), "SERIES LIBRARIES");
    assert_eq!(menu.section_header(), "B NAME");
    menu.anchor = 0;
    assert_eq!(menu.section_header(), "A NAME");
    let section = Row::Section(library("a"), Section::Recommended);
    assert_eq!(menu.row(1, 0, &None), Some(section));
}

#[test]
fn collections_go_once_the_library_is_known_to_have_none() {
    let mut menu = menu(LibraryType::Movies, &["a", "b"], 0);
    assert_eq!(menu.labels(1, &None), ALL);
    assert_eq!(menu.labels(1, &known(&["a"])), ALL);
    menu.anchor = 1;
    assert_eq!(menu.labels(1, &known(&["a"])), ALL[..2]);
    assert_eq!(menu.counts(&known(&[])), [2, 2]);
}

#[test]
fn music_never_has_collections() {
    let menu = menu(LibraryType::Music, &["a"], 0);
    assert_eq!(menu.labels(0, &None), ALL[..2]);
    assert_eq!(menu.labels(0, &known(&["a"])), ALL[..2]);
}

#[test]
fn each_type_has_its_header_and_a_library_without_a_name_goes_by_its_tabs() {
    let header = |kind| menu(kind, &["a", "b"], 0).header();
    assert_eq!(header(LibraryType::Movies), "MOVIE LIBRARIES");
    assert_eq!(header(LibraryType::Music), "MUSIC LIBRARIES");
    assert_eq!(header(LibraryType::Audiobooks), "AUDIOBOOK LIBRARIES");
    let mut menu = menu(LibraryType::Audiobooks, &["a"], 0);
    menu.tab.libraries[0].name = None;
    assert_eq!(menu.header(), "AUDIOBOOKS");
}
