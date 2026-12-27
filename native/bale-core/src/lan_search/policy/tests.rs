//! The search with a clock of the test's own.

use super::*;

struct Visit {
    policy: Policy,
    now: Instant,
}

fn device(key: &str, id: &str, last: u8) -> Device {
    Device {
        key: key.into(),
        name: format!("Device {key}"),
        text: Some(vec![format!("id={id}")]),
        addresses: Some(vec![format!("192.0.2.{last}")]),
        port: Some(8090),
    }
}

fn found(id: &str, last: u8) -> FoundServer {
    FoundServer {
        id: id.into(),
        name: id.into(),
        address: format!("http://192.0.2.{last}:8090"),
    }
}

/// A search that browses.
fn searching() -> Visit {
    let now = Instant::now();
    let mut visit = Visit {
        policy: Policy::new(now),
        now,
    };
    assert_eq!(visit.steps(), [Step::Browse]);
    visit
}

impl Visit {
    fn steps(&mut self) -> Vec<Step> {
        self.policy.take_steps()
    }

    fn hear(&mut self, heard: Heard) -> Vec<Step> {
        self.policy.hear(heard, self.now);
        self.steps()
    }

    fn see(&mut self, device: Device) -> Vec<Step> {
        self.hear(Heard::Device(device))
    }

    fn answer(&mut self, ticket: u64, server: Option<FoundServer>) -> Vec<Step> {
        self.policy.answered(ticket, server, self.now);
        self.steps()
    }

    /// The first thing that is to happen after so long, and not before.
    fn after(&mut self, seconds: u64) -> Vec<Step> {
        let at = self.now + Duration::from_secs(seconds);
        assert_eq!(self.policy.wakes_at(), at);
        self.policy.time_passed(at - Duration::from_millis(1));
        assert_eq!(self.steps(), []);
        self.now = at;
        self.policy.time_passed(at);
        self.steps()
    }

    /// One server that was seen and is listed. Its ticket.
    fn listed(&mut self) -> u64 {
        let ticket = tickets(&self.see(device("a", "silo", 10)))[0];
        self.answer(ticket, Some(found("silo", 10)));
        ticket
    }
}

/// Who is asked.
fn tickets(steps: &[Step]) -> Vec<u64> {
    let asked = steps.iter().filter_map(|step| match step {
        Step::Ask(candidate) => Some(candidate.ticket),
        _ => None,
    });
    asked.collect()
}

fn note(confirmed: bool, misses: u32) -> Step {
    Step::Note(format!(
        "LAN candidate confirmed={confirmed} misses={misses}"
    ))
}

#[test]
fn a_server_is_listed_once_it_confirmed_who_it_is() {
    let mut visit = searching();
    let steps = visit.see(device("a", "silo", 10));
    let candidate = Candidate {
        ticket: 1,
        id: "silo".into(),
        name: "Device a".into(),
        origins: vec!["http://192.0.2.10:8090".into()],
    };
    assert_eq!(steps, [Step::Publish(vec![]), Step::Ask(candidate)]);
    let steps = visit.answer(1, Some(found("silo", 10)));
    let list = Step::Publish(vec![found("silo", 10)]);
    assert_eq!(steps, [note(true, 0), list]);
    assert_eq!(
        visit.hear(Heard::Enumerated),
        [Step::Note("LAN browse enumeration complete".into())]
    );
}

#[test]
fn a_new_server_gets_a_second_attempt_after_3_seconds() {
    let mut visit = searching();
    visit.see(device("a", "silo", 10));
    assert_eq!(visit.answer(1, None), []);
    let again = visit.after(3);
    assert_eq!(tickets(&again), [1]);
    let steps = visit.answer(1, None);
    assert_eq!(steps, [note(false, 0), Step::Publish(vec![])]);
    // And then with every refresh, twice again.
    assert_eq!(tickets(&visit.after(27)), [1]);
    assert_eq!(visit.answer(1, None), []);
    assert_eq!(tickets(&visit.after(3)), [1]);
}

#[test]
fn a_listed_server_is_asked_every_30_seconds_and_goes_after_three_misses() {
    let mut visit = searching();
    let ticket = visit.listed();
    let list = || Step::Publish(vec![found("silo", 10)]);
    for misses in 1..=2 {
        assert_eq!(tickets(&visit.after(30)), [ticket]);
        assert_eq!(visit.answer(ticket, None), [note(false, misses), list()]);
    }
    assert_eq!(tickets(&visit.after(30)), [ticket]);
    let gone = visit.answer(ticket, None);
    assert_eq!(gone, [note(false, 3), Step::Publish(vec![])]);
    // It is announced still, so it is asked still.
    assert_eq!(tickets(&visit.after(30)), [ticket]);
    let back = visit.answer(ticket, Some(found("silo", 10)));
    assert_eq!(back, [note(true, 0), list()]);
}

#[test]
fn a_question_under_way_is_not_asked_again() {
    let mut visit = searching();
    visit.listed();
    assert_eq!(visit.after(30).len(), 1);
    assert_eq!(visit.after(30), []);
}

#[test]
fn four_are_asked_at_a_time() {
    let mut visit = searching();
    let mut asked = Vec::new();
    for (index, key) in ["a", "b", "c", "d", "e", "f", "g"].iter().enumerate() {
        asked.extend(tickets(&visit.see(device(key, key, 10 + index as u8))));
    }
    assert_eq!(asked, [1, 2, 3, 4]);
    assert_eq!(tickets(&visit.answer(2, Some(found("b", 11)))), [5]);
    // One that goes makes room only when its question is over, and one that waits doesn't come up at all.
    let steps = visit.hear(Heard::Gone("a".into()));
    assert_eq!(steps[0], Step::Drop(1));
    assert!(tickets(&steps).is_empty());
    assert!(tickets(&visit.hear(Heard::Gone("f".into()))).is_empty());
    assert_eq!(
        visit.answer(1, Some(found("a", 10)))[..],
        visit_asks(7, "g", 16)
    );
}

fn visit_asks(ticket: u64, key: &str, last: u8) -> [Step; 1] {
    [Step::Ask(Candidate {
        ticket,
        id: key.into(),
        name: format!("Device {key}"),
        origins: vec![format!("http://192.0.2.{last}:8090")],
    })]
}

#[test]
fn a_wait_for_the_second_attempt_takes_no_room() {
    let mut visit = searching();
    for (index, key) in ["a", "b", "c", "d", "e"].iter().enumerate() {
        visit.see(device(key, key, 10 + index as u8));
    }
    assert_eq!(tickets(&visit.answer(1, None)), [5]);
}

#[test]
fn an_update_that_changes_nothing_asks_nobody() {
    let mut visit = searching();
    visit.listed();
    assert_eq!(visit.see(device("a", "silo", 10)), []);
    // Nor does one without an address, which can come later.
    let mut bare = device("a", "silo", 10);
    bare.addresses = None;
    assert_eq!(visit.see(bare), []);
    let mut bare = device("b", "silo", 10);
    bare.port = None;
    assert_eq!(visit.see(bare), []);
}

#[test]
fn a_server_that_moved_is_asked_anew() {
    let mut visit = searching();
    visit.listed();
    // Its old address is still one of them: it stays listed meanwhile.
    let mut both = device("a", "silo", 10);
    both.addresses = Some(vec!["192.0.2.10".into(), "192.0.2.20".into()]);
    let steps = visit.see(both);
    assert_eq!(steps[0], Step::Publish(vec![found("silo", 10)]));
    assert_eq!(tickets(&steps), [2]);
    // It has another one only. Nobody waits for the last answer any more.
    let steps = visit.see(device("a", "silo", 30));
    assert_eq!(steps, [Step::Drop(2), Step::Publish(vec![]), ask_again(3)]);
    assert_eq!(visit.answer(2, Some(found("silo", 10))), []);
    // Another server took its place there.
    visit.answer(3, Some(found("silo", 30)));
    let steps = visit.see(device("a", "other", 30));
    assert_eq!(steps[0], Step::Publish(vec![]));
    assert_eq!(tickets(&steps), [4]);
}

fn ask_again(ticket: u64) -> Step {
    Step::Ask(Candidate {
        ticket,
        id: "silo".into(),
        name: "Device a".into(),
        origins: vec!["http://192.0.2.30:8090".into()],
    })
}

#[test]
fn one_that_goes_is_not_listed_any_more() {
    let mut visit = searching();
    visit.listed();
    let steps = visit.hear(Heard::Gone("a".into()));
    assert_eq!(steps, [Step::Publish(vec![])]);
    visit.listed();
    // Without its identity it can't be told what it is.
    let mut nameless = device("a", "silo", 10);
    nameless.text = Some(vec!["v=2".into()]);
    assert_eq!(visit.see(nameless), [Step::Publish(vec![])]);
}

#[test]
fn a_failed_browse_starts_again_after_2_seconds_once() {
    let mut visit = searching();
    let ticket = visit.listed();
    assert_eq!(visit.hear(Heard::Failed), []);
    let anew = [Step::StopBrowsing, Step::Publish(vec![]), Step::Browse];
    assert_eq!(visit.after(2), anew);
    // What was found before is asked no more.
    assert_eq!(visit.answer(ticket, Some(found("silo", 10))), []);
    // From then on with the refreshes only.
    visit.policy.browse_failed(visit.now);
    assert_eq!(visit.after(28), anew);
    assert_eq!(visit.after(30), []);
}

#[test]
fn a_question_under_way_ends_with_its_browse() {
    let mut visit = searching();
    visit.see(device("a", "silo", 10));
    visit.hear(Heard::Failed);
    let steps = visit.after(2);
    assert_eq!(steps[..2], [Step::StopBrowsing, Step::Drop(1)]);
}

#[test]
fn a_long_sleep_is_followed_by_one_refresh() {
    let mut visit = searching();
    visit.listed();
    visit.now += Duration::from_secs(4000);
    visit.policy.time_passed(visit.now);
    assert_eq!(tickets(&visit.steps()), [1]);
    assert_eq!(visit.policy.wakes_at(), visit.now + REFRESH);
}
