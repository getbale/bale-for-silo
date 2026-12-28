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
    assert_eq!(samples.events.len(), 27);
    assert!(matches!(
        &samples.events[3],
        Event::SignOutAnswered {
            removes_server: Some(true)
        }
    ));
    assert_eq!(samples.answers[1].opens, Some(Lead::ChangeAccount));
    assert_eq!(samples.answers[2].profile.as_deref(), Some("sam"));
    assert!(samples.answers[3].was_open && samples.answers[4].has_failed);
    let shell = &samples.facts[0];
    assert_eq!((&*shell.name, &*shell.server), ("Sam", "Home server"));
    assert!(shell.picture.is_some());
    assert_eq!(samples.facts[1].languages, ["de-DE", "de"]);
    assert_eq!(samples.facts[2].filter.as_deref(), Some("{}"));
    assert!(samples.facts[2].preserve);
    assert_eq!(samples.facts[3].requests_viewer, 3);
    let calls: Vec<_> = every_call().iter().map(json).collect();
    assert_eq!(samples.calls, calls);
}

fn json(call: &Call) -> serde_json::Value {
    serde_json::to_value(call).unwrap()
}

/// One of each kind.
fn every_call() -> Vec<Call> {
    let (address, account) = ("https://home".to_owned(), "one".to_owned());
    vec![
        Call::OpenPage,
        Call::OpenSaved {
            address: address.clone(),
        },
        Call::UseProfile { id: None },
        Call::OpenProfile {
            profile: sam(),
            proof: Some(crate::text_fields::Text("proof".to_owned())),
        },
        Call::IsOpenAccount {
            account: account.clone(),
            is_sample: false,
        },
        Call::SwitchAccount {
            server: None,
            account: Some(account.clone()),
            is_sample: false,
        },
        Call::SignOutAccount {
            account,
            removes_server: true,
            is_sample: false,
        },
        Call::RemoveServer {
            server: "home".to_owned(),
            is_sample: true,
        },
        Call::AccountsChanged {
            page: 4,
            is_done: true,
            is_sample: false,
        },
        Call::ApproveHttp {
            address: address.clone(),
            is_sample: false,
        },
        Call::SaveServer {
            address: address.clone(),
            server: crate::host::NewServer {
                name: Some("Home server".to_owned()),
                id: None,
            },
            is_sample: false,
        },
        Call::ServerReady {
            page: 4,
            address,
            can_go_back: true,
            is_sample: false,
        },
        Call::KeepLogin { ticket: 7 },
        Call::SignOut {
            removes_server: true,
        },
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
        Call::AutomaticProfile,
        Call::CloseProfile,
        Call::CheckClosedProfile,
        Call::ForgetClosedProfile,
        Call::ReopenProfile,
        Call::LeaveProfile,
        Call::ShellComes,
        Call::AskToLeave,
        Call::AskToSignOut,
        Call::CloseQuestion,
    ]
}
