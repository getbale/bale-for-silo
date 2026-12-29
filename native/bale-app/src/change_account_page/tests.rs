//! The page on its host's servers and accounts.

use ui::settings::Move;
use ui::settings_content::{Account, Row};

use super::*;
use crate::test_visit;
use crate::test_visit::saved::{NoServer, household, with};
use crate::test_visit::settings::SettingsScreen;

type Visit = test_visit::Visit<ChangeAccountPage, SettingsScreen, NoServer>;

fn before() -> Visit {
    Visit::of(ChangeAccountPage::default(), NoServer)
}

/// With a page behind it.
fn above(saved: &SavedServerState) -> Attach {
    let mut attach = with(saved);
    attach.can_go_back = true;
    attach
}

fn enter_with(saved: &SavedServerState) -> Visit {
    let mut visit = before();
    visit.enter_as(above(saved));
    visit
}

fn enter() -> Visit {
    enter_with(&household())
}

/// The first page of all.
fn enter_as_root() -> Visit {
    let mut visit = before();
    visit.enter_as(with(&household()));
    visit
}

fn open(account: &str) -> Request {
    Request::OpenAccount {
        account: account.to_owned(),
    }
}

const FAILED: Request = Request::Notice {
    text: "Couldn't change to that account. Try again.",
};

impl Visit {
    /// The requests since the page came on screen.
    fn chosen(&self) -> &[Request] {
        let entered = self.asked.iter().rposition(is_of_entry).unwrap();
        &self.asked[entered + 1..]
    }

    fn changed(&mut self, saved: &SavedServerState) {
        self.told(Told::Saved(Box::new(saved.clone())));
    }

    fn is_done(&mut self, is_done: bool) {
        self.told(Told::AccountsChanged { is_done });
    }
}

fn is_of_entry(request: &Request) -> bool {
    matches!(
        request,
        Request::BackButton { .. } | Request::FocusPage | Request::ReadProfileCounts
    )
}

// ---- What it shows

#[test]
fn the_open_server_comes_first_and_every_server_has_its_accounts() {
    let visit = enter();
    let title = "Change account".to_owned();
    assert_eq!(
        visit.asked,
        [
            Request::Page {
                title: title.clone()
            },
            Request::BackButton { shown: true },
            Request::FocusPage,
            Request::ReadProfileCounts,
        ]
    );
    let content = &visit.screen.content;
    assert!(content.accounts && !content.single);
    assert_eq!(content.title, title);
    let servers = content.categories.iter();
    let servers: Vec<_> = servers.map(|it| (it.label.as_str(), it.plus)).collect();
    assert_eq!(
        servers,
        [
            ("Straße", false),
            ("second.example", false),
            ("Add a server", true)
        ]
    );
    let row = |label: &str, value: &str, initial: Option<&str>, current: bool| Row {
        label: label.to_owned(),
        value: value.to_owned(),
        account: Some(Account {
            initial: initial.map(str::to_owned),
            current,
        }),
        ..Row::default()
    };
    let add = row("Add an account", "", None, false);
    let first = [
        &row("sam", "1,234 profiles", Some("S"), true),
        &row("robin", "Sign in again", Some("R"), false),
        &add,
    ];
    assert_eq!(visit.screen.rows("Straße"), first);
    let second = [&row("alex", "1 profile", Some("A"), false), &add];
    assert_eq!(visit.screen.rows("second.example"), second);
    assert!(visit.screen.rows("Add a server").is_empty());
}

#[test]
fn an_account_says_what_is_known_of_its_profiles() {
    let value = |count: Option<i32>| {
        let mut saved = household();
        saved.accounts[0].profile_count = count;
        let visit = enter_with(&saved);
        visit.screen.row("second.example", "alex").value.clone()
    };
    assert_eq!(value(None), "");
    assert_eq!(value(Some(0)), "");
    assert_eq!(value(Some(2)), "2 profiles");
}

// ---- Focus

#[test]
fn focus_starts_on_the_open_account() {
    let mut saved = household();
    assert_eq!(enter().on(), "sam, 1,234 profiles");
    saved.active_account_id = Some("robin".to_owned());
    let mut visit = enter_with(&saved);
    assert_eq!(visit.on(), "robin, Sign in again");
    // Coming from its server leads there too.
    visit.key(Action::Left);
    assert_eq!(visit.on(), "Straße");
    visit.key(Action::Right);
    assert_eq!(visit.on(), "robin, Sign in again");
}

#[test]
fn focus_starts_on_what_there_is_when_no_account_is_open() {
    let mut saved = household();
    saved.active_account_id = None;
    assert_eq!(enter_with(&saved).on(), "sam, 1,234 profiles");
    saved.accounts.retain(|account| account.id == "alex");
    assert_eq!(enter_with(&saved).on(), "Add an account");
    saved.accounts.clear();
    saved.entries.clear();
    assert_eq!(enter_with(&saved).on(), "Add a server");
}

#[test]
fn up_leaves_from_the_first_row_and_from_the_first_server() {
    let mut visit = enter();
    assert_eq!(visit.key(Action::Up), Move::LeaveUp);
    assert!(!visit.go_on(Action::Up));
    visit.key(Action::Left);
    assert_eq!(visit.key(Action::Up), Move::LeaveUp);
}

#[test]
fn counts_that_come_later_leave_focus_where_it_is() {
    let mut visit = enter();
    visit.go_to("Straße", "robin");
    let mut saved = household();
    saved.accounts[0].profile_count = Some(2);
    saved.accounts[2].profile_count = Some(5);
    visit.changed(&saved);
    assert_eq!(
        visit.screen.row("second.example", "alex").value,
        "2 profiles"
    );
    assert_eq!(visit.screen.row("Straße", "sam").value, "5 profiles");
    assert_eq!(visit.on(), "robin, Sign in again");
    assert_eq!(
        (visit.screen.place(), visit.screen.moves),
        ((0, Some(1)), 1)
    );
}

#[test]
fn a_return_from_sign_in_comes_back_to_the_row_wherever_its_server_is() {
    let mut visit = enter();
    visit.go_to("second.example", "Add an account");
    visit.key(Action::Select);
    visit.leave();
    // Its server is the open one now, with no account open.
    let mut saved = household();
    saved.active_server_id = Some("second".to_owned());
    saved.active_account_id = None;
    visit.enter_as(above(&saved));
    assert_eq!(visit.screen.place(), (0, Some(1)));
    assert_eq!(visit.on(), "Add an account");
    // The counts were read when the page was opened.
    let reads = visit.asked.iter();
    let reads = reads.filter(|request| **request == Request::ReadProfileCounts);
    assert_eq!(reads.count(), 1);
}

#[test]
fn a_return_to_an_account_that_is_gone_starts_again() {
    let mut visit = enter();
    visit.go_to("second.example", "alex");
    visit.leave();
    let mut saved = household();
    saved.accounts.retain(|account| account.id != "alex");
    visit.enter_as(above(&saved));
    assert_eq!(visit.on(), "sam, 1,234 profiles");
}

#[test]
fn a_server_or_add_a_server_keeps_focus_over_a_return() {
    for (steps, name) in [(1, "second.example"), (2, "Add a server")] {
        let mut visit = enter();
        visit.key(Action::Left);
        for _ in 0..steps {
            visit.key(Action::Down);
        }
        visit.leave();
        visit.enter_as(above(&household()));
        assert_eq!(visit.on(), name);
    }
}

#[test]
fn the_host_brings_focus_back_to_the_page() {
    let mut visit = enter();
    for told in [Told::RestoreFocus, Told::Entered] {
        visit.told(told);
        assert_eq!(visit.asked.pop(), Some(Request::FocusPage));
        assert_eq!(visit.on(), "sam, 1,234 profiles");
    }
}

// ---- Choosing

#[test]
fn choosing_an_account_opens_it_whether_or_not_it_is_open() {
    let mut visit = enter();
    visit.key(Action::Select);
    assert_eq!(visit.chosen(), [open("sam")]);
    let mut visit = enter();
    visit.select("second.example", "alex");
    assert_eq!(visit.chosen(), [open("alex")]);
    // Until the host has done it nothing else can be chosen.
    visit.key(Action::Select);
    visit.key(Action::Left);
    visit.key(Action::Down);
    visit.key(Action::Select);
    assert_eq!(visit.chosen(), [open("alex")]);
}

#[test]
fn an_account_whose_login_is_over_signs_in_again() {
    let mut visit = enter();
    visit.select("Straße", "robin");
    let request = Request::SignInAgain {
        account: "robin".to_owned(),
    };
    assert_eq!(visit.chosen(), [request]);
}

#[test]
fn another_account_signs_in_on_the_server_beside_it() {
    let mut visit = enter();
    visit.select("second.example", "Add an account");
    let request = Request::AddAccount {
        server: "second".to_owned(),
    };
    assert_eq!(visit.chosen(), [request]);
}

#[test]
fn a_server_with_accounts_is_no_choice_and_add_a_server_is_one() {
    let mut visit = enter();
    visit.key(Action::Left);
    visit.key(Action::Select);
    assert_eq!(visit.chosen(), []);
    let mut visit = enter();
    visit.key(Action::Left);
    visit.key(Action::Down);
    visit.key(Action::Down);
    visit.key(Action::Select);
    assert_eq!(visit.chosen(), [Request::AddServer]);
}

#[test]
fn a_switch_that_failed_says_so_and_can_be_tried_again() {
    let mut visit = enter();
    visit.select("second.example", "alex");
    visit.changed(&household());
    visit.is_done(false);
    assert_eq!(visit.chosen(), [open("alex"), FAILED]);
    assert_eq!(visit.on(), "alex, 1 profile");
    visit.key(Action::Select);
    assert_eq!(visit.chosen(), [open("alex"), FAILED, open("alex")]);
}

/// The debug server's made-up accounts change without leaving the page.
#[test]
fn a_switch_that_stays_on_the_page_keeps_focus_on_the_account() {
    let mut visit = enter();
    visit.select("second.example", "alex");
    let mut saved = household();
    saved.active_server_id = Some("second".to_owned());
    saved.active_account_id = Some("alex".to_owned());
    visit.changed(&saved);
    visit.is_done(true);
    assert_eq!(visit.screen.place(), (0, Some(0)));
    assert_eq!(visit.on(), "alex, 1 profile");
    assert_eq!(visit.chosen(), [open("alex")]);
}

// ---- Back

#[test]
fn back_leads_to_the_page_behind_from_an_account_as_from_a_server() {
    let mut visit = enter();
    visit.key(Action::Back);
    assert_eq!(visit.chosen(), [Request::GoBack]);
    let mut visit = enter();
    visit.key(Action::Left);
    visit.key(Action::Back);
    assert_eq!(visit.chosen(), [Request::GoBack]);
}

#[test]
fn back_on_the_first_page_of_all_goes_to_the_servers_and_then_asks() {
    let mut visit = enter_as_root();
    assert!(visit.asked.contains(&Request::BackButton { shown: false }));
    visit.go_to("second.example", "alex");
    visit.key(Action::Back);
    assert_eq!((visit.on(), visit.chosen().len()), ("second.example", 0));
    assert_eq!(visit.key(Action::Back), Move::Back);
    assert!(visit.go_on(Action::Back));
    assert_eq!(visit.chosen(), [Request::LeaveApp]);
}

// ---- Off the screen, and the debug server

#[test]
fn a_page_off_the_screen_does_nothing() {
    let mut visit = enter();
    visit.leave();
    let (asked, drawings) = (visit.asked.len(), visit.screen.drawings);
    let mut saved = household();
    saved.accounts.clear();
    visit.changed(&saved);
    visit.is_done(false);
    assert_eq!(
        (visit.asked.len(), visit.screen.drawings),
        (asked, drawings)
    );
}

#[test]
fn the_debug_server_hears_no_names() {
    let mut visit = enter();
    let on_account = "change-account servers=2 accounts=3 focus=account changing=false root=false";
    assert_eq!(visit.page.describe(), on_account);
    visit.select("second.example", "alex");
    assert!(visit.page.describe().contains("changing=true"));
}
