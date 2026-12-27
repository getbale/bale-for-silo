//! What the Calendar asks the server.

use bale_core::api::{Api, ApiError};
use bale_core::calendar_calls::{self, ArtArguments, CardArt, Month, MonthArguments, MonthFacts};
use bale_core::dotnet::is_blank;
use bale_core::http_request::Failure;
use bale_core::session_memory::Memory;
use bale_core::title_calls::{TitleMemory, Write};

use crate::card_menu::flags::{CardAnswer, CardCall};
use crate::page;

/// Tells a month that was asked for from the same month asked for again.
pub type MonthId = u64;

/// The calls for months, which end together: with another filter ([`page::Call::group`]).
pub const MONTHS: u8 = 0;

pub enum Call {
    Month {
        id: MonthId,
        arguments: Box<MonthArguments>,
    },
    /// The art of one card of a day of the month.
    Art {
        month: MonthId,
        day: i32,
        /// The showing of the day that asked.
        showing: u64,
        arguments: Box<ArtArguments>,
    },
    /// Of a card's menu.
    Card(CardCall),
}

pub enum Answer {
    Month(MonthFacts, Month),
    Art(CardArt),
    Card(CardAnswer),
}

impl page::Call for Call {
    type Answer = Answer;

    fn name(&self) -> &'static str {
        match self {
            Self::Month { .. } => "a month of the calendar",
            Self::Art { .. } => "a calendar card's art",
            Self::Card(call) => call.name(),
        }
    }

    fn make(&self, api: Api, memory: &Memory) -> Result<Answer, ApiError> {
        let art = &memory.calendar_art;
        match self {
            Self::Month { arguments, .. } => {
                let read = calendar_calls::month(api, &memory.settings_contract, art, arguments);
                read.map(|(facts, month)| Answer::Month(facts, month))
            }
            Self::Art { arguments, .. } => {
                calendar_calls::art(api, art, arguments).map(Answer::Art)
            }
            Self::Card(call) => call.make(api, memory).map(Answer::Card),
        }
    }

    fn begin_write(&self, titles: &TitleMemory) -> Option<Write> {
        match self {
            Self::Card(call) => call.begin_write(titles),
            _ => None,
        }
    }

    /// Art runs to its end: the session remembers what it finds for the next visit.
    fn outlives_the_visit(&self) -> bool {
        match self {
            Self::Month { .. } => false,
            Self::Art { .. } => true,
            Self::Card(call) => call.is_change(),
        }
    }

    fn group(&self) -> Option<u8> {
        match self {
            Self::Month { .. } => Some(MONTHS),
            Self::Art { .. } | Self::Card(_) => None,
        }
    }
}

/// ApiResult.errorMessage: the server's own explanation, else the TV's words for the network.
pub fn error_text(error: &ApiError) -> String {
    const OWN: &str = "Failed to load calendar";
    let text = match error {
        ApiError::Refused(refusal) => {
            let detail = refusal.problem.detail.as_deref();
            detail
                .filter(|detail| !is_blank(Some(detail)))
                .unwrap_or(OWN)
        }
        ApiError::NoAnswer(Failure::Timeout) => "The server took too long to respond. Try again.",
        ApiError::NoAnswer(_) => "Network error. Check your connection.",
        ApiError::Stopped | ApiError::Unreadable | ApiError::Invalid(_) | ApiError::OtherQuery => {
            OWN
        }
    };
    text.to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::failure_text::refused;

    #[test]
    fn an_error_uses_the_servers_detail_and_the_tvs_words_for_the_network() {
        let text = |title, detail| error_text(&refused(500, title, detail));
        assert_eq!(
            text(None, Some("Calendar unavailable")),
            "Calendar unavailable"
        );
        assert_eq!(text(Some("Title"), Some(" ")), "Failed to load calendar");
        assert_eq!(text(Some("Title"), None), "Failed to load calendar");
        for error in [ApiError::Unreadable, ApiError::Invalid("incomplete")] {
            assert_eq!(error_text(&error), "Failed to load calendar");
        }
        let late = error_text(&ApiError::NoAnswer(Failure::Timeout));
        assert_eq!(late, "The server took too long to respond. Try again.");
        for failure in [
            Failure::ConnectTimeout,
            Failure::HostNotFound,
            Failure::Refused,
            Failure::Unreachable,
            Failure::Tls,
            Failure::Lost,
            Failure::TooLarge,
            Failure::Other,
        ] {
            let text = error_text(&ApiError::NoAnswer(failure));
            assert_eq!(text, "Network error. Check your connection.");
        }
    }
}
