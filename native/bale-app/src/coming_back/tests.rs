use super::*;

const SECOND: Duration = Duration::from_secs(1);

/// The system and the app around [`ComingBack`], with a clock that only goes on when it is told to.
struct System {
    app: ComingBack,
    now: Instant,
}

impl System {
    fn new() -> Self {
        Self {
            app: ComingBack::default(),
            now: Instant::now(),
        }
    }

    fn says(&mut self, event: Event) -> Vec<Step> {
        self.app.step(event, self.now)
    }

    /// Bale leaves the screen, up to the player's closing.
    fn left(leave: u64) -> Self {
        let mut system = Self::new();
        system.says(Event::EnteredBackground { leave });
        system
    }
}

fn suspending(leave: u64) -> Event {
    Event::Suspending {
        leave,
        time_left_ms: 5000,
    }
}

const fn visible(is_visible: bool) -> Event {
    Event::Visible { is_visible }
}

#[test]
fn leaving_ends_the_test_and_rests_the_pages_before_the_player_closes() {
    let mut system = System::new();
    let steps = system.says(Event::EnteredBackground { leave: 1 });
    assert_eq!(
        steps,
        [
            Step::EndSpeedTest,
            Step::NobodyLooks,
            Step::SearchForServer { is_on: false },
            Step::PagesRest,
            Step::ClosePlayer { leave: 1 },
        ]
    );
    assert!(system.app.is_away());
}

#[test]
fn a_suspend_gives_back_what_the_driver_caches_first() {
    let mut system = System::new();
    assert_eq!(
        system.says(suspending(1)),
        [
            Step::Power { is_on: false },
            Step::NobodyLooks,
            Step::SearchForServer { is_on: false },
            Step::PagesRest,
            Step::ClosePlayer { leave: 1 },
        ]
    );
    // The pages rest again, for what came to them since the app left the screen; nobody looked anyway.
    let mut system = System::left(1);
    assert_eq!(
        system.says(suspending(2)),
        [
            Step::Power { is_on: false },
            Step::PagesRest,
            Step::ClosePlayer { leave: 2 },
        ]
    );
}

#[test]
fn what_the_player_used_is_freed_after_it_has_closed_and_its_servers_are_saved() {
    let mut system = System::left(1);
    assert_eq!(
        system.says(Event::PlayerClosed { leave: 1 }),
        [Step::SaveFilmServers { leave: 1 }]
    );
    assert_eq!(
        system.says(Event::FilmServersSaved { leave: 1 }),
        [Step::Collect {
            leave: 1,
            wait: 3 * SECOND
        }]
    );
    assert_eq!(
        system.says(Event::Collected { leave: 1 }),
        [
            Step::ReleaseIdle {
                why: Why::Background
            },
            Step::Left { leave: 1 }
        ]
    );
    // It is over: nothing comes of a late word.
    assert_eq!(system.says(Event::Collected { leave: 1 }), []);
    assert_eq!(system.says(Event::PlayerClosed { leave: 1 }), []);
    assert_eq!(system.says(Event::FilmServersSaved { leave: 1 }), []);
}

#[test]
fn a_suspend_waits_no_longer_than_the_system_does() {
    let left = |player_took: Duration| {
        let mut system = System::new();
        system.says(suspending(1));
        system.says(Event::PlayerClosed { leave: 1 });
        system.now += player_took;
        system.says(Event::FilmServersSaved { leave: 1 })
    };
    let collects = |wait| [Step::Collect { leave: 1, wait }];
    assert_eq!(left(Duration::ZERO), collects(3 * SECOND));
    assert_eq!(left(4 * SECOND), collects(Duration::from_millis(750)));
    assert_eq!(left(Duration::from_millis(4900)), collects(Duration::ZERO));
    assert_eq!(left(6 * SECOND), collects(Duration::ZERO));
}

/// Both ways of being back while something of the leave is still going on.
fn returns() -> [Event; 2] {
    [Event::LeftBackground, Event::Resuming { is_visible: true }]
}

#[test]
fn nothing_is_freed_for_a_viewer_who_is_back() {
    for back in returns() {
        // While the player closes: the servers are saved all the same.
        let mut system = System::left(1);
        system.says(back);
        assert!(!system.app.is_away());
        let saves = system.says(Event::PlayerClosed { leave: 1 });
        assert_eq!(saves, [Step::SaveFilmServers { leave: 1 }]);
        let ends = system.says(Event::FilmServersSaved { leave: 1 });
        assert_eq!(ends, [Step::Left { leave: 1 }]);

        // While memory is freed: the graphics devices stay.
        let mut system = System::left(1);
        system.says(Event::PlayerClosed { leave: 1 });
        system.says(Event::FilmServersSaved { leave: 1 });
        system.says(back);
        let ends = system.says(Event::Collected { leave: 1 });
        assert_eq!(ends, [Step::Left { leave: 1 }]);
    }
}

#[test]
fn a_viewer_who_was_back_and_left_again_has_another_leave() {
    let mut system = System::left(1);
    system.says(Event::PlayerClosed { leave: 1 });
    system.says(Event::LeftBackground);
    system.says(Event::EnteredBackground { leave: 2 });
    let first = system.says(Event::FilmServersSaved { leave: 1 });
    assert_eq!(first, [Step::Left { leave: 1 }]);
    system.says(Event::PlayerClosed { leave: 2 });
    let second = system.says(Event::FilmServersSaved { leave: 2 });
    assert!(matches!(second[..], [Step::Collect { leave: 2, .. }]));
}

#[test]
fn a_suspend_during_a_leave_ends_beside_it() {
    let mut system = System::left(1);
    system.says(suspending(2));
    // In whatever order the two get there.
    for leave in [2, 1] {
        system.says(Event::PlayerClosed { leave });
    }
    for (leave, why) in [(1, Why::Background), (2, Why::Suspend)] {
        let collects = system.says(Event::FilmServersSaved { leave });
        assert!(matches!(collects[..], [Step::Collect { .. }]));
        let ends = system.says(Event::Collected { leave });
        assert_eq!(ends, [Step::ReleaseIdle { why }, Step::Left { leave }]);
    }
}

#[test]
fn a_resume_off_screen_draws_nothing_and_is_no_return() {
    let mut system = System::left(1);
    system.says(suspending(2));
    let steps = system.says(Event::Resuming { is_visible: false });
    assert_eq!(steps, [Step::Power { is_on: true }]);
    assert!(system.app.is_away());
    system.says(Event::PlayerClosed { leave: 2 });
    let goes_on = system.says(Event::FilmServersSaved { leave: 2 });
    assert!(matches!(goes_on[..], [Step::Collect { leave: 2, .. }]));
}

const BACK: [Step; 4] = [
    Step::ReadConnection,
    Step::ReadAudioOutput,
    Step::PagesWake,
    Step::PlayerGoesBack,
];

/// The system says three things when Bale is in front again, in any order; each has its effect once.
#[test]
fn being_back_does_not_depend_on_the_order_of_the_systems_words() {
    let words = [
        Event::Resuming { is_visible: true },
        visible(true),
        Event::LeftBackground,
    ];
    for order in [
        [0, 1, 2],
        [0, 2, 1],
        [1, 0, 2],
        [1, 2, 0],
        [2, 0, 1],
        [2, 1, 0],
    ] {
        let mut system = System::left(1);
        system.says(suspending(2));
        let steps: Vec<_> = order
            .iter()
            .flat_map(|&at| system.says(words[at]))
            .collect();
        let count = |step: Step| steps.iter().filter(|&&one| one == step).count();
        assert_eq!(count(Step::Power { is_on: true }), 1, "{order:?}");
        assert_eq!(count(Step::SearchForServer { is_on: true }), 1, "{order:?}");
        for step in BACK {
            assert_eq!(count(step), 1, "{order:?}");
        }
        assert_eq!(steps.len(), 6, "{order:?}");
        assert!(!system.app.is_away());
    }
}

#[test]
fn the_guide_in_front_only_stops_the_search_for_the_server() {
    let mut system = System::new();
    assert_eq!(system.says(visible(true)), []);
    assert_eq!(
        system.says(visible(false)),
        [Step::NobodyLooks, Step::SearchForServer { is_on: false }]
    );
    assert!(!system.app.is_away());
    assert_eq!(system.says(visible(false)), []);
    assert_eq!(
        system.says(visible(true)),
        [Step::SearchForServer { is_on: true }]
    );
}

#[test]
fn the_start_is_a_return_from_nowhere() {
    let mut system = System::new();
    assert_eq!(system.says(Event::LeftBackground), BACK);
    assert_eq!(system.app.returns, 0);
}

/// The .NET tests hold the host to the same samples (AppWindowTests).
#[test]
fn what_the_system_says_is_as_the_host_writes_it() {
    let samples = include_str!("../../tests/data/window.json");
    let mut samples: serde_json::Value = serde_json::from_str(samples).unwrap();
    let events: Vec<Event> = serde_json::from_value(samples["system"].take()).unwrap();
    assert_eq!(
        events,
        [
            Event::EnteredBackground { leave: 1 },
            suspending(2),
            Event::Resuming { is_visible: false },
            Event::LeftBackground,
            visible(true),
            Event::PlayerClosed { leave: 1 },
            Event::Collected { leave: 1 },
        ]
    );
}
