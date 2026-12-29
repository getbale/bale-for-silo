//! What the page shows: the servers, the open one first, each with its accounts.

use bale_core::dotnet;
use bale_core::region_formats::Grouping;
use bale_core::saved_servers::{self, SavedAccount, SavedServerState};
use ui::settings_content::{Account, Category, Content, Line, Row};
use unicode_segmentation::UnicodeSegmentation;

use super::TITLE;
use crate::drawn_focus::Place;
use crate::saved_accounts::{ADD_SERVER, SIGN_IN_AGAIN, account_name, server_name};

const ADD_ACCOUNT: &str = "Add an account";

/// What has focus, by what it is about: signing in on a server puts that server first (behavior-spec RT-2, RT-5).
#[derive(Clone, Debug, PartialEq)]
pub enum Target {
    Server(String),
    Account(String),
    /// On this server.
    AddAccount(String),
    AddServer,
}

impl Target {
    /// For the debug server.
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Server(_) => "server",
            Self::Account(_) => "account",
            Self::AddAccount(_) => "add-account",
            Self::AddServer => "add-server",
        }
    }
}

#[derive(Debug, Default)]
pub struct Shown {
    pub content: Content,
    /// Every server with its rows, then "Add a server", which has none.
    targets: Vec<(Target, Vec<Target>)>,
    /// The open account's row, if the first server has it.
    open: Option<usize>,
}

impl Shown {
    pub fn of(saved: &SavedServerState, thousands: &Grouping) -> Self {
        let mut categories = Vec::new();
        let mut targets = Vec::new();
        let mut open = None;
        for group in saved_servers::groups(saved) {
            let mut lines = Vec::new();
            let mut rows = Vec::new();
            for account in &group.accounts {
                let is_open = saved.active_account_id.as_ref() == Some(&account.id);
                if is_open && targets.is_empty() {
                    open = Some(rows.len());
                }
                lines.push(account_line(account, is_open, thousands));
                rows.push(Target::Account(account.id.clone()));
            }
            lines.push(line(ADD_ACCOUNT, String::new(), Account::default()));
            rows.push(Target::AddAccount(group.server.id.clone()));
            categories.push(Category {
                label: server_name(&group.server),
                plus: false,
                lines,
            });
            targets.push((Target::Server(group.server.id), rows));
        }
        categories.push(Category {
            label: ADD_SERVER.to_owned(),
            plus: true,
            lines: Vec::new(),
        });
        targets.push((Target::AddServer, Vec::new()));
        let content = Content {
            title: TITLE.to_owned(),
            single: false,
            accounts: true,
            categories,
        };
        Self {
            content,
            targets,
            open,
        }
    }

    pub fn target(&self, (category, row): Place) -> Option<Target> {
        let (server, rows) = self.targets.get(category)?;
        match row {
            Some(row) => rows.get(row).cloned(),
            None => Some(server.clone()),
        }
    }

    /// Where it is now; None: it is gone.
    pub fn place(&self, target: &Target) -> Option<Place> {
        let mut servers = self.targets.iter().enumerate();
        servers.find_map(|(category, (server, rows))| {
            if server == target {
                return Some((category, None));
            }
            let row = rows.iter().position(|row| row == target)?;
            Some((category, Some(row)))
        })
    }

    /// Where focus starts: the open account, else the first one of the first server, else what adds one.
    pub fn entry(&self) -> Place {
        let has_rows = self
            .targets
            .first()
            .is_some_and(|(_, rows)| !rows.is_empty());
        (0, has_rows.then(|| self.open.unwrap_or(0)))
    }
}

fn account_line(account: &SavedAccount, is_open: bool, thousands: &Grouping) -> Line {
    let name = account_name(account);
    let marks = Account {
        initial: Some(initial(&name)),
        current: is_open,
    };
    line(&name, account_detail(account, thousands), marks)
}

fn line(label: &str, value: String, account: Account) -> Line {
    Line::Row(Row {
        label: label.to_owned(),
        value,
        account: Some(account),
        ..Row::default()
    })
}

/// How many profiles it has, as far as that was ever read.
fn account_detail(account: &SavedAccount, thousands: &Grouping) -> String {
    if account.needs_sign_in {
        return SIGN_IN_AGAIN.to_owned();
    }
    let count = account
        .profile_count
        .and_then(|count| u64::try_from(count).ok());
    match count {
        Some(count) if count > 0 => thousands.counted(count, "profile", "profiles"),
        _ => String::new(),
    }
}

/// The first letter that a viewer sees, whatever it is made of.
fn initial(name: &str) -> String {
    let first = name.trim().graphemes(true).next();
    first.map_or_else(|| "?".to_owned(), dotnet::upper)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_initial_is_the_first_letter_or_a_question_mark() {
        let initials = ["", "   ", "  viewer  ", "🌙 sky", "e\u{301}va"].map(initial);
        assert_eq!(initials, ["?", "?", "V", "🌙", "E\u{301}"]);
    }
}
