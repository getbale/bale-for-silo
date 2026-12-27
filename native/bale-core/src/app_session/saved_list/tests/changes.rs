//! Every change of the list: what it makes of it, and that it counts only once it is written.

use super::*;

const HOME: &str = "https://example.com";
const SECOND: &str = "https://second.example.com";

/// Signs in as somebody new on the server that is active.
fn add_account(list: &SavedList, id: &str, name: &str) -> SavedAccount {
    list.activate_account(&server_of(list).id, None).unwrap();
    list.adopt_sign_in(text(id), text(name)).unwrap()
}

#[test]
fn a_change_counts_once_it_is_written() {
    let paper = Paper::default();
    let list = paper.open_after(&Older::session(HOME)).unwrap();
    let (state, version, before) = (list.state(), list.version(), paper.text());
    paper.is_full.store(true, Ordering::SeqCst);
    let id = &state.entries[0].id;
    assert_eq!(list.remove_server(id).err(), Some(ListError::NotWritten));
    let adopted = list.adopt_sign_in(text("1"), text("alex"));
    assert_eq!(adopted.err(), Some(ListError::NotWritten));
    assert_eq!(list.state(), state);
    assert_eq!(list.version(), version);
    assert_eq!(paper.text(), before);
    paper.is_full.store(false, Ordering::SeqCst);
    list.remove_server(id).unwrap();
    assert_eq!(list.version(), version + 1);
    assert!(list.state().entries.is_empty());
}

#[test]
fn a_sign_in_adds_an_account_or_refreshes_the_one_it_is() {
    let paper = Paper::default();
    let (list, time) = paper.open_with_clock();
    (list.add_and_activate(HOME, text("Home"), None)).unwrap();
    assert!(open_account(&list.state()).is_none());
    let alex = list.adopt_sign_in(text("u-alex"), text("alex")).unwrap();
    assert!(!alex.adopts_legacy_data);
    assert_eq!(
        alex.server_scope(),
        format!("{}.{}", alex.server_id, alex.id)
    );
    let pick = |account: &mut SavedAccount| account.profile_id = text("default");
    assert_eq!(list.update_account(&alex.id, pick), Ok(true));
    assert_eq!(list.record_profile_count(&alex.id, 2), Ok(true));

    time.store(2000, Ordering::SeqCst);
    let sam = add_account(&list, "u-sam", "sam");
    assert_ne!(alex.id, sam.id);
    assert_ne!(alex.credential_key, sam.credential_key);
    assert!(sam.profile_id.is_none());
    let both = [alex.id.clone(), sam.id.clone()];
    assert_eq!(accounts_on(&list, &alex.server_id), both);

    // Somebody who is saved keeps the profile and the vault key.
    let again = add_account(&list, "u-alex", "Alex");
    assert_eq!(again.id, alex.id);
    assert_eq!(again.credential_key, alex.credential_key);
    assert_eq!(again.profile_id.as_deref(), Some("default"));
    assert_eq!(list.state().accounts.len(), 2);

    // The open account signs in again, and the server doesn't say who that was.
    list.mark_needs_sign_in(&again.id).unwrap();
    assert!(account_of(&list).needs_sign_in);
    let refreshed = list.adopt_sign_in(None, None).unwrap();
    assert_eq!(refreshed.id, alex.id);
    assert!(!refreshed.needs_sign_in);

    // It says that it was somebody else.
    list.mark_needs_sign_in(&alex.id).unwrap();
    let robin = list.adopt_sign_in(text("u-robin"), text("robin")).unwrap();
    assert_ne!(robin.id, alex.id);
    let state = paper.open().unwrap().state();
    let saved = state.accounts.iter().find(|a| a.id == alex.id).unwrap();
    assert!(saved.needs_sign_in);
    assert_eq!(state.accounts.len(), 3);
}

#[test]
fn every_server_keeps_its_account_and_every_account_its_profile() {
    let paper = Paper::default();
    let (list, time) = paper.open_with_clock();
    let pick = |id: &str| {
        let id = text(id);
        move |account: &mut SavedAccount| account.profile_id = id
    };
    (list.add_and_activate(HOME, text("First"), None)).unwrap();
    let first = list.adopt_sign_in(text("1"), text("one")).unwrap();
    list.update_account(&first.id, pick("first")).unwrap();
    time.store(2000, Ordering::SeqCst);
    (list.add_and_activate(SECOND, text("Second"), None)).unwrap();
    assert!(open_account(&list.state()).is_none());
    let second = list.adopt_sign_in(text("1"), text("two")).unwrap();
    list.update_account(&second.id, pick("second")).unwrap();
    assert!(second.credential_key.starts_with(&format!("{SECOND}#")));

    // The same server, written another way. Nothing new is said, so its name stays.
    time.store(3000, Ordering::SeqCst);
    (list.add_and_activate("https://example.com/", None, None)).unwrap();
    assert_eq!(list.state().entries.len(), 2);
    assert_eq!(account_of(&list).profile_id.as_deref(), Some("first"));
    assert_eq!(server_of(&list).fetched_name.as_deref(), Some("First"));
    time.store(4000, Ordering::SeqCst);
    let open = Some(second.id.clone());
    list.activate_account(&second.server_id, open).unwrap();
    let again = paper.open().unwrap();
    assert_eq!(account_of(&again).profile_id.as_deref(), Some("second"));
    // The active one comes first.
    let shown = rules::groups(&again.state());
    assert_eq!(shown[0].server.id, second.server_id);
    assert_eq!(rules::sorted(&again.state())[0].id, second.server_id);
}

#[test]
fn an_update_never_changes_whose_the_account_is() {
    let list = Paper::default().open().unwrap();
    list.add_and_activate(HOME, None, None).unwrap();
    let account = list.adopt_sign_in(text("1"), text("alex")).unwrap();
    let steal = |account: &mut SavedAccount| {
        account.id = "other".into();
        account.server_id = "x".into();
        account.credential_key = "stolen".into();
        account.adopts_legacy_data = true;
        account.username = text("renamed");
    };
    assert_eq!(list.update_account(&account.id, steal), Ok(true));
    let renamed = SavedAccount {
        username: text("renamed"),
        ..account
    };
    assert_eq!(account_of(&list), renamed);
    let version = list.version();
    assert_eq!(list.update_account("missing", |_| {}), Ok(false));
    assert_eq!(list.version(), version);
}

#[test]
fn only_the_active_servers_own_name_is_learnt() {
    let list = Paper::default().open().unwrap();
    list.add_and_activate(HOME, None, None).unwrap();
    let version = list.version();
    list.learn_name(SECOND, "Second").unwrap();
    assert_eq!(list.version(), version);
    list.learn_name(HOME, "Home").unwrap();
    let server = server_of(&list);
    assert_eq!(server.fetched_name.as_deref(), Some("Home"));
    assert_eq!(server.url, HOME);
}

#[test]
fn signing_out_of_one_account_leaves_the_others() {
    let list = Paper::default().open().unwrap();
    list.add_and_activate(HOME, None, None).unwrap();
    let alex = list.adopt_sign_in(text("1"), text("alex")).unwrap();
    let sam = add_account(&list, "2", "sam");
    assert_eq!(list.remove_account(&sam.id, false), Ok(vec![sam]));
    assert!(open_account(&list.state()).is_none());
    assert_eq!(server_of(&list).id, alex.server_id);
    assert_eq!(accounts_on(&list, &alex.server_id), [alex.id.as_str()]);
    // Another account still has a session: the viewer chooses, and doesn't sign in.
    assert_eq!(list.route(false, |_| true), AccountRoute::ChangeAccount);
    assert_eq!(list.route(false, |_| false), AccountRoute::SignIn);

    // Of one that isn't open.
    let robin = add_account(&list, "3", "robin");
    list.remove_account(&alex.id, false).unwrap();
    assert_eq!(account_of(&list).id, robin.id);
    let gone = list.remove_account(&alex.id, false);
    let refused = ListError::Refused("Saved account was not found.");
    assert_eq!(gone, Err(refused));

    // The last one takes the server with it, when the viewer wants that.
    assert_eq!(list.remove_account(&robin.id, true), Ok(vec![robin]));
    assert!(list.state().entries.is_empty());
    assert_eq!(list.route(false, |_| true), AccountRoute::ServerEntry);
}

#[test]
fn a_server_that_goes_leaves_the_one_used_last_and_an_empty_list_stays_empty() {
    let paper = Paper::default();
    let (list, time) = paper.open_with_clock();
    list.add_and_activate(HOME, None, None).unwrap();
    let alex = list.adopt_sign_in(text("1"), text("alex")).unwrap();
    add_account(&list, "2", "sam");
    time.store(2000, Ordering::SeqCst);
    let open = Some(alex.id.clone());
    list.activate_account(&alex.server_id, open).unwrap();
    time.store(3000, Ordering::SeqCst);
    list.add_and_activate(SECOND, None, None).unwrap();
    let second = list.adopt_sign_in(text("1"), text("alex")).unwrap();
    assert_eq!(list.remove_server(&second.server_id).unwrap().len(), 1);
    assert_eq!(account_of(&list).id, alex.id);
    assert_eq!(list.remove_server(&alex.server_id).unwrap().len(), 2);
    assert_eq!(*list.state(), SavedServerState::default());
    // What older versions kept never comes back.
    let again = paper.open_after(&Older::session(HOME)).unwrap();
    assert!(again.state().entries.is_empty());
}

#[test]
fn a_viewer_who_is_asked_every_time_chooses_the_account_when_there_are_several() {
    let list = Paper::default().open().unwrap();
    assert_eq!(list.route(true, |_| true), AccountRoute::ServerEntry);
    list.add_and_activate(HOME, None, None).unwrap();
    assert_eq!(list.route(true, |_| true), AccountRoute::SignIn);
    let alex = list.adopt_sign_in(text("1"), text("alex")).unwrap();
    assert_eq!(list.route(true, |_| true), AccountRoute::Restore);
    list.add_and_activate(SECOND, None, None).unwrap();
    let other = list.adopt_sign_in(text("1"), text("alex")).unwrap();
    assert_eq!(list.route(true, |_| true), AccountRoute::ChangeAccount);
    assert_eq!(list.route(false, |_| true), AccountRoute::Restore);
    // One that has to sign in again still counts, but the other is offered while it has a session.
    list.mark_needs_sign_in(&other.id).unwrap();
    assert_eq!(list.route(false, |_| true), AccountRoute::ChangeAccount);
    let not_alex = |account: &SavedAccount| account.id != alex.id;
    assert_eq!(list.route(false, not_alex), AccountRoute::SignIn);
}

#[test]
fn the_first_account_on_a_server_from_before_takes_over_what_is_stored_for_it() {
    let before = Older {
        signed_out: vec![HOME.into()],
        ..Older::session(HOME)
    };
    let list = Paper::default().open_after(&before).unwrap();
    assert!(list.state().accounts.is_empty());
    assert!(server_of(&list).legacy_data_unclaimed);
    let first = list.adopt_sign_in(text("1"), text("alex")).unwrap();
    assert!(first.adopts_legacy_data);
    assert!(!server_of(&list).legacy_data_unclaimed);
    assert!(!add_account(&list, "2", "sam").adopts_legacy_data);
}

#[test]
fn consent_for_http_is_kept_as_a_digest_of_the_exact_origin() {
    let paper = Paper::default();
    let list = paper.open().unwrap();
    list.approve_http("http://example.com/silo/").unwrap();
    let list = paper.open().unwrap();
    assert!(!list.requires_http_approval("http://example.com/other"));
    assert!(!list.requires_http_approval("https://example.com"));
    assert!(list.requires_http_approval("http://example.com:8090"));
    assert!(list.requires_http_approval("http://other.example.com"));
    assert!(!paper.text().contains("example.com"));
    assert!(list.approve_http("https://example.com").is_err());
}

#[test]
fn an_old_session_over_http_stays_saved_while_consent_is_still_asked_for() {
    let address = "http://192.0.2.10:8090";
    let list = Paper::default()
        .open_after(&Older::session(address))
        .unwrap();
    assert!(list.requires_http_approval(address));
    let account = account_of(&list);
    assert_eq!(account.credential_key, address);
    list.approve_http(address).unwrap();
    assert!(!list.requires_http_approval(address));
    assert_eq!(account_of(&list), account);
}

#[test]
fn a_number_of_profiles_is_written_only_when_it_is_news() {
    let paper = Paper::default();
    let list = paper.open().unwrap();
    list.add_and_activate(HOME, None, None).unwrap();
    let account = list.adopt_sign_in(text("1"), text("alex")).unwrap();
    list.activate_account(&account.server_id, None).unwrap();
    let before = paper.text();
    assert_eq!(list.record_profile_count("missing", 2), Ok(false));
    assert_eq!(paper.text(), before);
    assert_eq!(list.record_profile_count(&account.id, 2), Ok(true));
    assert_eq!(list.record_profile_count(&account.id, 2), Ok(false));
    let saved = paper.open().unwrap().state().accounts[0].profile_count;
    assert_eq!(saved, Some(2));
    // It never opens the account.
    assert!(open_account(&list.state()).is_none());
}
