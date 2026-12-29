//! What comes back of the calls of a title's page.

use bale_core::api::ApiError;
use bale_core::title_choice::AutoSettings;
use bale_core::title_page;

use super::{Answer, Call, Step, TitlePage};
use crate::card_menu::flags::HasFlagMenu;
use crate::failure_text::failure_text;
use crate::host::Request;

impl TitlePage {
    pub(super) fn on_answer(&mut self, call: Call, answer: Result<Answer, ApiError>) {
        match call {
            Call::Read { ask, .. } => self.on_part(ask, answer),
            Call::Write { ask, .. } | Call::Save { ask, .. } => self.tell(match answer {
                Ok(_) => title_page::Event::Answer {
                    ask,
                    answer: title_page::Answer::Done,
                },
                Err(_) => title_page::Event::Failed {
                    ask,
                    not_found: false,
                    can_pass: false,
                    message: String::new(),
                },
            }),
            Call::Card(call) => self.card_answered(call, answer),
            Call::Settle { ticket } => self.on_settled(ticket),
            _ if !self.is_open => {}
            Call::Auto { .. } => self.on_auto(answer),
            Call::Start { start, .. } => self.on_title_to_start(start, answer),
            Call::Extra { content_id, file } => self.on_extra(content_id, file, answer),
            Call::Person { .. } => self.on_person(answer),
            #[cfg(any(test, feature = "debug-probes"))]
            Call::PickFile { file, .. } => {
                if let Ok(Answer::Title(title)) = answer {
                    self.tell(title_page::Event::PickFile { title, file });
                }
            }
        }
    }

    fn on_part(&mut self, ask: u32, answer: Result<Answer, ApiError>) {
        let answer = match answer {
            Ok(Answer::Part(title_page::Answer::Art(read))) => {
                self.artwork = read.or(self.artwork);
                let artwork = self.artwork;
                self.ask(Request::KeepArtwork { artwork });
                title_page::Answer::Art(artwork)
            }
            Ok(Answer::Part(part)) => part,
            // It is a read's.
            Ok(_) => return,
            Err(error) => {
                let is_missing = |error: &ApiError| matches!(error, ApiError::Refused(refusal) if refusal.status == 404);
                return self.tell(title_page::Event::Failed {
                    ask,
                    not_found: is_missing(&error),
                    can_pass: error.can_pass(),
                    message: failure_text(&error, "Couldn't load this title."),
                });
            }
        };
        self.tell(title_page::Event::Answer { ask, answer });
    }

    /// The writes before `ticket` are over, or took too long: what waited for that goes out.
    fn on_settled(&mut self, ticket: u64) {
        self.settling.take_if(|settling| *settling == ticket);
        let (due, held) = std::mem::take(&mut self.held)
            .into_iter()
            .partition(|(waits_for, _)| *waits_for <= ticket);
        self.held = held;
        let due: Vec<(u64, Call)> = due;
        self.steps
            .extend(due.into_iter().map(|(_, call)| Step::Call(call)));
    }

    /// After a failed read it stays what it was on an earlier visit, else it is the console's own setting.
    fn on_auto(&mut self, answer: Result<Answer, ApiError>) {
        let audio = self.audio.clone();
        let auto = match (answer, self.viewer.auto.take()) {
            (Ok(Answer::Auto(read)), _) => read.on(audio),
            (_, Some(mut known)) => {
                known.audio = audio;
                known
            }
            (_, None) => AutoSettings::default().on(audio),
        };
        self.viewer.auto = Some(auto);
        self.tell_viewer();
    }
}
