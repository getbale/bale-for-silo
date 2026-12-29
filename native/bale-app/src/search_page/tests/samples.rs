//! The debug server's Search, for which no server is asked.

use super::*;
use crate::host::ToastKind;

fn sample(sample: Sample) -> Visit {
    let mut visit = Visit::new(&["ab"]);
    visit.page = SearchPage::sample(sample);
    visit.enter();
    visit
}

fn shown(visit: &Visit) -> (Option<&str>, usize, usize, usize) {
    let screen = &visit.screen;
    let cards = (screen.items.len(), screen.people.len());
    (visit.count(), cards.0, cards.1, screen.requests.len())
}

#[test]
fn each_state_of_the_renders_can_be_looked_at() {
    let mut visit = sample(Sample::Some);
    assert_eq!(shown(&visit), (Some("3 results"), 3, 0, 16));
    assert!(visit.is_in_field());
    visit.press("Movies");
    assert_eq!(shown(&visit), (Some("12 results"), 12, 0, 16));
    let marked = visit
        .screen
        .requests
        .iter()
        .filter(|card| card.face.mark.is_some());
    assert_eq!(marked.count(), 2);

    let visit = sample(Sample::None);
    assert_eq!(shown(&visit), (Some("No results"), 0, 0, 16));
    assert_eq!(visit.hint(), "You can request a title below.");

    let visit = sample(Sample::People);
    assert_eq!(shown(&visit), (Some("No matching titles"), 0, 3, 16));
    assert_eq!(visit.screen.state, State::Content);

    let mut visit = sample(Sample::Filter);
    assert_eq!(shown(&visit), (Some("16 to request"), 16, 0, 0));
    visit.go_down();
    assert_eq!(visit.pill(), Some("Request"));
}

#[test]
fn nothing_of_them_reaches_a_server_or_opens() {
    let mut visit = sample(Sample::Some);
    let toast = || Request::Toast {
        text: "Sample page: nothing was opened".to_owned(),
        kind: ToastKind::Info,
    };
    visit.go_to(0, 2);
    assert_eq!(visit.activate(0), Some(toast()));
    visit.time_up();
    let id = visit.screen.requests[0].id.clone();
    visit.drawn(grid_content::Event::Request { index: 0, id });
    assert_eq!(visit.asked.pop(), Some(toast()));
    visit.go_to(0, 2);
    visit.change_card(CardAction::Watched);
    visit.search("another");
    // What the session says of requests is of another page.
    visit.told(Told::Requester { viewer: None });
    assert_eq!(shown(&visit), (Some("3 results"), 3, 0, 16));
    visit.come_back();
    assert!(visit.requests().is_empty() && visit.read_ahead.is_empty());
}
