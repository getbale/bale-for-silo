//! Saving and deleting the profile. The server can want the primary profile's PIN once more for that: then the write that it
//! refused is made again, once.

use bale_core::api::ApiError;
use bale_core::household::{
    CreateArguments, DeleteArguments, Member, PinArguments, UpdateArguments, needs_pin_again,
};

use super::{Answer, At, Busy, CHECK, Over, ProfileEditorPage, Step, Task};
use crate::failure_text::profile_failure_text;
use crate::host::{Button, Request};
use crate::profile_faces::{is_stopped, viewer};
use crate::text_fields::Text;

/// A refused write that waits for the primary profile's PIN.
pub(super) struct Renewal {
    write: Task,
    primary: Member,
    /// The check on its way.
    checking: Option<u64>,
}

impl ProfileEditorPage {
    pub(super) fn save(&mut self) {
        let assignable = self.libraries.as_ref().map(|all| &all.assignable[..]);
        let problem = match self.form.has_name() {
            true => self.form.problem(&self.members.all, assignable),
            false => Some("Enter a profile name"),
        };
        if let Some(problem) = problem {
            self.error = Some(problem.to_owned());
            return;
        }
        let task = match self.form.id() {
            Some(id) => Task::Update(UpdateArguments {
                id: id.to_owned(),
                body: self.form.change(assignable),
            }),
            None => Task::Create(CreateArguments {
                body: self.form.creation(),
            }),
        };
        self.write(Busy::Saving, task);
    }

    pub(super) fn ask_to_delete(&mut self) {
        let Some(member) = &self.member else {
            return;
        };
        let title = format!("Delete {}?", member.name());
        self.over = Over::Question;
        self.ask(Request::Question {
            title,
            text: "This cannot be undone.".to_owned(),
            scrolls: false,
            confirm: "Delete profile",
            alternative: None,
            other: "Cancel",
            first: Button::Other,
        });
    }

    pub(super) fn delete(&mut self) {
        self.over = Over::Nothing;
        let id = self.member.as_ref().filter(|_| self.can_delete());
        let Some(id) = id.and_then(Member::id).map(str::to_owned) else {
            return;
        };
        self.write(Busy::Deleting, Task::Delete(DeleteArguments { id }));
        self.show();
        self.focus();
    }

    fn write(&mut self, busy: Busy, task: Task) {
        self.busy = Some(busy);
        self.error = None;
        self.is_renewed = false;
        let ticket = self.tickets.issue();
        self.writing = Some(ticket);
        self.call(task, ticket);
    }

    pub(super) fn written(&mut self, task: Task, answer: Result<Answer, ApiError>) {
        match answer {
            Ok(answer) => {
                self.busy = None;
                if !self.start.is_sample {
                    self.tell_of_change(&task, &answer);
                }
                self.return_to_picker();
            }
            Err(error) if needs_pin_again(&error) && !self.is_renewed => self.renew(task),
            Err(error) if is_stopped(&error) => {
                self.busy = None;
                self.show();
            }
            Err(error) => {
                let is_deletion = self.busy == Some(Busy::Deleting);
                self.fail(profile_failure_text(&error, &self.failure()));
                if is_deletion {
                    self.focus();
                }
            }
        }
    }

    /// The host has a name and a picture of who uses Bale, and remembers who did.
    fn tell_of_change(&mut self, task: &Task, answer: &Answer) {
        match (task, answer) {
            (_, Answer::Saved(member)) => self.ask(Request::ProfileSaved {
                profile: viewer(member),
            }),
            (Task::Delete(deleted), Answer::Deleted) => {
                let id = deleted.id.clone();
                self.ask(Request::ProfileDeleted { id });
            }
            _ => {}
        }
    }

    /// What failed, when the server doesn't say why.
    fn failure(&self) -> String {
        match (self.busy, &self.member) {
            (Some(Busy::Deleting), Some(member)) => format!("Failed to delete {}", member.name()),
            _ if self.is_editing() => "Failed to update profile".to_owned(),
            _ => "Failed to create profile".to_owned(),
        }
    }

    fn fail(&mut self, error: String) {
        self.busy = None;
        self.error = Some(error);
        self.show();
    }

    // ---- The primary profile's PIN

    fn renew(&mut self, write: Task) {
        let Some(primary) = self.household.manager() else {
            let failure = self.failure();
            self.fail(failure);
            return;
        };
        self.ask(Request::AskPin {
            title: "Enter this PIN to manage profiles",
            profile: viewer(&primary),
        });
        self.over = Over::Renewal(Box::new(Renewal {
            write,
            primary,
            checking: None,
        }));
    }

    /// All digits are in a pad.
    pub(super) fn take_pin(&mut self, digits: Text) {
        let renewal = match &mut self.over {
            Over::NewPin => {
                self.set_pin(&digits);
                return;
            }
            Over::Renewal(renewal) if renewal.checking.is_none() => renewal,
            _ => return,
        };
        let ticket = self.tickets.issue();
        renewal.checking = Some(ticket);
        let pin = PinArguments {
            id: renewal.primary.id().unwrap_or_default().to_owned(),
            pin: digits.0,
        };
        self.ask(Request::CheckingPin);
        self.call(Task::CheckPin(pin), ticket);
    }

    pub(super) fn proven(&mut self, ticket: u64, answer: Result<Answer, ApiError>) {
        let Over::Renewal(renewal) = &mut self.over else {
            return;
        };
        if renewal.checking != Some(ticket) {
            return;
        }
        renewal.checking = None;
        let text = match answer {
            Ok(Answer::Pin(Some(proof))) => {
                self.write_again(proof);
                return;
            }
            Ok(_) => "Wrong PIN. Try again.".to_owned(),
            Err(error) => profile_failure_text(&error, "Incorrect PIN"),
        };
        self.ask(Request::RefusePin { text });
    }

    fn write_again(&mut self, proof: Text) {
        let Over::Renewal(renewal) = std::mem::take(&mut self.over) else {
            return;
        };
        self.ask(Request::ClosePin);
        self.focus();
        if self.household.manage(&renewal.primary, Some(proof.0)) {
            self.is_renewed = true;
            let ticket = self.tickets.issue();
            self.writing = Some(ticket);
            self.call(renewal.write, ticket);
        }
    }

    /// Without the PIN nobody manages the profiles any more, and the write has failed.
    pub(super) fn leave_pad(&mut self) {
        match std::mem::take(&mut self.over) {
            Over::NewPin => self.focus_at(At::Pin),
            Over::Renewal(_) => {
                self.steps.push(Step::End(CHECK));
                self.household.end_managing();
                let failure = self.failure();
                self.fail(failure);
                self.focus();
            }
            over => self.over = over,
        }
    }
}
