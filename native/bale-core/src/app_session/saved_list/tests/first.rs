//! The first read: what older versions left, and what no version may ever lose.

use super::*;

/// The list with one account for each server, as .NET wrote it.
fn older_list(servers: &[Value], active: &str) -> Older {
    let list = json!({
        "Entries": servers,
        "ActiveServerId": rules::id_for(active),
        "ApprovedHttpOrigins": ["digest"],
    });
    Older {
        servers: Some(list.to_string()),
        ..Older::default()
    }
}

#[test]
fn the_one_session_becomes_an_account_with_its_exact_vault_key() {
    let old_key = "https://EXAMPLE.com:443/silo";
    let before = Older {
        session: Some(LegacySession {
            server_url: text(old_key),
            server_name: text("Example"),
            profile_id: text("profile"),
            profile_name: text("Viewer"),
            profile_avatar: text("https://example.com/avatar.png"),
            account_name: text("viewer"),
            access_token_expires: Some(1_798_329_600),
        }),
        ..Older::default()
    };
    let paper = Paper::default();
    let list = paper.open_after(&before).unwrap();
    let (server, account) = (server_of(&list), account_of(&list));
    assert_eq!(server.url, "https://example.com/silo");
    assert_eq!(display_name(&server), "Example");
    assert_eq!(account.credential_key, old_key);
    assert!(account.adopts_legacy_data);
    assert_eq!(account.server_scope(), server.id);
    assert_eq!(account.profile_id.as_deref(), Some("profile"));
    assert_eq!(account.profile_name.as_deref(), Some("Viewer"));
    let avatar = account.profile_avatar.as_deref();
    assert_eq!(avatar, Some("https://example.com/avatar.png"));
    assert_eq!(account.username.as_deref(), Some("viewer"));
    let ends = account.access_token_expires_at.as_deref();
    assert_eq!(ends, Some("2026-12-27T00:00:00+00:00"));

    // The next start reads the same from the file, and nothing older any more.
    let again = paper
        .open_after(&Older::session("https://other.example.com"))
        .unwrap();
    assert_eq!(again.state(), list.state());
    assert_eq!(paper.writes(), 1);
}

#[test]
fn a_list_with_one_account_for_each_server_keeps_every_vault_key_and_the_selection() {
    let url = |name: &str| format!("https://{name}.example.com");
    let (first, second, signed_out) = (url("first"), url("second"), url("third"));
    let servers = [
        json!({ "Id": rules::id_for(&first), "Url": first, "CredentialKey": "https://FIRST.example.com/", "FetchedName": "Home",
            "ProfileId": "default", "AccountName": "alex", "LastUsedAtEpochMs": 10 }),
        json!({ "Id": rules::id_for(&second), "Url": second, "CredentialKey": second, "ProfileId": "default",
            "AccountName": "sam", "LastUsedAtEpochMs": 20, "VerifiedServerId": "srv-2",
            "AccessTokenExpiresAt": "2026-12-27T00:00:00.1234567+00:00" }),
        json!({ "Id": rules::id_for(&signed_out), "Url": signed_out, "CredentialKey": signed_out, "LastUsedAtEpochMs": 5 }),
    ];
    let before = Older {
        signed_out: vec![signed_out.clone()],
        // The list counts, not what is older still.
        session: Older::session("https://ignored.example.com").session,
        ..older_list(&servers, &second)
    };
    let paper = Paper::default();
    let list = paper.open_after(&before).unwrap();
    let state = list.state();
    assert_eq!((state.entries.len(), state.accounts.len()), (3, 2));
    assert_eq!(state.approved_http_origins, ["digest"]);
    let account = account_of(&list);
    assert_eq!(account.username.as_deref(), Some("sam"));
    assert_eq!(account.credential_key, second);
    assert_eq!(
        server_of(&list).verified_server_id.as_deref(),
        Some("srv-2")
    );
    assert!(server_of(&list).user_override_name.is_none());
    let of_first = rules::accounts_on(&state, &rules::id_for(&first));
    assert_eq!(of_first[0].credential_key, "https://FIRST.example.com/");
    assert!(
        state
            .accounts
            .iter()
            .all(|account| account.adopts_legacy_data)
    );
    assert_ne!(state.accounts[0].id, state.accounts[1].id);
    // Nobody can sign in with it any more: the next account there takes over what is stored for it.
    let unclaimed = state.entries.iter().find(|server| server.url == signed_out);
    assert!(unclaimed.unwrap().legacy_data_unclaimed);

    // It goes at the start, but the active one never does.
    assert_eq!(list.remove_accountless_servers(), Ok(1));
    assert_eq!(list.remove_accountless_servers(), Ok(0));
    let state = list.state();
    let urls: Vec<_> = state.entries.iter().map(|server| &server.url).collect();
    assert_eq!(urls, [&first, &second]);
}

#[test]
fn an_older_list_that_cant_be_read_is_not_taken_for_an_empty_one() {
    let wrong_moment = json!({ "Id": rules::id_for("https://example.com"), "Url": "https://example.com",
        "CredentialKey": "https://example.com", "AccessTokenExpiresAt": "soon" });
    let unreadable = [
        Older {
            servers: text("{"),
            ..Older::default()
        },
        older_list(&[wrong_moment], "https://example.com"),
    ];
    for before in unreadable {
        let paper = Paper::default();
        let opened = paper.open_after(&before);
        assert_eq!(opened.err(), Some(ListError::Unreadable));
        assert_eq!(paper.writes(), 0);
        assert!(paper.text().is_empty());
    }
}

#[test]
fn a_new_device_has_an_empty_list_that_is_written_at_once() {
    let paper = Paper::default();
    let list = paper.open().unwrap();
    assert_eq!(*list.state(), SavedServerState::default());
    let written: Value = serde_json::from_str(&paper.text()).unwrap();
    let empty = json!({ "Entries": [], "Accounts": [], "ActiveServerId": null, "ActiveAccountId": null,
        "ApprovedHttpOrigins": [] });
    assert_eq!(written, empty);
}

#[test]
fn a_file_that_cant_be_opened_is_left_alone() {
    struct Shut;
    impl Place for Shut {
        fn read(&self) -> io::Result<Option<String>> {
            Err(io::ErrorKind::PermissionDenied.into())
        }
        fn write(&self, _: &str) -> io::Result<()> {
            panic!("nothing may be written over it")
        }
    }
    let opened = SavedList::open(Box::new(Shut), &Older::session("https://example.com"));
    assert_eq!(opened.err(), Some(ListError::Unreadable));
}

#[test]
fn the_file_has_the_names_and_types_that_dotnet_wrote() {
    let id = rules::id_for("https://example.com");
    let stored = json!({
        "Entries": [{ "Id": id, "Url": "https://example.com", "FetchedName": "Home", "LastUsedAtEpochMs": 7,
            "VerifiedServerId": "srv", "LegacyDataUnclaimed": false, "UserOverrideName": null }],
        "Accounts": [{ "Id": "a", "ServerId": id, "CredentialKey": "key", "ServerUserId": "1", "Username": "Zoë + co",
            "ProfileId": "p", "ProfileName": "P", "ProfileAvatar": null,
            "AccessTokenExpiresAt": "2026-12-27T00:00:00.1234567+00:00", "ProfileCount": 2, "AddedAtEpochMs": 5,
            "LastUsedAtEpochMs": 6, "NeedsSignIn": false, "AdoptsLegacyData": true }],
        "ActiveServerId": id, "ActiveAccountId": "a", "ApprovedHttpOrigins": ["digest"],
    });
    let paper = Paper::holding(stored.to_string());
    let list = paper.open().unwrap();
    assert_eq!(account_of(&list).username.as_deref(), Some("Zoë + co"));
    assert_eq!(paper.writes(), 0);
    list.approve_http("http://example.com").unwrap();
    let mut written: Value = serde_json::from_str(&paper.text()).unwrap();
    written["ApprovedHttpOrigins"] = json!(["digest"]);
    assert_eq!(written, stored);
}

#[test]
fn names_from_before_and_lists_without_them_are_kept() {
    let id = rules::id_for("https://example.com");
    let list_with = |server: Value| {
        Paper::holding(
            json!({ "Entries": [server], "Accounts": [], "ActiveServerId": id, "ActiveAccountId": null,
                "ApprovedHttpOrigins": [] })
            .to_string(),
        )
    };
    // A name that the viewer once gave wins over the server's own.
    let paper = list_with(
        json!({ "Id": id, "Url": "https://example.com", "FetchedName": "Home",
        "UserOverrideName": "Custom label" }),
    );
    let list = paper.open().unwrap();
    list.learn_name("https://example.com", "Rebranded").unwrap();
    assert_eq!(server_of(&list).fetched_name.as_deref(), Some("Rebranded"));
    let new_name = text("New branding");
    (list.add_and_activate("https://example.com", new_name, None)).unwrap();
    let again = paper.open().unwrap();
    assert_eq!(display_name(&server_of(&again)), "Custom label");

    let paper = list_with(
        json!({ "Id": id, "Url": "https://example.com", "FetchedName": "Home",
        "LastUsedAtEpochMs": 1, "VerifiedServerId": null, "LegacyDataUnclaimed": false }),
    );
    let server = server_of(&paper.open().unwrap());
    assert!(server.user_override_name.is_none());
    assert_eq!(display_name(&server), "Home");
}

#[test]
fn a_list_that_contradicts_itself_is_never_written_over() {
    let paper = Paper::default();
    let list = paper
        .open_after(&Older::session("https://example.com"))
        .unwrap();
    (list.add_and_activate("https://second.example.com", None, None)).unwrap();
    list.adopt_sign_in(text("2"), text("sam")).unwrap();
    let good: Value = serde_json::from_str(&paper.text()).unwrap();
    type Break = fn(&mut Value);
    let broken: [(&str, Break); 13] = [
        ("id", |l| l["Entries"][0]["Id"] = json!("wrong")),
        ("url", |l| {
            l["Entries"][0]["Url"] = json!("https://EXAMPLE.com:443/")
        }),
        ("no such active server", |l| {
            l["ActiveServerId"] = json!("missing")
        }),
        ("no active server", |l| l["ActiveServerId"] = Value::Null),
        ("nothing but an active server", |l| {
            l["Entries"] = json!([]);
            l["Accounts"] = json!([]);
        }),
        ("an account without a server", |l| {
            l["Accounts"][0]["ServerId"] = json!("missing")
        }),
        ("two accounts with one key", |l| {
            l["Accounts"][1]["CredentialKey"] = l["Accounts"][0]["CredentialKey"].clone()
        }),
        ("an open account of another server", |l| {
            l["ActiveAccountId"] = l["Accounts"][0]["Id"].clone()
        }),
        ("no accounts", |l| {
            l.as_object_mut().unwrap().remove("Accounts");
        }),
        ("a moment that is none", |l| {
            l["Accounts"][0]["AccessTokenExpiresAt"] = json!("soon")
        }),
        ("a number that is text", |l| {
            l["Entries"][0]["LastUsedAtEpochMs"] = json!("7")
        }),
        ("names without capitals", |l| {
            l["entries"] = l["Entries"].take();
            l.as_object_mut().unwrap().remove("Entries");
        }),
        ("nothing", |l| *l = Value::Null),
    ];
    for (what, make) in broken {
        let mut text = good.clone();
        make(&mut text);
        let paper = Paper::holding(text.to_string());
        let opened = paper.open_after(&Older::session("https://example.com"));
        assert_eq!(opened.err(), Some(ListError::Unreadable), "{what}");
        assert_eq!(paper.text(), text.to_string(), "{what}");
        assert_eq!(paper.writes(), 0, "{what}");
    }
    let paper = Paper::holding("{");
    assert_eq!(paper.open().err(), Some(ListError::Unreadable));
    assert_eq!(paper.text(), "{");
}
