//! The username and the password, beside a code that stays live.

use ui::icon::Icon;
use ui::signin_content::{Gap, Width};
use ui::text_entry::Scope;

use super::*;

const LOGIN: &str = "/api/v2/auth/login";
const CANCEL: &str = "/api/v2/auth/device/cancel";
const WRONG: &str = "Incorrect username or password.";

fn refused(status: u16, problem: &str) -> (u16, Value) {
    let kind = format!("https://silo.example/problems/{problem}");
    (status, json!({ "type": kind, "status": status }))
}

fn without_codes() -> Silo {
    Silo {
        capability: (200, json!({ "state": "disabled" })),
        ..Silo::default()
    }
}

/// The password was sent, and the server hasn't answered.
fn sent() -> Visit {
    let mut visit = password_form(Silo::default());
    visit.fill_in_login();
    visit.is_slow = true;
    visit.press("Sign in");
    visit
}

// ---- The form

#[test]
fn it_stands_beside_the_code() {
    let mut visit = login();
    let code = visit.code().clone();
    visit.press(PASSWORD_BUTTON);
    assert_eq!(
        visit.lines()[1..],
        [
            "Sign in to Cinema",
            "Enter your username and password, or scan the code with your phone.",
            "[Username or email]",
            "[Password] (Show password)",
            "Sign in (dimmed) | Change server",
        ]
    );
    assert_eq!(*visit.code(), code);
    assert_eq!(visit.waits.len(), 1);
    let [.., username, password, buttons] = &visit.screen.content().items[..] else {
        panic!("{:?}", visit.lines());
    };
    assert_eq!((username.gap, username.entry), (Gap::L, None));
    assert_eq!((password.gap, password.entry), (Gap::S, Some(0)));
    assert_eq!((buttons.gap, buttons.entry), (Gap::L, Some(0)));
    let is_narrower = matches!(
        password.item,
        Item::Field {
            width: Width::Password,
            ..
        }
    );
    assert!(is_narrower);

    let [(username, _), (password, _)] = &visit.fields[..] else {
        panic!("{:?}", visit.fields);
    };
    assert_eq!(username.icon, Some(Icon::User));
    assert_eq!(password.icon, Some(Icon::Lock));
    assert!(!username.spec.password && password.spec.password && !password.spec.revealed);
    // The keyboard doesn't begin a username with a capital, as it does a person's name.
    assert_eq!(username.spec.scope, Scope::UserName);
    assert_eq!(password.spec.scope, Scope::Password);
    // Whoever signs in again is known, and focus is on the first field without the keyboard.
    assert_eq!(visit.field_text("username"), "robin");
    assert_eq!(visit.typing.as_deref(), Some("username"));
    assert!(!visit.is_keyboard_up);
}

#[test]
fn a_new_code_leaves_what_is_typed() {
    let mut visit = password_form(Silo::default());
    visit.fill_in_login();
    visit.library().poll.1 = json!({ "status": "denied" });
    visit.time_up();
    // The viewer may be typing: focus stays.
    assert_eq!(visit.screen.focused(), "Password");
    assert!(visit.has_line("Show a new code | Sign in | Change server"));
    // A move into the row still lands on Sign in.
    let content = visit.screen.content();
    assert_eq!(content.items.last().unwrap().entry, Some(1));

    visit.press("Show a new code");
    assert!(visit.has_line("Sign in | Change server"));
    assert_eq!(visit.screen.focused(), "Sign in");
    assert_eq!(visit.field_text("username"), "fox");
    assert_eq!(visit.field_text("password"), "pw-secret");
    assert_eq!(visit.code().status, "Waiting for approval");
}

#[test]
fn a_password_can_be_shown() {
    let mut visit = password_form(Silo::default());
    visit.fill("Password", "pw");
    visit.press("Show password");
    assert!(visit.has_line("[Password] (Hide password)"));
    assert_eq!(visit.screen.focused(), "Hide password");
    assert!(visit.fields[1].0.spec.revealed);
    assert_eq!(visit.field_text("password"), "pw");
    visit.press("Hide password");
    assert!(!visit.fields[1].0.spec.revealed);
    // It is hidden again the next time.
    visit.press("Show password");
    visit.press_back();
    visit.press(PASSWORD_BUTTON);
    assert!(!visit.fields[1].0.spec.revealed);
}

#[test]
fn enter_goes_on_to_the_password_and_sends_it() {
    let mut visit = password_form(Silo::default());
    visit.press("Username or email");
    visit.type_in("fox");
    visit.submit();
    assert!(!visit.is_keyboard_up);
    assert_eq!(visit.typing.as_deref(), Some("password"));
    // Not before there is one.
    visit.submit();
    assert_eq!(visit.bodies_of(LOGIN), [json!(null); 0]);
    visit.type_in("pw-secret");
    visit.submit();
    let expected = json!({ "username": "fox", "password": "pw-secret" });
    assert_eq!(visit.bodies_of(LOGIN), [expected]);
}

#[test]
fn the_keyboard_that_the_controller_opened_goes_on_to_the_password() {
    for by_controller in [true, false] {
        let mut visit = password_form(Silo::default());
        visit.press("Username or email");
        visit.step(Event::Field(Notice::Keyboard {
            shown: true,
            by_controller,
        }));
        visit.type_in("fox");
        visit.submit();
        assert_eq!(visit.typing.as_deref(), Some("password"));
        assert_eq!(visit.is_keyboard_up, by_controller);
    }
    // It was closed, and Enter on a real keyboard goes on.
    let mut visit = password_form(Silo::default());
    visit.press("Username or email");
    for shown in [true, false] {
        visit.step(Event::Field(Notice::Keyboard {
            shown,
            by_controller: true,
        }));
    }
    visit.submit();
    assert!(!visit.is_keyboard_up);
}

#[test]
fn a_server_that_takes_no_passwords_closes_the_form() {
    let mut visit = before(Opens::Login, Silo::default());
    visit.is_slow = true;
    visit.library().providers.1 = json!({ "password_login": false });
    visit.open_login(false);
    // It hadn't said yet.
    visit.press(PASSWORD_BUTTON);
    visit.fill_in_login();
    visit.answer_at(1);
    assert!(!visit.has_line("[Username or email]"));
    assert!(visit.has_line("Change server"));
    assert_eq!(visit.screen.focused(), "Change server");
}

#[test]
fn a_server_without_codes_has_only_the_form() {
    let visit = sign_in(Opens::Login, without_codes());
    assert_eq!(
        visit.lines()[2],
        "This server only supports password sign-in."
    );
    assert!(visit.screen.content().code.is_none());
    assert_eq!(visit.screen.focused(), "Username or email");
    assert!(visit.waits.is_empty());
}

#[test]
fn an_account_of_a_provider_uses_the_code() {
    let items = json!([{ "id": "acme", "mode": "oauth", "display_name": "Acme" }]);
    let server = || Silo {
        providers: (200, json!({ "password_login": true, "items": items })),
        login: (401, json!({ "status": 401 })),
        ..Silo::default()
    };
    let hint = "If you sign in with Acme, use the code.";
    let mut visit = password_form(server());
    assert_eq!(visit.lines()[5], hint);
    visit.fill_in_login();
    visit.press("Sign in");
    // The error says the same.
    let error = "Incorrect username or password. If you sign in with Acme, use your phone instead.";
    assert_eq!(visit.lines()[5], error);
    assert!(!visit.has_line(hint));
    visit.press_back();
    visit.press(PASSWORD_BUTTON);
    assert!(visit.has_line(hint));

    // Without codes there is none to use.
    let mut server = server();
    server.capability = without_codes().capability;
    let visit = sign_in(Opens::Login, server);
    assert!(!visit.has_line(hint));
}

// ---- Sending it

#[test]
fn blanks_around_the_username_are_not_sent() {
    let mut visit = password_form(Silo::default());
    visit.fill("Username or email", " robin@example.org \n");
    visit.fill("Password", " pw-secret ");
    visit.press("Sign in");
    let expected = json!({ "username": "robin@example.org", "password": " pw-secret " });
    assert_eq!(visit.bodies_of(LOGIN), [expected]);
}

#[test]
fn a_blank_field_is_asked_for() {
    let mut visit = password_form(Silo::default());
    visit.fill("Username or email", " ");
    visit.press("Sign in");
    assert_eq!(visit.lines()[5], "Enter your username or email.");
    assert_eq!(visit.screen.focused(), "Username or email");
    visit.type_in("fox");
    assert!(!visit.has_line("Enter your username or email."));
    visit.press("Sign in");
    assert_eq!(visit.lines()[5], "Password is required");
    assert_eq!(visit.screen.focused(), "Password");
    assert!(visit.bodies_of(LOGIN).is_empty());
}

#[test]
fn a_login_goes_to_the_host_once() {
    let mut visit = sent();
    assert_eq!(visit.screen.focused(), "Signing in…");
    assert!(visit.has_line("Signing in… (dimmed) | Change server"));
    for (field, _) in &visit.fields {
        assert!(!field.spec.enabled && !field.spec.opens);
    }
    visit.press("Signing in…");
    assert_eq!(visit.on_their_way(), ["sign-in password"]);
    visit.answer();
    let base = visit.server.base.clone();
    let login = json!({ "address": base, "tokens": tokens(), "profile": null, "proof": null });
    assert_eq!(visit.take_login(), login);
    assert_eq!(logins(&visit), 1);

    // Nothing more is sent, and the password is gone with the form.
    visit.press("Sign in");
    assert!(visit.waiting.is_empty());
    visit.told(Told::SignInKept { is_kept: true });
    assert_eq!(visit.code().status, "Signed in as fox");
    assert_eq!(visit.field_text("password"), "");
    // The code beside it is of no use to anybody now.
    assert_eq!(visit.on_their_way(), ["sign-in withdraw"]);
}

#[test]
fn the_password_shows_nowhere_else() {
    let visit = sent();
    let shown = format!("{:?} {}", visit.asked, visit.page.describe());
    assert!(!shown.contains("pw-secret"));
    assert!(!visit.page.describe().contains("fox"));
}

#[test]
fn a_wrong_password_can_be_typed_again() {
    let mut visit = password_form(Silo::default());
    visit.library().login = (401, json!({ "status": 401 }));
    visit.fill_in_login();
    visit.press("Sign in");
    assert_eq!(visit.lines()[5], WRONG);
    assert_eq!(visit.screen.focused(), "Password");
    assert_eq!(visit.field_text("password"), "pw-secret");
    visit.type_in("other");
    assert!(!visit.has_line(WRONG));
    visit.press("Sign in");
    assert_eq!(visit.bodies_of(LOGIN).len(), 2);
}

#[test]
fn without_a_network_the_form_stays() {
    let mut visit = sent();
    visit.fail(no_network());
    assert!(visit.has_line("Network error. Check your connection."));
    assert!(visit.has_line("Sign in | Change server"));
    assert_eq!(visit.field_text("password"), "pw-secret");
}

#[test]
fn an_answer_without_a_login_fails() {
    let mut visit = password_form(Silo::default());
    visit.library().login = (200, json!({ "access_token": "at", "refresh_token": " " }));
    visit.fill_in_login();
    visit.press("Sign in");
    assert!(visit.has_line("Login failed"));
    assert_eq!(logins(&visit), 0);
}

#[test]
fn a_login_that_cant_be_kept_can_be_tried_again() {
    let mut visit = sent();
    visit.answer();
    visit.told(Told::SignInKept { is_kept: false });
    assert!(visit.has_line("Unable to save this session. Try again."));
    assert_eq!(visit.screen.focused(), "Password");
    visit.press("Sign in");
    assert_eq!(visit.on_their_way(), ["sign-in password"]);
}

#[test]
fn passwords_that_were_turned_off_lead_to_the_code() {
    let mut visit = password_form(Silo::default());
    visit.library().login = refused(403, "local_login_disabled");
    visit.fill_in_login();
    visit.press("Sign in");
    let notice = "! Password sign-in is turned off on this server. Use your phone instead.";
    assert_eq!(visit.lines()[0], notice);
    assert!(visit.fields.is_empty());
    assert!(visit.has_line("Change server"));
    assert_eq!(visit.screen.focused(), "Change server");
    assert_eq!(visit.code().status, "Waiting for approval");
}

#[test]
fn passwords_that_were_turned_off_leave_only_another_server_when_there_is_no_code() {
    let mut visit = sign_in(Opens::Login, without_codes());
    visit.library().login = refused(403, "local_login_disabled");
    visit.fill_in_login();
    visit.press("Sign in");
    assert!(
        visit.has_line("Password sign-in is turned off on this server. Use your phone instead.")
    );
    assert_eq!(visit.screen.focused(), "Change server");
    visit.press("Sign in");
    assert_eq!(visit.bodies_of(LOGIN).len(), 1);
}

#[test]
fn leaving_the_form_ends_what_was_sent() {
    let mut visit = sent();
    visit.press_back();
    assert!(visit.waiting.is_empty());
    assert_eq!(visit.screen.focused(), PASSWORD_BUTTON);
    // The code never stopped waiting.
    assert_eq!(visit.waits.len(), 1);
    visit.press(PASSWORD_BUTTON);
    assert_eq!(visit.field_text("password"), "");
    assert!(visit.fields[1].0.spec.enabled);
}

#[test]
fn a_server_that_is_left_is_signed_in_to_by_nobody() {
    let mut visit = sent();
    let call = visit.waiting.remove(0);
    visit.press("Change server");
    let answer = Ok(Answer::Password(Some(Box::default())));
    visit.step(Event::Answered { call, answer });
    assert_eq!(logins(&visit), 0);
    assert_eq!(visit.title(), "Connect to your server");
}

// ---- Both at once

/// The code is approved while the password is on its way.
fn approved_meanwhile() -> Visit {
    let mut visit = sent();
    visit.library().poll.1 = approval();
    visit.time_up();
    visit.answer_at(1);
    assert_eq!(logins(&visit), 0);
    assert_eq!(visit.on_their_way(), ["sign-in password"]);
    visit
}

#[test]
fn an_approval_waits_for_a_password_and_stands_if_that_fails() {
    let mut visit = approved_meanwhile();
    visit.library().login = (401, json!({ "status": 401 }));
    visit.answer();
    assert_eq!(visit.take_login()["profile"], "p7");

    let mut visit = approved_meanwhile();
    visit.press_back();
    assert_eq!(logins(&visit), 1);
}

#[test]
fn an_approval_is_not_needed_after_a_password() {
    let mut visit = approved_meanwhile();
    visit.answer();
    assert_eq!(logins(&visit), 1);
    assert_eq!(visit.take_login()["profile"], json!(null));
    visit.is_slow = false;
    visit.told(Told::SignInKept { is_kept: true });
    assert_eq!(logins(&visit), 1);
    assert_eq!(visit.bodies_of(CANCEL).len(), 1);
}

#[test]
fn a_new_code_waits_until_the_password_is_answered() {
    let mut visit = password_form(Silo::default());
    visit.library().poll.1 = json!({ "status": "canceled" });
    visit.time_up();
    visit.fill_in_login();
    visit.is_slow = true;
    visit.press("Sign in");
    assert!(visit.has_line("Show a new code (dimmed) | Signing in… (dimmed) | Change server"));
    visit.press("Show a new code");
    assert_eq!(visit.on_their_way(), ["sign-in password"]);
}
