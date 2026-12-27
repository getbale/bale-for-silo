//! The page on its host's servers and accounts.

use bale_core::saved_servers::{SavedAccount, SavedServer};
use bale_core::test_http::Reply;
use serde_json::json;
use ui::settings::Move;

use super::*;
use crate::host::Button;
use crate::test_visit::settings::SettingsScreen;
use crate::test_visit::{self, attach};

type Visit = test_visit::Visit<AccountsPage, SettingsScreen, NoServer>;

struct NoServer;

impl test_visit::Library for NoServer {
    fn answer(&self, target: &str, _: &[u8]) -> Reply {
        panic!("the page asks no server: {target}");
    }
}

fn server(id: &str, name: Option<&str>) -> SavedServer {
    serde_json::from_value(
        json!({ "id": id, "url": format!("https://{id}.example"), "fetched_name": name }),
    )
    .unwrap()
}

/// `added`: accounts are in the order they were added in.
fn account(id: &str, server: &str, added: i64) -> SavedAccount {
    serde_json::from_value(
        json!({ "id": id, "server_id": server, "credential_key": "key",
        "username": id, "added_at_epoch_ms": added }),
    )
    .unwrap()
}

/// Two servers: the open one with an account that is open and one whose login is over, and one with a single account.
fn household() -> SavedServerState {
    let mut sam = account("sam", "first", 1);
    sam.profile_count = Some(1234);
    let mut robin = account("robin", "first", 2);
    robin.needs_sign_in = true;
    let mut alex = account("alex", "second", 1);
    alex.profile_count = Some(1);
    SavedServerState {
        entries: vec![server("second", None), server("first", Some("Straße"))],
        accounts: vec![alex, robin, sam],
        active_server_id: Some("first".to_owned()),
        active_account_id: Some("sam".to_owned()),
        approved_http_origins: Vec::new(),
    }
}

fn with(saved: &SavedServerState) -> Attach {
    let mut attach = attach();
    attach.saved = Some(saved.clone());
    attach
}

fn enter_with(saved: &SavedServerState) -> Visit {
    let mut visit = Visit::of(AccountsPage::default(), NoServer);
    visit.enter_as(with(saved));
    visit
}

fn enter() -> Visit {
    enter_with(&household())
}

impl Visit {
    fn select_row(&mut self, row: &str) {
        self.select(TITLE, row);
    }

    fn changed(&mut self, saved: &SavedServerState) {
        self.told(Told::Saved(Box::new(saved.clone())));
    }

    fn is_done(&mut self, is_done: bool) {
        self.told(Told::AccountsChanged { is_done });
    }

    fn last(&self) -> &Request {
        self.asked.last().unwrap()
    }

    /// The texts under the rows: one for each when they say what they do, a single one after an error.
    fn descriptions(&self) -> Vec<&str> {
        let rows = self.screen.rows(TITLE).into_iter();
        let mut texts: Vec<&str> = rows.map(|row| row.description.as_str()).collect();
        texts.dedup();
        texts
    }

    fn focused(&self) -> &str {
        let (_, row) = self.screen.place();
        &self.screen.rows(TITLE)[row.unwrap()].label
    }
}

fn without(mut saved: SavedServerState, account: &str) -> SavedServerState {
    saved.accounts.retain(|saved| saved.id != account);
    saved
}

const ACCOUNT: &str = "Sign out of this account. It and its settings leave this Xbox; signing out of a server's only account removes the server too.";
const SIGN_OUT_FAILED: &str = "Silo couldn't sign out of that account. Please try again.";

// ---- What it shows

#[test]
fn every_server_has_its_accounts_and_what_can_be_done_with_it() {
    let visit = enter();
    let title = Request::Page {
        title: "Accounts".to_owned(),
    };
    assert_eq!(visit.asked, [title]);
    let content = &visit.screen.content;
    assert!(content.single && !content.accounts);
    assert_eq!(content.title, "Accounts");
    assert_eq!(
        visit.screen.lines("Accounts"),
        [
            "# STRAßE",
            "sam: 1,234 profiles ›",
            "robin: Sign in again ›",
            "Add an account on Straße:  ›",
            "Remove server:  !",
            "# SECOND.EXAMPLE",
            "alex: 1 profile ›",
            "Add an account on second.example:  ›",
            "Remove server:  !",
            "Add a server:  ›",
        ]
    );
    let add = "Sign in to another account on this server.";
    let remove = "Remove this server from this Xbox and sign out of its accounts.";
    assert_eq!(
        visit.descriptions(),
        [
            ACCOUNT,
            add,
            remove,
            ACCOUNT,
            add,
            remove,
            "Connect this Xbox to another Silo server.",
        ]
    );
}

#[test]
fn an_account_says_what_is_known_of_its_profiles() {
    let value = |count: Option<i32>, is_over: bool| {
        let mut saved = household();
        saved.accounts[0].profile_count = count;
        saved.accounts[0].needs_sign_in = is_over;
        let visit = enter_with(&saved);
        visit.screen.row(TITLE, "alex").value.clone()
    };
    assert_eq!(value(None, false), "");
    assert_eq!(value(Some(0), false), "0 profiles");
    assert_eq!(value(Some(1), false), "1 profile");
    assert_eq!(value(Some(2), false), "2 profiles");
    assert_eq!(value(Some(2), true), "Sign in again");
}

#[test]
fn an_account_without_a_name_is_called_account() {
    let mut saved = household();
    saved.accounts[0].username = Some("  ".to_owned());
    let mut visit = enter_with(&saved);
    visit.select_row("Account");
    let Request::Question { title, .. } = visit.last() else {
        panic!("{:?}", visit.asked);
    };
    assert_eq!(title, "Sign out of Account?");
}

// ---- Focus

#[test]
fn focus_starts_on_the_first_account_whichever_server_has_one() {
    let mut saved = household();
    assert_eq!(enter().on(), "sam, 1,234 profiles");
    saved.accounts.retain(|account| account.id == "alex");
    assert_eq!(enter_with(&saved).on(), "alex, 1 profile");
    saved.accounts.clear();
    assert_eq!(enter_with(&saved).on(), "Add an account on Straße");
    saved.entries.clear();
    assert_eq!(enter_with(&saved).on(), "Add a server");
}

#[test]
fn up_leaves_from_the_first_row_and_left_and_right_do_nothing() {
    let mut visit = enter();
    assert_eq!(visit.key(Action::Left), Move::Nothing);
    assert_eq!(visit.key(Action::Right), Move::Nothing);
    assert_eq!(visit.key(Action::Up), Move::LeaveUp);
    assert!(!visit.go_on(Action::Up));
    visit.go_to(TITLE, "Add a server");
    assert_eq!(visit.key(Action::Down), Move::Nothing);
}

#[test]
fn a_return_comes_back_to_the_row_wherever_it_is_now() {
    let mut visit = enter();
    visit.go_to(TITLE, "alex");
    visit.leave();
    let mut saved = household();
    saved.active_server_id = Some("second".to_owned());
    visit.enter_as(with(&saved));
    assert_eq!(
        (visit.focused(), visit.screen.place()),
        ("alex", (0, Some(0)))
    );
    // Its account is gone meanwhile.
    visit.leave();
    visit.enter_as(with(&without(saved, "alex")));
    assert_eq!(visit.focused(), "sam");
}

#[test]
fn a_change_behind_the_page_leaves_focus_on_its_row() {
    let mut visit = enter();
    visit.go_to(TITLE, "Add an account on second.example");
    let mut saved = household();
    saved.accounts[0].profile_count = Some(3);
    visit.changed(&saved);
    assert_eq!(visit.screen.row(TITLE, "alex").value, "3 profiles");
    assert_eq!(visit.focused(), "Add an account on second.example");
    let moves = visit.screen.moves;
    visit.changed(&without(saved, "robin"));
    assert_eq!(visit.focused(), "Add an account on second.example");
    assert_eq!(visit.screen.moves, moves + 1);
}

// ---- Signing out

fn sign_out_question(name: &str, text: &str) -> Request {
    Request::Question {
        title: format!("Sign out of {name}?"),
        text: text.to_owned(),
        scrolls: false,
        confirm: "Sign out",
        alternative: None,
        other: "Cancel",
        first: Button::Other,
    }
}

const LEAVES: &str = "This account and its settings will be removed from this Xbox.";
const LEAVES_WITH_SERVER: &str =
    "This account and its settings will be removed from this Xbox, along with its server.";

fn sign_out(account: &str, removes_server: bool) -> Request {
    Request::SignOutAccount {
        account: account.to_owned(),
        removes_server,
    }
}

#[test]
fn signing_out_of_one_of_several_accounts_keeps_its_server() {
    let mut visit = enter();
    visit.select_row("sam");
    assert_eq!(visit.last(), &sign_out_question("sam", LEAVES));
    visit.answer_question(Told::Confirmed);
    assert_eq!(visit.last(), &sign_out("sam", false));
    // The open account's: the host leaves the page, and until then nothing more happens here.
    let asked = visit.asked.len();
    assert!(visit.go_on(Action::Back));
    visit.select_row("Add a server");
    assert_eq!(visit.asked.len(), asked);
}

#[test]
fn signing_out_of_another_account_takes_its_row_away() {
    let mut visit = enter();
    visit.select_row("alex");
    assert_eq!(visit.last(), &sign_out_question("alex", LEAVES_WITH_SERVER));
    visit.answer_question(Told::Confirmed);
    assert_eq!(visit.last(), &sign_out("alex", true));
    // The rows stay until it is done.
    let mut saved = without(household(), "alex");
    saved.entries.remove(0);
    visit.changed(&saved);
    assert_eq!(visit.focused(), "alex");
    visit.is_done(true);
    let names = ["sam", "robin", "Add an account on Straße", "Remove server"];
    let rows = visit.screen.rows(TITLE);
    assert_eq!(
        rows[..4].iter().map(|row| &row.label).collect::<Vec<_>>(),
        names
    );
    assert_eq!(rows.len(), 5);
    assert_eq!(visit.focused(), "sam");
    assert!(visit.go_on(Action::Back));
    assert_eq!(visit.last(), &Request::GoBack);
}

#[test]
fn cancel_signs_nobody_out() {
    let mut visit = enter();
    visit.select_row("sam");
    visit.answer_question(Told::Dismissed);
    assert_eq!(visit.asked.len(), 2);
    assert_eq!(visit.focused(), "sam");
    visit.key(Action::Select);
    assert_eq!(visit.last(), &sign_out_question("sam", LEAVES));
}

#[test]
fn a_sign_out_that_failed_says_so_until_the_viewer_goes_on() {
    let mut visit = enter();
    visit.select_row("alex");
    visit.answer_question(Told::Confirmed);
    visit.is_done(false);
    assert_eq!(visit.descriptions(), [SIGN_OUT_FAILED]);
    assert_eq!(visit.focused(), "alex");
    // It stays when something changes behind the page, and when focus only comes back to its row.
    visit.changed(&without(household(), "robin"));
    visit.tell_focus();
    assert_eq!(visit.descriptions(), [SIGN_OUT_FAILED]);
    visit.key(Action::Down);
    assert_eq!(visit.descriptions()[0], ACCOUNT);
}

#[test]
fn choosing_a_row_again_takes_the_error_away() {
    let mut visit = enter();
    visit.select_row("alex");
    visit.answer_question(Told::Confirmed);
    visit.is_done(false);
    visit.key(Action::Select);
    assert_eq!(visit.descriptions()[0], ACCOUNT);
    assert_eq!(visit.last(), &sign_out_question("alex", LEAVES_WITH_SERVER));
}

#[test]
fn an_account_that_came_behind_the_question_is_asked_about_again() {
    let mut visit = enter();
    visit.select_row("alex");
    let mut saved = household();
    saved.accounts.push(account("kim", "second", 2));
    visit.changed(&saved);
    visit.answer_question(Told::Confirmed);
    assert_eq!(visit.last(), &sign_out_question("alex", LEAVES));
    visit.answer_question(Told::Confirmed);
    assert_eq!(visit.last(), &sign_out("alex", false));
}

#[test]
fn an_account_that_went_behind_the_question_is_not_signed_out() {
    let mut visit = enter();
    visit.select_row("sam");
    let asked = visit.asked.len();
    visit.changed(&without(household(), "sam"));
    // There is no question for a stand-in to find any more: the host's answer comes all the same.
    visit.told(Told::Confirmed);
    assert_eq!(visit.asked.len(), asked);
    assert_eq!(visit.focused(), "robin");
}

// ---- An account whose login is over

fn sign_in_question() -> Request {
    Request::Question {
        title: "Sign in again as robin?".to_owned(),
        text: "Sign in again to use this account, or sign out to remove it from this Xbox."
            .to_owned(),
        scrolls: false,
        confirm: "Sign out",
        alternative: Some("Sign in again"),
        other: "Cancel",
        first: Button::Alternative,
    }
}

#[test]
fn an_account_whose_login_is_over_can_sign_in_again() {
    let mut visit = enter();
    visit.select_row("robin");
    assert_eq!(visit.last(), &sign_in_question());
    visit.answer_question(Told::Alternative);
    let request = Request::SignInAgain {
        account: "robin".to_owned(),
    };
    assert_eq!(visit.last(), &request);
    visit.is_done(false);
    assert_eq!(visit.descriptions(), [CANT_CHANGE]);
    assert_eq!(visit.focused(), "robin");
}

#[test]
fn an_account_whose_login_is_over_can_be_signed_out_after_the_usual_question() {
    let mut visit = enter();
    visit.select_row("robin");
    visit.answer_question(Told::Confirmed);
    assert_eq!(visit.last(), &sign_out_question("robin", LEAVES));
    visit.answer_question(Told::Confirmed);
    assert_eq!(visit.last(), &sign_out("robin", false));
}

#[test]
fn cancel_leaves_an_account_whose_login_is_over() {
    let mut visit = enter();
    visit.select_row("robin");
    visit.answer_question(Told::Dismissed);
    assert_eq!(visit.last(), &sign_in_question());
    // An answer that belongs to no question does nothing.
    visit.told(Told::Alternative);
    visit.told(Told::Confirmed);
    assert_eq!(visit.last(), &sign_in_question());
}

// ---- Servers

#[test]
fn another_account_signs_in_on_its_server() {
    let mut visit = enter();
    visit.select_row("Add an account on second.example");
    let request = Request::AddAccount {
        server: "second".to_owned(),
    };
    assert_eq!(visit.last(), &request);
    visit.is_done(false);
    assert_eq!(
        visit.descriptions(),
        ["Couldn't change to that account. Try again."]
    );
}

#[test]
fn adding_a_server_leaves_everything_as_it_is() {
    let mut visit = enter();
    visit.select_row("Add a server");
    assert_eq!(visit.last(), &Request::AddServer);
    // The sign-in is over this page, and Back leads here again.
    visit.leave();
    visit.enter_as(with(&household()));
    assert_eq!(visit.focused(), "Add a server");
}

fn remove_question(name: &str, text: &str) -> Request {
    Request::Question {
        title: format!("Remove {name}?"),
        text: text.to_owned(),
        scrolls: true,
        confirm: "Remove server",
        alternative: None,
        other: "Cancel",
        first: Button::Other,
    }
}

#[test]
fn removing_a_server_names_every_account_that_goes_with_it() {
    let mut saved = household();
    let mut visit = enter_with(&saved);
    visit.go_to(TITLE, "Add an account on Straße");
    visit.key(Action::Down);
    visit.key(Action::Select);
    let text = "This server will be removed from this Xbox.\n\nAccounts that will be signed out:\nsam\nrobin";
    assert_eq!(visit.last(), &remove_question("Straße", text));
    visit.answer_question(Told::Confirmed);
    let request = Request::RemoveServer {
        server: "first".to_owned(),
    };
    assert_eq!(visit.last(), &request);

    saved.accounts.clear();
    let mut visit = enter_with(&saved);
    visit.key(Action::Down);
    visit.key(Action::Select);
    let text = "This server will be removed from this Xbox.";
    assert_eq!(visit.last(), &remove_question("Straße", text));
}

#[test]
fn a_server_that_went_takes_its_rows_with_it() {
    let mut visit = enter();
    visit.go_to(TITLE, "Add an account on second.example");
    visit.key(Action::Down);
    visit.key(Action::Select);
    visit.answer_question(Told::Confirmed);
    let mut saved = without(household(), "alex");
    saved.entries.remove(0);
    visit.changed(&saved);
    visit.is_done(true);
    assert_eq!(visit.screen.rows(TITLE).len(), 5);
    assert_eq!(visit.focused(), "sam");
}

#[test]
fn a_server_that_could_not_be_removed_says_why() {
    let mut visit = enter();
    visit.go_to(TITLE, "Add an account on second.example");
    visit.key(Action::Down);
    visit.key(Action::Select);
    visit.answer_question(Told::Confirmed);
    visit.is_done(false);
    let error = "Signing out of one of its accounts didn't finish, so the server is still saved. Try again.";
    assert_eq!(visit.descriptions(), [error]);
    assert_eq!(visit.screen.place(), (0, Some(6)));
}

// ---- Off the screen, and the debug server

#[test]
fn a_return_starts_without_the_error_and_the_question() {
    let mut visit = enter();
    visit.select_row("alex");
    visit.answer_question(Told::Confirmed);
    visit.is_done(false);
    visit.leave();
    visit.enter_as(with(&household()));
    assert_eq!(visit.descriptions()[0], ACCOUNT);
    visit.select_row("sam");
    visit.leave();
    visit.enter_as(with(&household()));
    visit.told(Told::Confirmed);
    assert!(!matches!(visit.last(), Request::SignOutAccount { account, .. } if account == "sam"));
}

#[test]
fn the_debug_server_hears_no_names() {
    let mut visit = enter();
    let on_account =
        "accounts servers=2 accounts=3 focus=account question=none changing=false error=false";
    assert_eq!(visit.page.describe(), on_account);
    visit.select_row("robin");
    assert!(visit.page.describe().contains("question=sign-in-again"));
    visit.answer_question(Told::Alternative);
    assert!(visit.page.describe().contains("changing=true"));
}
