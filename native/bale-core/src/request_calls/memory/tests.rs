use super::*;
use crate::catalog::wire;
use serde_json::{Value, json};

const SECOND: Duration = Duration::from_secs(1);

pub fn request(json: Value) -> OwnRequest {
    let read: wire::requests::MediaRequest = wire::read(json.to_string().as_bytes()).unwrap();
    OwnRequest::of(read).unwrap()
}

/// A pending request for the movie 7.
fn pending(id: &str, updated: &str) -> OwnRequest {
    request(json!({
        "id": id, "media_type": "movie", "tmdb_id": 7, "status": "pending", "outcome": "active",
        "created_at": "2026-01-01T00:00:00Z", "updated_at": updated,
    }))
}

fn movie() -> TitleId {
    TitleId {
        media_type: "movie".into(),
        tmdb_id: 7,
    }
}

const EVERYTHING: Features = Features {
    enabled: true,
    follow: true,
    remove: true,
};

/// A viewer who may do everything and has these requests.
fn viewer(memory: &RequestsMemory, own: Vec<OwnRequest>, now: Instant) -> Viewer {
    let viewer = memory.viewer(1).unwrap();
    let mut state = viewer.state().unwrap();
    state.set_features(EVERYTHING);
    let own = own.into_iter().map(Arc::new).collect();
    let writes = state.writes();
    state.keep_list(own, writes, now);
    drop(state);
    viewer
}

/// Whether the server's words leave the title to be requested.
fn standing(viewer: &Viewer, now: Instant, can_be_requested: bool) -> Standing {
    let mut state = viewer.state().unwrap();
    state.standing(&movie(), now, |_| can_be_requested)
}

#[test]
fn a_greater_number_forgets_everything_and_a_smaller_one_is_over() {
    let memory = RequestsMemory::default();
    let now = Instant::now();
    let old = viewer(&memory, vec![pending("a", "2026-01-01T00:00:00Z")], now);
    let mark = old.begin(Write::Remove, |_| true).unwrap().unwrap();
    old.state().unwrap().hold_submission(movie(), now);

    let new = memory.viewer(2).unwrap();
    assert!(matches!(old.check(), Err(ApiError::Stopped)));
    assert!(matches!(memory.viewer(1), Err(ApiError::Stopped)));
    let mut state = new.state().unwrap();
    assert_eq!(state.features(), Features::default());
    assert!(state.own().is_empty() && !state.list_counts(now));
    assert!(!state.standing(&movie(), now, |_| true).submission_held);
    drop(state);

    // The old viewer's mark is gone, and taking it back leaves the new one's.
    let of_new = new.begin(Write::Remove, |_| true).unwrap().unwrap();
    drop(mark);
    assert!(new.begin(Write::Remove, |_| true).unwrap().is_none());
    drop(of_new);
    assert!(new.begin(Write::Remove, |_| true).unwrap().is_some());
    // The same number again is the same viewer.
    memory.viewer(2).unwrap();
    assert!(new.check().is_ok());
}

#[test]
fn the_list_counts_for_half_a_minute_and_until_the_viewer_changes_it() {
    let memory = RequestsMemory::default();
    let now = Instant::now();
    let viewer = viewer(&memory, vec![pending("a", "2026-01-01T00:00:00Z")], now);
    let mut state = viewer.state().unwrap();
    assert!(state.list_counts(now + 30 * SECOND - Duration::from_millis(1)));
    assert!(!state.list_counts(now + 30 * SECOND));

    // Without the removed request the list is still what the server has.
    state.confirm_removal("a");
    assert!(state.own().is_empty() && state.list_counts(now));
    state.confirm(pending("b", "2026-01-01T00:00:00Z"));
    assert!(!state.list_counts(now));
    assert_eq!(state.own().len(), 1);
}

#[test]
fn a_list_read_while_a_change_landed_is_dropped() {
    let memory = RequestsMemory::default();
    let now = Instant::now();
    let viewer = viewer(&memory, Vec::new(), now);
    let mut state = viewer.state().unwrap();
    let began = state.writes();
    state.confirm(pending("new", "2026-01-01T00:00:00Z"));
    state.keep_list(Vec::new(), began, now);
    assert_eq!(state.own()[0].id(), "new");
    assert!(!state.list_counts(now));

    let began = state.writes();
    state.confirm_removal("new");
    let stale = vec![Arc::new(pending("new", "2026-01-01T00:00:00Z"))];
    state.keep_list(stale, began, now);
    assert!(state.own().is_empty());

    let began = state.writes();
    let list = vec![Arc::new(pending("b", "2026-01-01T00:00:00Z"))];
    state.keep_list(list, began, now);
    assert!(state.own()[0].id() == "b" && state.list_counts(now));
}

#[test]
fn a_confirmed_request_takes_the_place_of_what_was_known_of_it() {
    let memory = RequestsMemory::default();
    let now = Instant::now();
    let own = ["a", "b"].map(|id| pending(id, "2026-01-01T00:00:00Z"));
    let viewer = viewer(&memory, own.into(), now);
    let mut state = viewer.state().unwrap();
    state.confirm(request(json!({
        "id": "a", "media_type": "movie", "tmdb_id": 7, "status": "pending", "outcome": "cancelled",
    })));
    let ids: Vec<_> = state.own().iter().map(|own| own.id()).collect();
    assert_eq!(ids, ["b", "a"]);
    let outcome = &state.request("a").unwrap().record.outcome;
    assert_eq!(outcome.as_deref(), Some("cancelled"));
}

#[test]
fn an_unconfirmed_submission_is_held_for_a_minute_or_until_the_title_was_requested() {
    let memory = RequestsMemory::default();
    let now = Instant::now();
    let viewer = viewer(&memory, Vec::new(), now);
    let allows = |now| viewer.state().unwrap().allows_create(&movie(), now);
    assert!(allows(now));
    viewer.state().unwrap().hold_submission(movie(), now);

    let last = now + 60 * SECOND - Duration::from_millis(1);
    assert!(standing(&viewer, last, true).submission_held && !allows(last));
    assert!(allows(now + 60 * SECOND));
    assert!(!standing(&viewer, now + 60 * SECOND, true).submission_held);
    // It is forgotten, not only over.
    assert!(!standing(&viewer, now, true).submission_held);

    viewer.state().unwrap().hold_submission(movie(), now);
    assert!(!standing(&viewer, now, false).submission_held);
    assert!(!standing(&viewer, now, true).submission_held && allows(now));
}

#[test]
fn an_unconfirmed_cancellation_is_held_for_a_minute_or_until_its_request_changed() {
    const BEFORE: &str = "2026-01-01T00:00:00Z";
    let memory = RequestsMemory::default();
    let now = Instant::now();
    let viewer = viewer(&memory, vec![pending("a", BEFORE)], now);
    let own = || Arc::clone(viewer.state().unwrap().request("a").unwrap());
    let allows = |now| {
        let own = own();
        viewer.state().unwrap().allows_cancel(&own, now)
    };
    let hold = || {
        let own = own();
        viewer.state().unwrap().hold_cancellation(&own, now);
    };
    let read = |list: Vec<OwnRequest>, now| {
        let mut state = viewer.state().unwrap();
        let writes = state.writes();
        state.keep_list(list.into_iter().map(Arc::new).collect(), writes, now);
    };
    assert!(allows(now));
    hold();
    let last = now + 60 * SECOND - Duration::from_millis(1);
    assert!(standing(&viewer, last, true).cancellation_held && !allows(last));

    // A list that says the same leaves it; the same time in other words is the same.
    read(vec![pending("a", "2026-01-01T01:00:00.000+01:00")], now);
    assert!(standing(&viewer, now, true).cancellation_held);
    read(vec![pending("a", "2026-01-01T00:00:01Z")], now);
    assert!(!standing(&viewer, now, true).cancellation_held && allows(now));

    hold();
    read(Vec::new(), now);
    read(vec![pending("a", "2026-01-01T00:00:01Z")], now);
    assert!(allows(now), "the request was gone for a while");

    hold();
    assert!(allows(now + 60 * SECOND));
    assert!(!standing(&viewer, now + 60 * SECOND, true).cancellation_held);
    assert!(!standing(&viewer, now, true).cancellation_held);
}

#[test]
fn one_change_of_a_kind_is_on_its_way_at_a_time() {
    let memory = RequestsMemory::default();
    let viewer = memory.viewer(1).unwrap();
    let begin = |write: Write| viewer.begin(write, |_| true).unwrap();
    let other = TitleId {
        media_type: "series".into(),
        tmdb_id: 7,
    };
    let first = begin(Write::Create(movie())).unwrap();
    assert!(begin(Write::Create(movie())).is_none());
    // Another title, and another kind of change for the same one.
    assert!(begin(Write::Create(other)).is_some());
    assert!(begin(Write::Follow(movie())).is_some());
    drop(first);
    assert!(begin(Write::Create(movie())).is_some());

    let cancels = begin(Write::Cancel("a".into()));
    assert!(begin(Write::Cancel("a".into())).is_none());
    assert!(begin(Write::Cancel("b".into())).is_some());
    drop(cancels);
    // What the memory doesn't allow leaves no mark.
    assert!(viewer.begin(Write::Remove, |_| false).unwrap().is_none());
    assert!(begin(Write::Remove).is_some());
}

#[test]
fn a_panic_takes_the_mark_back() {
    let memory = RequestsMemory::default();
    let viewer = memory.viewer(1).unwrap();
    let panics = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _mark = viewer.begin(Write::Remove, |_| true).unwrap().unwrap();
        panic!("a test's own");
    }));
    assert!(panics.is_err());
    assert!(viewer.begin(Write::Remove, |_| true).unwrap().is_some());
}

#[test]
fn a_title_stands_with_its_active_request_else_the_newest() {
    let own = |id: &str, outcome: &str, created: Option<&str>| {
        request(json!({
            "id": id, "media_type": "movie", "tmdb_id": 7, "status": "x", "outcome": outcome, "created_at": created,
        }))
    };
    let other = request(json!({
        "id": "series", "media_type": "series", "tmdb_id": 7, "status": "x", "outcome": "active",
    }));
    let stands = |list: Vec<OwnRequest>| {
        let memory = RequestsMemory::default();
        let viewer = viewer(&memory, list, Instant::now());
        let own = standing(&viewer, Instant::now(), true).own;
        own.map(|own| own.id().to_owned())
    };
    assert_eq!(stands(vec![other]), None);
    let (early, late) = (Some("2026-01-01T00:00:00Z"), Some("2026-02-01T00:00:00Z"));
    let failed = |id, created| own(id, "failed", created);
    let list = vec![
        failed("late", late),
        own("active", "active", None),
        failed("later", late),
    ];
    assert_eq!(stands(list).as_deref(), Some("active"));
    let list = vec![
        failed("none", None),
        failed("early", early),
        failed("late", late),
        failed("same", late),
    ];
    assert_eq!(stands(list).as_deref(), Some("late"));
}

#[test]
fn only_a_feature_the_server_has_allows_a_change() {
    let memory = RequestsMemory::default();
    let now = Instant::now();
    let failed = request(json!({
        "id": "f", "media_type": "movie", "tmdb_id": 7, "status": "failed", "outcome": "failed",
        "targets": [{ "status": "failed" }, null],
    }));
    let half_done = request(json!({
        "id": "h", "media_type": "movie", "tmdb_id": 8, "status": "failed", "outcome": "failed",
        "targets": [{ "status": "completed" }],
    }));
    let pending = pending("p", "2026-01-01T00:00:00Z");
    let viewer = viewer(&memory, Vec::new(), now);
    let mut state = viewer.state().unwrap();
    assert!(state.allows_remove(&failed) && !state.allows_remove(&half_done));
    assert!(state.allows_cancel(&pending, now) && !state.allows_cancel(&failed, now));
    assert!(!state.allows_remove(&pending));
    state.set_features(Features {
        enabled: true,
        ..Features::default()
    });
    assert!(!state.allows_remove(&failed) && state.allows_cancel(&pending, now));
    state.set_features(Features::default());
    assert!(!state.allows_cancel(&pending, now) && !state.allows_create(&movie(), now));
}

#[test]
fn an_active_request_on_its_way_stops_another_one() {
    let memory = RequestsMemory::default();
    let now = Instant::now();
    let viewer = viewer(&memory, vec![pending("a", "2026-01-01T00:00:00Z")], now);
    let mut state = viewer.state().unwrap();
    assert!(!state.allows_create(&movie(), now));
    state.confirm(request(json!({
        "id": "a", "media_type": "movie", "tmdb_id": 7, "status": "pending", "outcome": "cancelled",
    })));
    assert!(state.allows_create(&movie(), now));
}
