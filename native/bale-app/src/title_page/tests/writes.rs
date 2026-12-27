//! What the viewer changes on the page, and in the menu of a card.

use bale_core::api::ApiError;
use bale_core::http_request::Failure;
use ui::card_press::CardPress;

use super::*;
use crate::card_menu::CardAction;

fn is_on_watchlist(visit: &Visit) -> bool {
    use ui::detail_page::ActionKind;
    let actions = visit.screen.content.actions.iter();
    let mut watchlist = actions.filter_map(|action| match action.kind {
        ActionKind::Watchlist { on } => Some(on),
        _ => None,
    });
    watchlist.next().expect("the button")
}

fn watched(visit: &Visit, episode: &str) -> bool {
    let mut cards = visit.screen.content.sections[0].cards.iter();
    let card = cards.find(|card| card.id == episode).expect(episode);
    card.face.mark == Some(ui::card::Mark::Watched)
}

#[test]
fn a_refused_write_shows_at_once_and_is_taken_back() {
    let mut visit = film();
    visit.is_slow = true;
    let label = visit.buttons()[3].to_owned();
    visit.go_to(Action::Right, &label);
    visit.select();
    assert!(is_on_watchlist(&visit));
    assert_eq!(waits(&visit), ["a title's watchlist"]);
    visit.library().refuse("watchlist/film");
    visit.answer();
    assert!(!is_on_watchlist(&visit));
    let alert = |visit: &Visit| visit.screen.content.hero.alert.clone();
    assert_eq!(alert(&visit), "Couldn't update that. Try again.");
    // Focus stays on the button.
    assert_eq!(visit.on(), label);

    visit.library().refused.clear();
    visit.select();
    assert_eq!(
        (alert(&visit).as_str(), is_on_watchlist(&visit)),
        ("", true)
    );
    visit.answer();
    assert!(is_on_watchlist(&visit));
    // The next one takes it off again.
    visit.select();
    assert!(!is_on_watchlist(&visit));
}

#[test]
fn a_choice_that_could_not_be_saved_stays_and_says_so() {
    let mut visit = film();
    visit.library().refuse("subtitle-prefs/film");
    visit.go_to(Action::Right, "More");
    visit.select();
    visit.choose("Subtitles");
    visit.choose("Off");
    let hero = &visit.screen.content.hero;
    assert_eq!(hero.alert, "Couldn't save that playback choice. Try again.");
    // The next start takes the message away.
    visit.go_to(Action::Left, "Resume");
    visit.select();
    let details = &visit.screen.content.hero.details;
    assert!(details.contains("Subtitles off"), "{details}");
    let Some(Request::OpenPlayer(play)) = visit.asked.last() else {
        panic!("{:?}", visit.asked);
    };
    assert_eq!(play.tracks.subtitle_index, Some(-1));
}

/// Neither waits for the other.
#[test]
fn a_choice_is_saved_while_a_flag_is_on_its_way() {
    let mut visit = film();
    visit.is_slow = true;
    visit.go_to(Action::Right, "More");
    visit.select();
    visit.choose("Add to Favorites");
    visit.select();
    visit.choose("Subtitles");
    visit.choose("Off");
    assert_eq!(waits(&visit), ["a title's favorite", "a playback choice"]);
    answer(&mut visit, "a playback choice");
    answer_all(&mut visit);
    visit.select();
    let rows = visit.menu().unwrap().rows;
    assert!(rows.iter().any(|row| row.title == "Remove from Favorites"));
}

#[test]
fn what_was_watched_is_read_again_and_a_start_has_it() {
    let mut visit = series();
    visit.go_to(Action::Right, "More");
    visit.library().watch("show");
    visit.select();
    visit.choose("Mark Series Watched");
    for episode in ["1-1", "5-2"] {
        assert!(watched(&visit, episode), "{episode}");
    }
    let reads = visit.requests().len();
    let play = play_label(&visit);
    visit.go_to(Action::Left, &play);
    visit.select();
    let Some(Request::OpenPlayer(play)) = visit.asked.last() else {
        panic!("{:?}", visit.asked);
    };
    let title = page::Page::handed_title(&visit.page, &play.content_id).unwrap();
    assert!(title.flags.played);
    assert_eq!(visit.requests().len(), reads);
}

/// A page that was left takes the end of its write, and what it still reads ends with the page.
#[test]
fn a_page_that_was_left_keeps_its_write_and_its_reads() {
    let mut visit = film();
    visit.is_slow = true;
    let label = visit.buttons()[3].to_owned();
    visit.go_to(Action::Right, &label);
    visit.select();
    let write = &visit.waiting[0];
    assert!(page::Call::outlives_the_visit(write) && !page::Call::ends_with_the_page(write));
    visit.library().refuse("watchlist/film");
    visit.leave();
    visit.answer();
    visit.library().refused.clear();
    visit.enter_as(attach());
    assert!(!is_on_watchlist(&visit));
}

fn refused() -> ApiError {
    ApiError::NoAnswer(Failure::Timeout)
}

#[test]
fn an_episode_shows_what_its_menu_changed_before_the_server_answers() {
    let mut visit = on_episodes();
    visit.is_slow = true;
    let mark_watched = |visit: &mut Visit| {
        visit.hold_card();
        answer(visit, "a card's flags");
        assert_eq!(visit.card_menu().unwrap()[0], "Mark as Watched");
        visit.choose_action(CardAction::Watched);
        assert!(watched(visit, "1-1"));
    };
    mark_watched(&mut visit);
    visit.fail_change(refused());
    assert!(!watched(&visit, "1-1"));
    assert_eq!(waits(&visit), [""; 0]);

    mark_watched(&mut visit);
    visit.library().watch("1-1");
    answer(&mut visit, "a card's change");
    // What it changes for the series is the server's to say.
    assert_eq!(waits(&visit), ["a title's state"]);
    answer_all(&mut visit);
    assert!(watched(&visit, "1-1"));
}

/// TvDetailEpisodeRail.kt: no Watchlist. Whether it is a favorite is asked first.
#[test]
fn an_episodes_menu_has_two_rows() {
    let mut visit = on_episodes();
    let rows = ["Mark as Watched", "Remove from Favorites"];
    assert_eq!(visit.offered().unwrap(), rows);
    // It isn't one.
    visit
        .library()
        .refused
        .insert("favorites/1-1".to_owned(), 404);
    let rows = ["Mark as Watched", "Add to Favorites"];
    assert_eq!(visit.offered().unwrap(), rows);
}

/// The menu of a card is over when the viewer leaves, its change is not.
#[test]
fn a_change_of_a_card_counts_while_the_viewer_is_away() {
    for is_refused in [false, true] {
        let mut visit = on_episodes();
        visit.is_slow = true;
        visit.press_card(CardPress::Menu);
        answer(&mut visit, "a card's flags");
        visit.choose_action(CardAction::Watched);
        visit.leave();
        if is_refused {
            visit.fail_change(refused());
        } else {
            visit.library().watch("1-1");
            answer(&mut visit, "a card's change");
        }
        visit.is_slow = false;
        visit.enter_as(attach());
        answer_all(&mut visit);
        assert_eq!(watched(&visit, "1-1"), !is_refused);
    }
}
