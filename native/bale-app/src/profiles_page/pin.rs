//! The PIN of a profile: before it opens, or before the profiles can be changed. The pad is the host's, and only the digits
//! come here.

use std::sync::Arc;

use bale_core::api::ApiError;
use bale_core::household::{Member, PinArguments};

use super::{Answer, CHECK, Call, ProfilesPage, Step, Waits};
use crate::failure_text::PROFILE_NETWORK;
use crate::host::Request;
use crate::profile_faces::viewer;
use crate::text_fields::Text;

/// The PIN pad.
pub struct Pad {
    /// Whose PIN it asks for.
    member: Member,
    /// The PIN is to manage the profiles, and with true to add one. None: to open this one.
    manages: Option<bool>,
    /// The check on its way.
    checking: Option<u64>,
}

impl ProfilesPage {
    pub(super) fn open_pad(&mut self, member: Member, manages: Option<bool>) {
        self.ask(Request::AskPin {
            title: match manages {
                None => "Enter your PIN",
                Some(_) => "Enter this PIN to manage profiles",
            },
            profile: viewer(&member),
        });
        self.waits = Waits::Pad(Box::new(Pad {
            member,
            manages,
            checking: None,
        }));
    }

    pub(super) fn check_pin(&mut self, digits: Text) {
        let Waits::Pad(pad) = &mut self.waits else {
            return;
        };
        if pad.checking.is_some() {
            return;
        }
        let ticket = self.tickets.issue();
        pad.checking = Some(ticket);
        let pin = PinArguments {
            id: pad.member.id().unwrap_or_default().to_owned(),
            pin: digits.0,
        };
        self.ask(Request::CheckingPin);
        self.steps.push(Step::Call(Call::CheckPin {
            household: Arc::clone(&self.household),
            pin,
            ticket,
        }));
    }

    pub(super) fn checked(&mut self, ticket: u64, answer: Result<Answer, ApiError>) {
        let Waits::Pad(pad) = &mut self.waits else {
            return;
        };
        if pad.checking != Some(ticket) {
            return;
        }
        pad.checking = None;
        let opens = pad.manages.is_none();
        let wrong = match answer {
            Ok(Answer::Pin(Some(proof))) => {
                self.proven(proof);
                return;
            }
            Ok(_) => "Wrong PIN. Try again.",
            // The server refuses a wrong PIN of a profile that is to be opened this way too.
            Err(ApiError::Refused(refusal)) if opens && matches!(refusal.status, 401 | 403) => {
                "Wrong PIN. Try again."
            }
            Err(_) => PROFILE_NETWORK,
        };
        let text = wrong.to_owned();
        self.ask(Request::RefusePin { text });
    }

    fn proven(&mut self, proof: Text) {
        let Waits::Pad(pad) = std::mem::take(&mut self.waits) else {
            return;
        };
        let Pad {
            member, manages, ..
        } = *pad;
        self.ask(Request::ClosePin);
        match manages {
            None => self.chosen(member, Some(proof)),
            Some(adds) => {
                self.return_to_profile(&member);
                if self.household.manage(&member, Some(proof.0)) {
                    self.managing(adds);
                }
            }
        }
    }

    /// Focus goes back to the profile whose PIN it was: the primary's tile, not Manage.
    pub(super) fn leave_pad(&mut self) {
        match std::mem::take(&mut self.waits) {
            Waits::Pad(pad) => {
                self.steps.push(Step::End(CHECK));
                self.return_to_profile(&pad.member);
                self.focus();
            }
            waits => self.waits = waits,
        }
    }
}
