use serde_json::{Value, json};

use super::*;
use crate::api::Stop;
use crate::test_http::{Reply, Request, TestServer};

fn text(text: &str) -> Option<String> {
    Some(text.to_owned())
}

fn member(id: &str) -> Member {
    Member {
        profile: Profile {
            id: text(id),
            ..Profile::default()
        },
        picture: None,
    }
}

fn primary() -> Member {
    let mut primary = member("primary");
    primary.profile.is_primary = Some(true);
    primary.profile.has_pin = Some(true);
    primary
}

fn managed() -> Household {
    let household = Household::default();
    assert!(household.manage(&primary(), text("manager-proof")));
    household
}

fn members(all: Vec<Member>, limit: Option<i64>) -> Members {
    Members {
        all: all.into(),
        limit,
    }
}

fn pin(id: &str, pin: &str) -> PinArguments {
    PinArguments {
        id: id.to_owned(),
        pin: pin.to_owned(),
    }
}

fn header<'a>(request: &'a Request, name: &str) -> Option<&'a str> {
    let mut headers = request.headers.iter();
    let header = headers.find(|header| header.0.eq_ignore_ascii_case(name))?;
    Some(&header.1)
}

/// A server that answers each request with the next of `replies`, asked by a viewer whose profile has a PIN of its own.
fn with_api<T>(replies: Vec<(u16, Value)>, run: impl FnOnce(Api) -> T) -> (T, Vec<Request>) {
    let replies = Mutex::new(replies.into_iter());
    let server = TestServer::start(move |_| {
        let (status, body) = replies.lock().unwrap().next().unwrap();
        // It has no body: one would be taken for the start of the next answer.
        if status == 204 {
            return Reply::status(status);
        }
        Reply::Full {
            status,
            headers: vec![("content-type".into(), "application/json".into())],
            body: body.to_string().into_bytes(),
        }
    });
    let header = |name: &str, value: &str| (name.to_owned(), value.to_owned());
    let headers = [
        header("Authorization", "Bearer access"),
        header(PROFILE, "viewer"),
        header(PROOF, "viewer-proof"),
    ];
    let answer = run(Api {
        server: &server.base,
        headers: &headers,
        stop: &Stop::default(),
    });
    let requests = server.requests();
    (answer, requests)
}

#[test]
fn only_the_primary_profile_or_a_lone_one_manages() {
    let nobody = members(vec![member("a"), member("b")], None);
    assert!(nobody.primary().is_none());
    assert!(Members::default().primary().is_none());
    let lone = members(vec![member("only")], None);
    assert_eq!(lone.primary().and_then(Member::id), Some("only"));
    let household = members(vec![member("a"), primary()], None);
    assert_eq!(household.primary().and_then(Member::id), Some("primary"));
    assert!(!primary().can_be_deleted() && member("child").can_be_deleted());
}

#[test]
fn a_primary_with_a_pin_manages_only_with_its_proof() {
    let household = Household::default();
    assert!(!household.manage(&primary(), None));
    assert!(!household.manage(&primary(), text(" ")));
    assert!(!household.is_managed());
    assert!(household.manage(&primary(), text("proof")));
    assert!(household.is_managed());
    household.end_managing();
    assert!(!household.is_managed());
    assert!(household.manage(&member("only"), None));
}

#[test]
fn there_is_room_up_to_the_limit() {
    let two = || vec![member("a"), member("b")];
    assert!(members(two(), None).has_room());
    assert!(members(two(), Some(3)).has_room());
    assert!(!members(two(), Some(2)).has_room());
}

#[test]
fn changes_name_the_manager_and_the_list_names_nobody() {
    let saved = json!({ "id": "child", "name": "Kids", "avatar_url": "/a.png" });
    let household = managed();
    let replies = vec![
        (201, saved.clone()),
        (200, saved),
        (204, json!(null)),
        (200, json!({ "items": [{ "id": "a" }], "max_profiles": 4 })),
    ];
    let (_, requests) = with_api(replies, |api| {
        let creation = CreateArguments {
            body: "{\"name\":\"Kids\"}".to_owned(),
        };
        let made = household.create(api, &creation).unwrap();
        assert_eq!(made.name(), "Kids");
        let picture = made.picture.unwrap();
        assert_eq!(picture.url(), format!("{}/a.png", api.server));
        let change = UpdateArguments {
            id: "child".to_owned(),
            body: "{}".to_owned(),
        };
        household.update(api, &change).unwrap();
        let id = "child".to_owned();
        household.delete(api, &DeleteArguments { id }).unwrap();
        household.read(api).unwrap();
    });
    let sent: Vec<_> = requests
        .iter()
        .map(|request| (request.method.as_str(), request.target.as_str()))
        .collect();
    assert_eq!(
        sent,
        [
            ("POST", "/api/v2/profiles"),
            ("PATCH", "/api/v2/profiles/child"),
            ("DELETE", "/api/v2/profiles/child"),
            ("GET", "/api/v2/profiles"),
        ]
    );
    assert_eq!(requests[0].body, b"{\"name\":\"Kids\"}");
    for change in &requests[..3] {
        assert_eq!(header(change, "Authorization"), Some("Bearer access"));
        assert_eq!(header(change, PROFILE), Some("primary"));
        assert_eq!(header(change, PROOF), Some("manager-proof"));
    }
    // Apple b5c73e3a: the list keeps the proof of the viewer's own PIN.
    assert_eq!(header(&requests[3], PROFILE), None);
    assert_eq!(header(&requests[3], PROOF), Some("viewer-proof"));
    let known = household.members();
    assert_eq!((known.all.len(), known.limit), (1, Some(4)));
    assert!(known.by_id("a").is_some() && known.by_id("b").is_none());
}

#[test]
fn a_manager_without_a_pin_sends_no_proof() {
    let household = Household::default();
    assert!(household.manage(&member("only"), None));
    let (_, requests) = with_api(vec![(204, json!(null))], |api| {
        let id = "child".to_owned();
        household.delete(api, &DeleteArguments { id }).unwrap();
    });
    assert_eq!(header(&requests[0], PROFILE), Some("only"));
    assert_eq!(header(&requests[0], PROOF), None);
}

#[test]
fn libraries_and_pins_name_no_profile() {
    let replies = vec![
        (
            200,
            json!({ "items": [
                { "id": "z", "type": "movies" },
                { "id": "b", "name": "B", "type": "shows", "sort_order": 2 },
                { "id": "e", "name": "E", "type": "ebooks", "sort_order": 0 },
                { "id": "", "type": "movies", "sort_order": 0 },
                { "id": "a", "name": "A", "type": "movies", "sort_order": 1 },
            ] }),
        ),
        (200, json!({ "valid": true, "profile_token": "proof" })),
        (200, json!({ "valid": false })),
    ];
    let (_, requests) = with_api(replies, |api| {
        let household = Household::default();
        let libraries = household.libraries(api).unwrap();
        let shown: Vec<_> = libraries.shown.iter().map(|one| one.0.as_str()).collect();
        assert_eq!(shown, ["a", "b", "z"]);
        assert_eq!(libraries.shown[0].1, "A");
        assert_eq!(libraries.assignable.len(), 4);
        let check = |digits| household.check_pin(api, &pin("primary", digits)).unwrap();
        assert_eq!(check("1234"), text("proof"));
        assert_eq!(check("0000"), None);
    });
    for request in &requests {
        assert_eq!(header(request, "Authorization"), Some("Bearer access"));
        assert_eq!(
            (header(request, PROFILE), header(request, PROOF)),
            (None, None)
        );
    }
}

#[test]
fn a_tv_offers_only_the_libraries_it_can_open() {
    let library = |id: Option<&str>, kind: &str, order| profiles::UserLibrary {
        id: id.map(str::to_owned),
        name: None,
        kind: text(kind),
        sort_order: Some(order),
    };
    let all = libraries(vec![
        library(Some("music"), "music", 4),
        library(Some("books"), "books", 0),
        library(Some("shows"), "shows", 2),
        library(Some("audio"), "audiobook", 3),
        library(Some("comics"), "comic", 1),
        library(Some("movies"), "movies", 1),
        library(None, "movies", 0),
    ]);
    let shown: Vec<_> = all.shown.iter().map(|one| one.0.as_str()).collect();
    assert_eq!(shown, ["movies", "shows", "audio", "music"]);
    assert_eq!(all.assignable.len(), 6);
}

#[test]
fn nothing_is_changed_once_managing_ended() {
    let household = managed();
    household.keep_draft(ProfileForm::default());
    household.end_managing();
    let (deleted, requests) = with_api(Vec::new(), |api| {
        let id = "child".to_owned();
        household.delete(api, &DeleteArguments { id })
    });
    assert!(matches!(deleted, Err(ApiError::Invalid(_))));
    assert!(requests.is_empty());
    assert!(household.draft().is_none());
}

#[test]
fn a_draft_is_kept_until_it_is_taken() {
    let household = managed();
    assert!(household.draft().is_none());
    let mut draft = ProfileForm::default();
    draft.name.push('A');
    household.keep_draft(draft);
    assert!(household.draft().is_some_and(|draft| draft.name == "A"));
    assert!(household.take_draft().is_some());
    assert!(household.draft().is_none());
}

#[test]
fn another_account_knows_nothing_of_the_last() {
    let household = managed();
    let items = json!({ "items": [{ "id": "a" }] });
    let (_, requests) = with_api(vec![(200, items.clone()), (200, items)], |api| {
        household.read(api).unwrap();
        household.forget();
        assert!(household.members() == Members::default());
        assert!(!household.is_managed());
        household.read(api).unwrap();
    });
    assert_eq!(requests.len(), 2);
}

#[test]
fn an_answer_for_the_last_account_is_dropped() {
    let household = Arc::new(Household::default());
    let forgetful = Arc::clone(&household);
    let server = TestServer::start(move |_| {
        forgetful.forget();
        Reply::ok(b"{\"items\":[{\"id\":\"a\"}],\"valid\":true,\"profile_token\":\"p\"}".to_vec())
    });
    let stop = Stop::default();
    let api = Api {
        server: &server.base,
        headers: &[],
        stop: &stop,
    };
    assert!(matches!(household.read(api), Err(ApiError::Stopped)));
    let checked = household.check_pin(api, &pin("a", "1234"));
    assert!(matches!(checked, Err(ApiError::Stopped)));
    assert!(household.members().all.is_empty());
}

#[test]
fn an_answer_without_the_profile_is_unreadable() {
    let (made, _) = with_api(vec![(204, json!(null))], |api| {
        let body = "{}".to_owned();
        managed().create(api, &CreateArguments { body }).err()
    });
    assert!(matches!(made, Some(ApiError::Unreadable)));
}

#[test]
fn only_a_lost_proof_asks_for_the_pin_again() {
    let refusal = |status, kind: &str| {
        let problem =
            json!({ "type": format!("https://silo.example/problems/{kind}"), "status": status });
        let (error, _) = with_api(vec![(status, problem)], |api| {
            let id = "child".to_owned();
            managed().delete(api, &DeleteArguments { id })
        });
        needs_pin_again(&error.unwrap_err())
    };
    assert!(refusal(403, "profile_verification_required"));
    assert!(refusal(403, "profile_unverified"));
    assert!(!refusal(403, "forbidden"));
    assert!(!refusal(409, "profile_verification_required"));
    assert!(!needs_pin_again(&NOBODY_MANAGES));
}

// ---- The made-up profiles

/// The server must not be asked.
fn in_sample<T>(run: impl FnOnce(&Household, Api) -> T) -> T {
    let household = Household::default();
    household.become_sample();
    let (answer, requests) = with_api(Vec::new(), |api| run(&household, api));
    assert!(requests.is_empty());
    answer
}

fn names(household: &Household, api: Api) -> Vec<String> {
    let members = household.read(api).unwrap();
    members
        .all
        .iter()
        .map(|member| member.name().to_owned())
        .collect()
}

#[test]
fn a_sample_is_changed_like_a_household() {
    in_sample(|household, api| {
        assert_eq!(names(household, api), ["Alex", "Sam", "Kids"]);
        let mut form = ProfileForm::default();
        form.name.push_str(" New viewer ");
        form.set_pin("5678");
        let body = form.creation();
        let made = household.create(api, &CreateArguments { body }).unwrap();
        assert_eq!((made.name(), made.has_pin()), ("New viewer", true));
        assert!(made.picture.is_some());
        assert_eq!(household.read(api).unwrap().all.len(), 4);
        let id = made.id().unwrap().to_owned();
        let proof = household.check_pin(api, &pin(&id, "5678")).unwrap();
        assert_eq!(proof, text("fixture-proof"));

        let viewer = household.members().all[1].clone();
        let mut form = ProfileForm::of(&viewer);
        form.name = "Edited viewer".to_owned();
        form.access.set_rating(text("PG"));
        form.access.toggle_library("fixture-movies");
        let change = UpdateArguments {
            id: viewer.id().unwrap().to_owned(),
            body: form.change(None),
        };
        let saved = household.update(api, &change).unwrap();
        assert_eq!(saved.name(), "Edited viewer");
        let allowed = saved.profile.allowed_library_ids;
        assert!(allowed == Some(vec![text("fixture-movies")]));

        household.delete(api, &DeleteArguments { id }).unwrap();
        assert_eq!(names(household, api), ["Alex", "Edited viewer", "Kids"]);
    });
    // Another preview starts afresh.
    in_sample(|household, api| assert_eq!(names(household, api)[1], "Sam"));
}

#[test]
fn a_sample_is_managed_like_a_household() {
    in_sample(|household, api| {
        let delete = |id: &str| household.delete(api, &DeleteArguments { id: id.to_owned() });
        assert!(delete("fixture-primary").is_err());
        household.end_managing();
        assert!(delete("fixture-viewer").is_err());
        // A second page of the same preview changes nothing.
        household.become_sample();
        assert!(!household.is_managed());
        let check = |digits| household.check_pin(api, &pin("fixture-primary", digits));
        assert_eq!(check("0000").unwrap(), None);
        let proof = check("1234").unwrap();
        let members = household.members();
        assert!(household.manage(members.primary().unwrap(), proof));
        delete("fixture-viewer").unwrap();
        assert_eq!(names(household, api), ["Alex", "Kids"]);
    });
}

#[test]
fn a_samples_pin_can_be_removed() {
    in_sample(|household, api| {
        let primary = household.members().all[0].clone();
        let mut form = ProfileForm::of(&primary);
        form.remove_pin();
        let id = "fixture-primary".to_owned();
        let body = form.change(None);
        let saved = household
            .update(api, &UpdateArguments { id, body })
            .unwrap();
        assert!(!saved.has_pin());
        let check = household.check_pin(api, &pin("fixture-primary", "1234"));
        assert_eq!(check.unwrap(), None);
    });
}

#[test]
fn a_samples_libraries_are_those_a_tv_shows() {
    let libraries = in_sample(|household, api| household.libraries(api).unwrap());
    let shown: Vec<_> = libraries.shown.iter().map(|one| one.1.as_str()).collect();
    assert_eq!(shown, ["Movies", "TV Shows"]);
    assert_eq!(libraries.assignable.len(), 3);
}
