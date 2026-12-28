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

/// The host answers with these (AppWindowTests holds it to them).
#[test]
fn what_the_host_says_is_understood() {
    #[derive(Deserialize)]
    struct Samples {
        events: Vec<Event>,
        answers: Vec<Answer>,
        facts: Vec<super::super::target::Facts>,
        calls: Vec<serde_json::Value>,
    }
    let samples = include_str!("../../../tests/data/navigation.json");
    let samples: Samples = serde_json::from_str(samples).unwrap();
    assert_eq!(samples.events.len(), 23);
    assert!(matches!(
        &samples.events[2],
        Event::SignOutAnswered {
            removes_server: Some(true)
        }
    ));
    assert!(samples.answers[0].is_done && !samples.answers[1].is_done);
    assert_eq!(samples.facts[0].languages, ["de-DE", "de"]);
    assert_eq!(samples.facts[1].filter.as_deref(), Some("{}"));
    assert!(samples.facts[1].preserve);
    let calls: Vec<_> = every_call().iter().map(json).collect();
    assert_eq!(samples.calls, calls);
}

fn json(call: &Call) -> serde_json::Value {
    serde_json::to_value(call).unwrap()
}

/// One of each kind that the host does.
fn every_call() -> Vec<Call> {
    vec![
        Call::LoadPlay {
            page: 4,
            content_id: "film".to_owned(),
            library: None,
        },
        Call::MakePlayer {
            page: 4,
            play: crate::host::Play {
                content_id: "film".to_owned(),
                library: None,
                tracks: super::player::auto(),
                start: Some(12.5),
                is_exact: true,
                episode_number_end: None,
            },
        },
        Call::ShellComes,
        Call::AskToLeave,
        Call::AskToSignOut,
        Call::CloseQuestion,
    ]
}

#[test]
fn what_is_the_sessions_never_leaves_rust() {
    let login = Call::KeepLogin { ticket: 7 };
    assert!(serde_json::to_value(&login).is_err());
}
