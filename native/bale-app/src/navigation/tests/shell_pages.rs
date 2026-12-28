//! The page under the shell's bar, and the pages over the shell.

use super::*;
use crate::grid_page::source::Source;
use crate::shell::root::Entry as Way;

#[test]
fn a_page_under_the_bar_takes_the_place_of_the_one_before() {
    let mut app = App::default();
    app.tell(Event::Start);
    app.rest();
    let shell = app.shell();
    app.show_root(Root::Home);
    let shown = [
        Step::ShowUnderBar { page: 2 },
        Step::Tell {
            page: shell,
            told: Told::PageShown,
        },
    ];
    assert_eq!(app.steps, shown);
    assert!(!app.way.is_fading(), "the first one doesn't fade in");
    app.show_root(Root::Calendar);
    assert!(app.way.is_fading());
    assert_eq!(app.ended, [2]);
    let screen = Screen::Shell {
        shell,
        under: Some(3),
    };
    assert_eq!(app.way.screen(), Some(screen));
    assert_eq!(app.depth(), 1, "Back never goes through them");
    let viewer = app.session.viewer();
    let visit = app.way.visit(3, viewer.as_ref());
    assert!(visit.is_under_shell && visit.is_current && !visit.can_go_back);
    let visit = app.way.visit(shell, viewer.as_ref());
    assert!(!visit.is_under_shell && visit.is_current);
}

#[test]
fn a_librarys_browse_keeps_its_choices() {
    let library = |media_type: Option<&str>| Source::Library {
        library_id: "films".to_owned(),
        title: "Films".to_owned(),
        media_type: media_type.map(str::to_owned),
    };
    let browse = Target::of_root(Root::Grid {
        source: library(Some("movie")),
    });
    let needs = serde_json::to_value(browse.needs().unwrap()).unwrap();
    let wanted =
        serde_json::json!({ "of": "library", "library_id": "films", "media_type": "movie" });
    assert_eq!(needs, wanted);
    let history = Root::Grid {
        source: Source::History {},
    };
    assert_eq!(Target::of_root(history).needs(), None);
}

#[test]
fn the_shell_says_how_focus_comes_to_the_page() {
    let mut app = App::at_home();
    app.shell_asks(Request::EnterRoot { entry: Way::Again });
    let entry = Way::Again;
    assert_eq!(app.steps, [Step::Enter { page: 2, entry }]);
}

#[test]
fn the_pages_over_the_shell() {
    let history = Target::Grid {
        source: Source::History {},
        keeps_choices: false,
    };
    let pages = [
        (Over::History, history, (false, false)),
        // While it faded in, the shell would show through it.
        (Over::Settings, Target::Settings, (false, true)),
        (
            Over::ChangeAccount,
            Target::ChangeAccount { is_sample: false },
            (false, false),
        ),
    ];
    for (over, target, how) in pages {
        let mut app = App::at_home();
        app.shell_asks(Request::OpenOver { page: over });
        assert_eq!(app.on_screen(), &target);
        assert_eq!(app.shown(), how);
        assert_eq!(app.way.is_fading(), !how.1);
        assert!(app.ended.is_empty());
        app.rest();
        assert!(app.back());
        assert_eq!(app.on_screen(), &Target::Shell);
        assert_eq!(app.shown(), (true, false));
        assert!(app.steps.contains(&Step::Call(Call::ShellComes)));
        let screen = Step::Show {
            screen: Screen::Shell {
                shell: 1,
                under: Some(2),
            },
            is_back: true,
            is_at_once: false,
        };
        assert!(app.steps.contains(&screen), "with the page under it");
    }
}

#[test]
fn a_covered_shell_and_another_viewers_ask_for_nothing() {
    let mut app = App::at_home();
    let shell = app.shell();
    app.over(Over::Settings);
    app.asks(shell, Request::ShowRoot { root: Root::Search });
    assert!(app.steps.is_empty());

    let mut app = App::at_home();
    app.session.act_as(Some("robin".to_owned()));
    app.show_root(Root::Search);
    assert!(app.steps.is_empty());
}

#[test]
fn only_the_page_under_the_bar_offers_the_watchlist() {
    let mut app = App::at_home();
    app.show_root(Root::ForYou);
    app.rest();
    let shell = app.shell();
    app.ask(Request::OfferWatchlist);
    assert_eq!(app.told(), [(shell, &Told::NothingToRecommend)]);
    // The one before is over.
    app.rest();
    app.asks(2, Request::OfferWatchlist);
    assert!(app.told().is_empty());
}
