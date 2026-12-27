//! A row that is grabbed.

use super::*;

const GRABBED: &str = "Up or Down to move · Select to place · Back to cancel";

#[test]
fn a_grabbed_row_moves_among_the_visible_ones_until_it_is_placed() {
    let mut visit = Visit::open(Library::new());
    visit.on_row("Movies", Action::Select);
    assert_eq!(visit.screen.content.mode, Drawn::Grabbed);
    assert_eq!(visit.hint(), GRABBED);
    visit.keys(&[Action::Up, Action::Down, Action::Down]);
    let moved = ["Series", "Anime", "Movies", "Mine", "Moods"];
    assert_eq!(visit.screen.rows(), moved);
    assert_eq!(visit.screen.focus_name(), "Movies, Server");
    // Not past the last visible one.
    visit.keys(&[Action::Down, Action::Down, Action::Down]);
    let moved = ["Series", "Anime", "Mine", "Movies", "Moods"];
    assert_eq!(visit.screen.rows(), moved);
    visit.key(Action::Select);
    assert_eq!(visit.screen.content.mode, Drawn::Rest);
    assert_eq!((visit.screen.rows(), visit.hint()), (moved.to_vec(), REST));
}

#[test]
fn back_puts_a_grabbed_row_back() {
    let mut visit = Visit::open(Library::new());
    visit.on_row("Anime", Action::Select);
    visit.keys(&[Action::Up, Action::Up]);
    assert_eq!(visit.screen.rows()[0], "Anime");
    visit.key(Action::Back);
    let before = ["Movies", "Series", "Anime", "Mine", "Moods"];
    assert_eq!(visit.screen.rows(), before);
    assert_eq!(visit.screen.focus_name(), "Anime, Server");
    assert_eq!((visit.hint(), visit.has_left()), (REST, false));
    visit.key(Action::Back);
    assert!(visit.has_left() && visit.saves().is_empty());
}

/// The drawn page tells its focus after the keys that came meanwhile: what it says of a place the row has left is old.
#[test]
fn fast_steps_all_move_the_same_row() {
    use home_sections_content::Event::{Focus, Step};
    let mut visit = Visit::open(Library::new());
    visit.on_row("Movies", Action::Select);
    let tell = |visit: &mut Visit, event| {
        visit.page.step(page::Event::Drawn { event, place: 0 });
    };
    tell(&mut visit, Step(1));
    tell(&mut visit, Step(1));
    tell(&mut visit, Focus(1, 0, "Series, Server".to_owned()));
    tell(&mut visit, Focus(1, 1, "Movies, Server".to_owned()));
    tell(&mut visit, Step(1));
    let rows = visit.page.content().rows.into_iter();
    let names: Vec<String> = rows.map(|row| row.name).collect();
    assert_eq!(names, ["Series", "Anime", "Mine", "Movies", "Moods"]);
}

#[test]
fn a_hidden_row_isnt_grabbed_but_opens_its_options() {
    let mut visit = Visit::open(Library::new());
    visit.on_row("Moods", Action::Select);
    assert_eq!(visit.offered(), ["Show row", "Move to top"]);
}
