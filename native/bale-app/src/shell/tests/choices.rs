//! What the tabs and the rows do.

use bale_core::grid_calls::PersonalList;

use super::*;
use crate::shell::library_menu::Section;

fn grid(source: Source) -> Root {
    Root::Grid { source }
}

#[test]
fn a_tab_shows_its_page_and_starts_it_anew_when_it_is_chosen_again() {
    let mut shell = Visit::open(Server::default());
    for (title, root) in [
        ("Search", Root::Search),
        ("Movies", recommended("films", "Films", "movie")),
        ("Series", recommended("shows", "Shows", "series")),
        ("For You", Root::ForYou),
        ("Calendar", Root::Calendar),
        ("Home", Root::Home),
    ] {
        shell.focus_tab(title);
        shell.press(Press::Select);
        assert_eq!(shell.root_shown(), root);
        assert_eq!(shell.screen.current(), Some(title));
    }
    let times = shell.times_shown();
    shell.press(Press::Select);
    assert_eq!(shell.times_shown(), times + 1);
}

#[test]
fn select_on_a_tab_closes_its_menu() {
    let mut shell = with_menu("Movies");
    shell.press(Press::Select);
    assert_eq!(shell.focus(), "tab2 menu=none");
    assert!(shell.screen.menu.is_none());
    // The menu's rows are gone with it: Down goes to the page.
    shell.press(Press::Down);
    assert_eq!(shell.focus(), "page menu=none");
}

#[test]
fn a_library_is_kept_for_its_tab_and_shows_its_recommended() {
    let mut shell = with_menu("Movies");
    shell.is_slow = true;
    shell.press(Press::Down);
    shell.press(Press::Down);
    shell.press(Press::Select);
    let keeps = Call::KeepLibrary {
        profile: Some("sam".into()),
        tab: tabs::LibraryType::Movies,
        library: "kids".into(),
    };
    assert_eq!(shell.waiting, [keeps]);
    assert_eq!(shell.root_shown(), recommended("kids", "Kids", "movie"));
    // The tab shows it from now on.
    shell.go_up();
    shell.press(Press::Left);
    shell.press(Press::Select);
    shell.press(Press::Right);
    shell.press(Press::Select);
    assert_eq!(shell.root_shown(), recommended("kids", "Kids", "movie"));
    // It has the check, the others an arrow.
    shell.dwell();
    let cascade::Menu::Library { libraries, .. } = &shell.screen.menu.as_ref().unwrap().menu else {
        panic!();
    };
    let trailing: Vec<_> = libraries.iter().map(|row| row.trailing.as_str()).collect();
    assert_eq!(trailing, ["\u{E76C}", "\u{E73E}"]);
}

#[test]
fn a_section_opens_for_the_library_beside_it() {
    let sections = |section: usize| {
        let mut shell = with_menu("Movies");
        shell.press(Press::Down);
        shell.press(Press::Right);
        for _ in 0..section {
            shell.press(Press::Down);
        }
        shell.press(Press::Select);
        assert_eq!(shell.screen.current(), Some("Movies"));
        shell
    };
    let shell = sections(0);
    assert_eq!(shell.root_shown(), recommended("films", "Films", "movie"));
    let browse = grid(Source::Library {
        library_id: "films".into(),
        title: "Films".into(),
        media_type: Some("movie".into()),
    });
    assert_eq!(sections(1).root_shown(), browse);
    let collections = grid(Source::Collections {
        library_id: "films".into(),
        title: "Films".into(),
        media_scope: Some("movie".into()),
    });
    assert_eq!(sections(2).root_shown(), collections);
}

/// Opens the only series library's section by its place.
fn choose_section(shell: &mut Visit, section: Section) {
    shell.focus_tab("Series");
    shell.dwell();
    for _ in 0..=section as usize {
        shell.press(Press::Down);
    }
    shell.press(Press::Select);
}

#[test]
fn a_section_that_is_shown_gets_the_focus_and_recommended_starts_anew() {
    let mut shell = Visit::open(one_series_library());
    choose_section(&mut shell, Section::Browse);
    let times = shell.times_shown();
    choose_section(&mut shell, Section::Browse);
    assert_eq!(shell.times_shown(), times);
    assert_eq!(shell.asked.last(), Some(&enters(Entry::Restore)));
    choose_section(&mut shell, Section::Recommended);
    choose_section(&mut shell, Section::Recommended);
    assert_eq!(shell.times_shown(), times + 2);
}

fn choose_for_you(shell: &mut Visit, row: usize) {
    shell.focus_tab("For You");
    shell.dwell();
    for _ in 0..=row {
        shell.press(Press::Down);
    }
    shell.press(Press::Select);
}

#[test]
fn for_yous_rows_show_the_lists_with_focus_on_the_tab_meanwhile() {
    let mut shell = Visit::open(Server::default());
    choose_for_you(&mut shell, 0);
    assert_eq!(
        shell.root_shown(),
        Root::saved_list(PersonalList::Watchlist, false)
    );
    assert_eq!(shell.focus(), "tab4 menu=none");
    assert_eq!(shell.screen.current(), Some("For You"));
    choose_for_you(&mut shell, 1);
    assert_eq!(
        shell.root_shown(),
        Root::saved_list(PersonalList::Favorites, false)
    );
    let times = shell.times_shown();
    choose_for_you(&mut shell, 1);
    assert_eq!(shell.times_shown(), times);
    assert_eq!(shell.asked.last(), Some(&enters(Entry::Again)));
    choose_for_you(&mut shell, 2);
    assert_eq!(shell.root_shown(), Root::ForYou);
}

#[test]
fn the_watchlist_stands_in_for_for_you_without_recommendations() {
    let mut shell = on_tab("For You");
    shell.press(Press::Select);
    shell.told(Told::NothingToRecommend);
    assert_eq!(
        shell.root_shown(),
        Root::saved_list(PersonalList::Watchlist, true)
    );
    assert_eq!(shell.screen.current(), Some("For You"));
    // Chosen by the viewer, it is that list and no stand-in any more.
    choose_for_you(&mut shell, 0);
    assert_eq!(shell.asked.last(), Some(&enters(Entry::Again)));
}

#[test]
fn nothing_stands_in_once_the_viewer_chose_another_page() {
    let mut shell = on_tab("For You");
    shell.press(Press::Select);
    shell.press(Press::Right);
    shell.press(Press::Select);
    shell.told(Told::NothingToRecommend);
    assert_eq!(shell.root_shown(), Root::Calendar);
    choose_for_you(&mut shell, 1);
    shell.told(Told::NothingToRecommend);
    assert_eq!(
        shell.root_shown(),
        Root::saved_list(PersonalList::Favorites, false)
    );
}

#[test]
fn the_profile_menus_rows_open_their_pages() {
    for (label, page) in [
        ("History", Over::History),
        ("Settings", Over::Settings),
        ("Switch profile", Over::Profiles { adds: false }),
        ("Change account", Over::ChangeAccount),
    ] {
        let mut shell = Visit::open(Server::default());
        choose_in_profile(&mut shell, label);
        assert_eq!(shell.asked.last(), Some(&opens(page)), "{label}");
        assert!(shell.screen.profile.is_none());
        assert_eq!(shell.focus(), "avatar menu=none");
    }
}

#[test]
fn an_account_with_one_profile_can_add_another() {
    let mut shell = Visit::open(Server {
        profiles: vec!["sam"],
        ..Server::default()
    });
    choose_in_profile(&mut shell, "Add profile");
    let adds = opens(Over::Profiles { adds: true });
    assert_eq!(shell.asked.last(), Some(&adds));
}

#[test]
fn requests_takes_the_place_of_the_page_and_keeps_the_tab() {
    let mut shell = on_tab("Movies");
    shell.press(Press::Select);
    choose_in_profile(&mut shell, "Requests");
    assert_eq!(shell.root_shown(), Root::Requests);
    assert_eq!(shell.screen.current(), Some("Movies"));
    let times = shell.times_shown();
    // Up from it leads back to the avatar, and choosing it again starts it anew.
    shell.go_up();
    assert_eq!(shell.focus(), "avatar menu=none");
    shell.press(Press::Select);
    shell.press(Press::Down);
    shell.press(Press::Select);
    assert_eq!(shell.times_shown(), times);
    assert_eq!(shell.asked.last(), Some(&enters(Entry::Again)));
}

#[test]
fn signing_out_is_asked_and_the_avatar_has_the_focus_after_a_no() {
    let mut shell = Visit::open(Server::default());
    choose_in_profile(&mut shell, "Sign out");
    assert_eq!(shell.asked.last(), Some(&Request::SignOut));
    shell.step(page::Event::HostFocus(false));
    shell.told(Told::Stays);
    assert_eq!(shell.focus(), "avatar menu=none");
    assert!(shell.waits.iter().all(|(timer, _)| *timer != DWELL) || shell.page.dwell.is_none());
}

#[test]
fn while_bale_signs_out_nothing_else_about_accounts_works() {
    let mut shell = Visit::open(Server {
        profiles: vec!["sam"],
        ..Server::default()
    });
    shell.told(Told::SigningOut);
    for label in ["Add profile", "Change account", "Sign out"] {
        let asked = shell.asked.len();
        choose_in_profile(&mut shell, label);
        let is_harmless = |request: &Request| {
            matches!(
                request,
                Request::FocusPage | Request::BarItems { .. } | Request::LookRead
            )
        };
        assert!(shell.asked[asked..].iter().all(is_harmless));
        assert!(shell.press_beside(Press::Back));
    }
    // It is over when the shell is on screen again.
    shell.come_back();
    choose_in_profile(&mut shell, "Sign out");
    assert_eq!(shell.asked.last(), Some(&Request::SignOut));
}

#[test]
fn the_debug_server_goes_to_a_tab_and_opens_pages() {
    let mut shell = Visit::open(Server::default());
    shell.told(Told::GoToTab {
        title: "Calendar".into(),
    });
    assert_eq!(shell.root_shown(), Root::Calendar);
    let times = shell.times_shown();
    shell.told(Told::GoToTab {
        title: "Music".into(),
    });
    assert_eq!(shell.times_shown(), times);
    shell.told(Told::ShowRequestsSample);
    assert_eq!(shell.root_shown(), Root::RequestsSample);
    shell.told(Told::OpenOver {
        page: Over::History,
    });
    assert_eq!(shell.asked.last(), Some(&opens(Over::History)));
    // It comes back to the page, not to the avatar.
    shell.come_back();
    shell.told(Told::RestoreFocus);
    assert_eq!(shell.asked.last(), Some(&enters(Entry::Restore)));
}
