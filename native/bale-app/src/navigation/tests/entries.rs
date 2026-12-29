//! A page lives from its opening until nothing leads back to it.

use super::*;

#[test]
fn a_page_ends_when_it_is_left() {
    let mut app = App::at_home();
    app.open_title("film");
    app.ask(Request::Person {
        person_id: "7".to_owned(),
    });
    assert!(app.ended.is_empty(), "Back returns to both");
    app.rest();
    assert!(app.back());
    assert_eq!(app.ended, [4]);
    assert_eq!(app.steps.last(), Some(&Step::End(vec![4])), "last of all");
    app.rest();
    assert!(app.back());
    assert_eq!(app.ended, [4, 3]);
}

#[test]
fn a_page_under_the_player_lives() {
    let mut app = App::at_home();
    app.open_title("film");
    app.tell(Event::DebugPlayer);
    app.tell(Event::NextEpisode);
    app.tell(Event::PlayerLeft);
    assert!(app.ended.is_empty());
}

#[test]
fn a_page_that_cant_be_made_leaves_everything_as_it_was() {
    struct Nothing(Session);
    impl Host for Nothing {
        fn viewer(&self) -> Option<Viewer> {
            self.0.viewer()
        }

        fn make(&mut self, _: &Target, _: Option<u64>) -> Option<u64> {
            None
        }

        fn call(&mut self, call: Call) -> Answer {
            self.0.call(call)
        }

        fn takes_back(&mut self, whose: Taker) -> Taken {
            self.0.takes_back(whose)
        }
    }
    let mut app = App::at_home();
    let request = Box::new(Request::Person {
        person_id: "7".to_owned(),
    });
    let mut host = Nothing(app.session);
    let steps = app.way.step(Event::Asked { page: 2, request }, &mut host);
    assert!(steps.is_empty());
    let screen = Screen::Shell {
        shell: 1,
        under: Some(2),
    };
    assert_eq!(app.way.screen(), Some(screen));
}
