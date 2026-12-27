//! Request Detail's rules (RequestDetailViewModel.kt): the stable primary action, the own-record fallback, follow gating
//! and the details line, all in one snapshot per state.

use crate::dotnet::is_blank;
use crate::request_presentation::{
    Display, MediaState, Progress, Record, join_dots, quality_summary, record_progress,
    title_progress,
};

#[derive(Debug, Default)]
pub struct DetailArgs {
    pub availability: Option<String>,
    pub request: Option<MediaState>,
    pub library_content_id: Option<String>,
    pub director: Option<String>,
    pub creators: Vec<String>,
    /// The viewer's own request for the title.
    pub record: Option<Record>,
    /// The day it was made, as the console writes it.
    pub requested_day: Option<String>,
    pub follow_supported: bool,
    pub is_submitting: bool,
    pub is_cancelling: bool,
    pub submission_unconfirmed: bool,
    pub cancel_unconfirmed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrimaryAction {
    Request,
    Submitting,
    Status,
    OpenInLibrary,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActionKind {
    Request,
    Requesting,
    RequestAgain,
    OpenInLibrary,
    /// It only says something, and takes no focus (PM-Req-1).
    Status(StatusIcon),
    Cancel,
    Follow {
        /// The title is followed: the button ends that.
        on: bool,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusIcon {
    Clock,
    Download,
    Info,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Action {
    pub kind: ActionKind,
    pub label: String,
}

impl Action {
    fn new(kind: ActionKind, label: &str) -> Self {
        Self {
            kind,
            label: label.to_owned(),
        }
    }
}

#[derive(Debug, PartialEq)]
pub struct DetailSnapshot {
    pub opens_library: bool,
    pub primary_action: PrimaryAction,
    pub can_cancel: bool,
    pub actions: Vec<Action>,
    pub details_line: String,
    pub landing_details_line: String,
    pub credit: Option<String>,
}

/// What the decisions share: the title's progress, and the own record with its progress.
struct Facts<'a> {
    args: &'a DetailArgs,
    title: Option<Progress>,
    /// The own record's progress, when the record still stands for this title.
    own: Option<Progress>,
    /// The own record is an active request on its way.
    active: Option<Progress>,
}

impl<'a> Facts<'a> {
    fn new(args: &'a DetailArgs) -> Self {
        let title = title_progress(args.availability.as_deref(), args.request.as_ref());
        let record = args.record.as_ref().map(|r| (r, record_progress(r)));
        let is_active = |record: &Record| record.outcome.as_deref() == Some("active");
        let request_id = args.request.as_ref().and_then(|r| r.request_id.as_deref());
        let own = record
            .as_ref()
            .filter(|(record, _)| {
                let landed = title
                    .as_ref()
                    .is_some_and(|p| p.display == Display::InLibrary);
                let replaced = request_id.is_some_and(|id| Some(id) != record.id.as_deref());
                is_active(record) || !landed && !replaced
            })
            .map(|(_, progress)| progress.clone());
        let active = record
            .as_ref()
            .filter(|(record, progress)| is_active(record) && progress.display.in_motion())
            .map(|(_, progress)| progress.clone());
        Facts {
            args,
            title,
            own,
            active,
        }
    }

    fn ended(&self) -> Option<&Progress> {
        self.own.as_ref().filter(|p| p.display.ended())
    }

    fn progress(&self) -> Option<&Progress> {
        // Two missing ids count as the same request, as in the original.
        let same_request = || {
            let request = self.args.request.as_ref();
            let record = self.args.record.as_ref();
            request.and_then(|r| r.request_id.as_deref()) == record.and_then(|r| r.id.as_deref())
        };
        self.own
            .as_ref()
            .filter(|_| self.active.is_some() || self.ended().is_some() || same_request())
            .or_else(|| {
                self.title
                    .as_ref()
                    .filter(|p| p.display != Display::Unavailable)
            })
    }

    fn title_is(&self, test: impl FnOnce(Display) -> bool) -> bool {
        self.title.as_ref().is_some_and(|p| test(p.display))
    }

    fn opens_library(&self) -> bool {
        self.title_is(|d| d == Display::InLibrary)
            && !is_blank(self.args.library_content_id.as_deref())
    }

    fn primary_action(&self) -> PrimaryAction {
        let requestable = self.args.request.as_ref().and_then(|r| r.requestable) == Some(true);
        if self.opens_library() {
            PrimaryAction::OpenInLibrary
        } else if self.args.is_submitting {
            PrimaryAction::Submitting
        } else if self.args.submission_unconfirmed
            || self.title_is(|d| !(d.ended() && requestable))
            || self.active.is_some()
        {
            PrimaryAction::Status
        } else {
            PrimaryAction::Request
        }
    }

    /// Whether the row offers Cancel; it stays while a cancellation is in flight (PM-Req-3).
    fn shows_cancel(&self) -> bool {
        !self.args.cancel_unconfirmed
            && self.args.record.as_ref().is_some_and(|record| {
                record.id.as_deref().is_some_and(|id| !id.is_empty())
                    && record_progress(record).display == Display::Pending
            })
    }

    /// Someone else asked for this title.
    fn requested_by_other(&self) -> bool {
        self.args.request.as_ref().is_some_and(|request| {
            request.requested_by_viewer != Some(true)
                && request.reason.as_deref() == Some("already_requested")
        })
    }

    fn can_follow(&self) -> bool {
        self.args.follow_supported
            && self.requested_by_other()
            && self.args.request.as_ref().and_then(|r| r.requestable) != Some(true)
            && self.title_is(|d| !matches!(d, Display::InLibrary | Display::Unavailable))
    }

    /// The action row (ui-pages.md B.2 item 11): the first place, then Cancel request or Notify me.
    fn actions(&self) -> Vec<Action> {
        let mut actions = vec![match self.primary_action() {
            PrimaryAction::OpenInLibrary => {
                Action::new(ActionKind::OpenInLibrary, "Open in Library")
            }
            PrimaryAction::Submitting => Action::new(ActionKind::Requesting, "Requesting…"),
            PrimaryAction::Request if self.ended().is_none() => {
                Action::new(ActionKind::Request, "Request")
            }
            PrimaryAction::Request => Action::new(ActionKind::RequestAgain, "Request Again"),
            PrimaryAction::Status => self.status_pill(),
        }];
        if self.shows_cancel() {
            actions.push(Action::new(ActionKind::Cancel, "Cancel request"));
        } else if self.can_follow() {
            let on = self.args.request.as_ref().and_then(|r| r.following) == Some(true);
            let label = if on {
                "Stop notifying me"
            } else {
                "Notify me when available"
            };
            actions.push(Action::new(ActionKind::Follow { on }, label));
        }
        actions
    }

    fn status_pill(&self) -> Action {
        let pill = |icon, label: &str| Action::new(ActionKind::Status(icon), label);
        if self.args.submission_unconfirmed {
            return pill(StatusIcon::Clock, "Not confirmed yet");
        }
        let Some(status) = self.progress().or(self.title.as_ref()) else {
            return pill(StatusIcon::Info, "Unavailable");
        };
        let icon = match status.display {
            Display::Pending => StatusIcon::Clock,
            Display::OnTheWay => StatusIcon::Download,
            _ => StatusIcon::Info,
        };
        pill(icon, &status.detail_title())
    }

    fn quality(&self) -> Option<String> {
        let record = self.args.record.as_ref()?;
        quality_summary(record.targets.as_deref().unwrap_or_default())
    }

    /// The details line's parts after the credit: an own request's day and qualities; an ended request's status and
    /// reason; someone else's "Requested by another member".
    fn request_facts(&self) -> Vec<String> {
        if let Some(ended) = self.ended() {
            return vec![ended.detail_title()];
        }
        if self.active.is_some() {
            let requested = match &self.args.requested_day {
                Some(day) => format!("Requested {day}"),
                None => "Requested".to_owned(),
            };
            return std::iter::once(requested).chain(self.quality()).collect();
        }
        match &self.title {
            Some(title) if title.display.ended() => vec![title.detail_title()],
            Some(title) if title.display.in_motion() && self.requested_by_other() => {
                vec!["Requested by another member".to_owned()]
            }
            _ => Vec::new(),
        }
    }

    /// The Requests page's line also has the status that Request Detail shows on its action pill.
    fn landing_facts(&self) -> Vec<String> {
        match (self.progress(), &self.active) {
            (Some(progress), _) if progress.display == Display::InLibrary => {
                vec![progress.detail_title()]
            }
            (_, Some(active)) => {
                let status = std::iter::once(active.detail_title());
                status.chain(self.quality()).collect()
            }
            _ => self.request_facts(),
        }
    }

    /// The director, else the first two creators.
    fn credit(&self) -> Option<String> {
        let director = self.args.director.as_deref();
        if let Some(director) = director.filter(|_| !is_blank(director)) {
            return Some(format!("Directed by {director}"));
        }
        let creators = &self.args.creators;
        let names = &creators[..creators.len().min(2)];
        (!names.is_empty()).then(|| format!("Created by {}", names.join(", ")))
    }
}

pub fn snapshot(args: &DetailArgs) -> DetailSnapshot {
    let facts = Facts::new(args);
    let credit = facts.credit();
    let line = |facts: &[String]| {
        let credit = credit.as_deref().unwrap_or_default();
        join_dots(std::iter::once(credit).chain(facts.iter().map(String::as_str)))
    };
    DetailSnapshot {
        opens_library: facts.opens_library(),
        primary_action: facts.primary_action(),
        can_cancel: !args.is_cancelling && facts.shows_cancel(),
        actions: facts.actions(),
        details_line: line(&facts.request_facts()),
        landing_details_line: line(&facts.landing_facts()),
        credit,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The title can be requested; `request_id` is the request the server names for it.
    fn requestable(request_id: Option<&str>) -> Option<MediaState> {
        Some(MediaState {
            requestable: Some(true),
            request_id: request_id.map(str::to_owned),
            ..MediaState::default()
        })
    }

    fn record(id: Option<&str>, state: &str, outcome: Option<&str>) -> Option<Record> {
        Some(Record {
            id: id.map(str::to_owned),
            state: Some(state.to_owned()),
            outcome: outcome.map(str::to_owned),
            ..Record::default()
        })
    }

    #[test]
    fn an_active_record_outlives_another_request_id_and_an_ended_one_does_not() {
        let active = snapshot(&DetailArgs {
            request: requestable(Some("b")),
            record: record(Some("a"), "pending", Some("active")),
            ..DetailArgs::default()
        });
        assert_eq!(active.primary_action, PrimaryAction::Status);
        assert!(active.can_cancel);
        let ended = DetailArgs {
            request: requestable(Some("b")),
            record: record(Some("a"), "declined", Some("declined")),
            ..DetailArgs::default()
        };
        let facts = Facts::new(&ended);
        assert!(facts.ended().is_none() && facts.progress().is_none());
        assert_eq!(snapshot(&ended).actions[0].label, "Request");
    }

    #[test]
    fn two_missing_ids_are_the_same_request() {
        let display = |id| {
            let args = DetailArgs {
                request: requestable(None),
                record: record(id, "cancelled", None),
                ..DetailArgs::default()
            };
            let facts = Facts::new(&args);
            facts.progress().map(|progress| progress.display)
        };
        assert_eq!(display(None), Some(Display::Unavailable));
        assert_eq!(display(Some("a")), None);
    }

    #[test]
    fn cancel_stays_in_the_row_while_it_cancels() {
        let snapshot = snapshot(&DetailArgs {
            is_cancelling: true,
            record: record(Some("a"), "pending", Some("active")),
            ..DetailArgs::default()
        });
        assert!(!snapshot.can_cancel);
        assert_eq!(snapshot.actions[1].kind, ActionKind::Cancel);
    }

    #[test]
    fn the_credit_names_two_creators_when_there_is_no_director() {
        let credit = |creators: &[&str]| {
            let args = DetailArgs {
                director: Some(" ".to_owned()),
                creators: creators.iter().copied().map(str::to_owned).collect(),
                ..DetailArgs::default()
            };
            snapshot(&args).credit
        };
        assert_eq!(credit(&["A", "", "C"]).as_deref(), Some("Created by A, "));
        assert_eq!(credit(&[]), None);
    }
}
