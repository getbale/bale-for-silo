//! What the page shows: for each server its name, its accounts, and what can be done with it.

use bale_core::dotnet;
use bale_core::region_formats::Grouping;
use bale_core::saved_servers::{self, SavedAccount, SavedServerState};
use ui::settings_content::{Category, Content, Line, Row};

use super::TITLE;
use crate::saved_accounts::{ADD_SERVER, SIGN_IN_AGAIN, account_name, server_name};

pub const REMOVE_SERVER: &str = "Remove server";

/// A row by what it is about: signing in on a server puts that server first.
#[derive(Clone, Debug, PartialEq)]
pub enum RowId {
    Account(String),
    /// On this server.
    AddAccount(String),
    RemoveServer(String),
    AddServer,
}

impl RowId {
    /// For the debug server.
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Account(_) => "account",
            Self::AddAccount(_) => "add-account",
            Self::RemoveServer(_) => "remove-server",
            Self::AddServer => "add-server",
        }
    }

    fn description(&self) -> &'static str {
        match self {
            Self::Account(_) => {
                "Sign out of this account. It and its settings leave this Xbox; signing out of a server's only account removes the server too."
            }
            Self::AddAccount(_) => "Sign in to another account on this server.",
            Self::RemoveServer(_) => {
                "Remove this server from this Xbox and sign out of its accounts."
            }
            Self::AddServer => "Connect this Xbox to another Silo server.",
        }
    }
}

#[derive(Debug, Default)]
pub struct Shown {
    pub content: Content,
    pub rows: Vec<RowId>,
}

impl Shown {
    /// `error`: instead of what the rows do.
    pub fn of(saved: &SavedServerState, thousands: &Grouping, error: Option<&str>) -> Self {
        let mut list = List {
            lines: Vec::new(),
            rows: Vec::new(),
            error,
        };
        for group in saved_servers::groups(saved) {
            let server = group.server;
            let name = server_name(&server);
            list.lines.push(Line::Header(dotnet::upper(&name)));
            for account in &group.accounts {
                let value = account_value(account, thousands);
                list.row(
                    RowId::Account(account.id.clone()),
                    account_name(account),
                    value,
                );
            }
            let label = format!("Add an account on {name}");
            list.row(RowId::AddAccount(server.id.clone()), label, String::new());
            list.row(
                RowId::RemoveServer(server.id),
                REMOVE_SERVER.to_owned(),
                String::new(),
            );
        }
        list.row(RowId::AddServer, ADD_SERVER.to_owned(), String::new());
        let content = Content {
            title: TITLE.to_owned(),
            single: true,
            accounts: false,
            categories: vec![Category {
                label: TITLE.to_owned(),
                plus: false,
                lines: list.lines,
            }],
        };
        Self {
            content,
            rows: list.rows,
        }
    }

    pub fn index(&self, row: &RowId) -> Option<usize> {
        self.rows.iter().position(|shown| shown == row)
    }

    /// Where focus starts: the first account, whichever server has one; else what adds one.
    pub fn entry(&self) -> usize {
        let first = |is_it: fn(&RowId) -> bool| self.rows.iter().position(is_it);
        first(|row| matches!(row, RowId::Account(_)))
            .or_else(|| first(|row| matches!(row, RowId::AddAccount(_))))
            .unwrap_or(0)
    }
}

struct List<'a> {
    lines: Vec<Line>,
    rows: Vec<RowId>,
    error: Option<&'a str>,
}

impl List<'_> {
    fn row(&mut self, id: RowId, label: String, value: String) {
        let is_destructive = matches!(id, RowId::RemoveServer(_));
        self.lines.push(Line::Row(Row {
            label,
            value,
            chevron: !is_destructive,
            destructive: is_destructive,
            description: self.error.unwrap_or(id.description()).to_owned(),
            ..Row::default()
        }));
        self.rows.push(id);
    }
}

/// How many profiles it has, as far as that was ever read.
fn account_value(account: &SavedAccount, thousands: &Grouping) -> String {
    if account.needs_sign_in {
        return SIGN_IN_AGAIN.to_owned();
    }
    let count = account
        .profile_count
        .and_then(|count| u64::try_from(count).ok());
    count.map_or(String::new(), |count| {
        thousands.counted(count, "profile", "profiles")
    })
}
