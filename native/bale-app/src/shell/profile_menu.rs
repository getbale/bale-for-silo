//! The profile menu's rows (ui-components.md B.4 Profile menu).

use bale_core::household::Members;
use ui::icon::Icon;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Row {
    History,
    Requests,
    Settings,
    SwitchProfile,
    AddProfile,
    ChangeAccount,
    SignOut,
}

impl Row {
    /// Drawn and read out.
    pub fn label(self) -> &'static str {
        match self {
            Self::History => "History",
            Self::Requests => "Requests",
            Self::Settings => "Settings",
            Self::SwitchProfile => "Switch profile",
            Self::AddProfile => "Add profile",
            Self::ChangeAccount => "Change account",
            Self::SignOut => "Sign out",
        }
    }

    pub fn icon(self) -> Icon {
        match self {
            Self::History => Icon::History,
            Self::Requests => Icon::Inbox,
            Self::Settings => Icon::Settings,
            Self::SwitchProfile => Icon::Users,
            Self::AddProfile => Icon::UserPlus,
            Self::ChangeAccount => Icon::ArrowLeftRight,
            Self::SignOut => Icon::LogOut,
        }
    }

    pub fn is_destructive(self) -> bool {
        self == Self::SignOut
    }
}

/// The row about the account's other profiles (ProfileMenuRow.kt).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Others {
    #[default]
    Switch,
    Add,
    None,
}

impl Others {
    /// An account with one profile can only get another one, if its limit allows that. A server that names no limit has none.
    pub fn of(members: &Members) -> Self {
        match (members.all.len(), members.limit) {
            (1, Some(..=1)) => Self::None,
            (1, _) => Self::Add,
            _ => Self::Switch,
        }
    }
}

/// The rows, in their order. `requests`: the server takes requests from this viewer.
pub fn rows(requests: bool, others: Others) -> Vec<Row> {
    let others = match others {
        Others::Switch => Some(Row::SwitchProfile),
        Others::Add => Some(Row::AddProfile),
        Others::None => None,
    };
    let mut rows = vec![Row::History];
    rows.extend(requests.then_some(Row::Requests));
    rows.push(Row::Settings);
    rows.extend(others);
    rows.extend([Row::ChangeAccount, Row::SignOut]);
    rows
}

#[cfg(test)]
mod tests {
    use bale_core::household::Member;

    use super::*;

    #[test]
    fn the_row_about_profiles_follows_their_number_and_the_limit() {
        let of = |count: usize, limit| {
            let all = (0..count).map(|_| Member::default()).collect();
            Others::of(&Members { all, limit })
        };
        assert_eq!(of(0, None), Others::Switch);
        assert_eq!(of(2, Some(1)), Others::Switch);
        assert_eq!(of(5, Some(5)), Others::Switch);
        assert_eq!(of(1, None), Others::Add);
        assert_eq!(of(1, Some(6)), Others::Add);
        assert_eq!(of(1, Some(1)), Others::None);
        assert_eq!(of(1, Some(0)), Others::None);
    }

    #[test]
    fn requests_and_the_profiles_row_come_and_go_between_the_fixed_ones() {
        use Row::*;
        let all = [
            History,
            Requests,
            Settings,
            SwitchProfile,
            ChangeAccount,
            SignOut,
        ];
        assert_eq!(rows(true, Others::Switch), all);
        let adds = [History, Settings, AddProfile, ChangeAccount, SignOut];
        assert_eq!(rows(false, Others::Add), adds);
        let fixed = [History, Settings, ChangeAccount, SignOut];
        assert_eq!(rows(false, Others::None), fixed);
        assert!(SignOut.is_destructive() && !all[..5].iter().any(|row| row.is_destructive()));
    }
}
