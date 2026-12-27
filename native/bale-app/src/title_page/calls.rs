//! What a title's page asks the server.

use std::sync::Arc;

use bale_core::api::{Api, ApiError};
use bale_core::catalog::title::Title;
use bale_core::grid_calls;
use bale_core::session_memory::Memory;
use bale_core::title_calls::{self, TitleArguments, TitleMemory};
use bale_core::title_choice::{AutoSettings, TrackWrite};
use bale_core::title_page::{self, Read, Write};

use super::opens::Start;
use crate::card_menu::flags::{CardAnswer, CardCall};
use crate::page;

pub enum Call {
    /// A part of the page.
    Read {
        ask: u32,
        read: Read,
        /// The library the title was opened from.
        library: Option<String>,
    },
    /// A flag of the title or of a season.
    Write { ask: u32, write: Write },
    /// The choice of a track.
    Save { ask: u32, write: Box<TrackWrite> },
    /// Waits for the viewer's writes that are on their way, and forgets what was read before their end.
    Settle { ticket: u64 },
    /// The viewer's settings that decide the tracks nobody picked. `audio_language`: what the host knows of that one.
    Auto { audio_language: Option<String> },
    /// The title that Play or an episode's card starts, when the page hasn't got it.
    Start {
        start: Start,
        library: Option<String>,
    },
    /// The title of a trailer that the server plays.
    Extra {
        content_id: String,
        file: Option<String>,
    },
    /// The person of an older credit, which has only a name.
    Person { name: String },
    /// The title of a file that the debug server picks.
    #[cfg(any(test, feature = "debug-probes"))]
    PickFile {
        content_id: String,
        library: Option<String>,
        file: String,
    },
    /// Of a card's menu.
    Card(CardCall),
}

pub enum Answer {
    Part(title_page::Answer),
    /// The end of a write, or of the wait for others.
    Done,
    Auto(AutoSettings),
    Title(Arc<Title>),
    /// None: nobody has that name.
    Person(Option<String>),
    Card(CardAnswer),
}

impl Call {
    /// The title it reads, when it reads just one.
    fn title(&self) -> Option<TitleArguments> {
        let (id, library) = match self {
            Self::Start { start, library } => (&start.id, library.clone()),
            Self::Extra { content_id, .. } => (content_id, None),
            #[cfg(any(test, feature = "debug-probes"))]
            Self::PickFile {
                content_id,
                library,
                ..
            } => (content_id, library.clone()),
            _ => return None,
        };
        Some(TitleArguments::for_page(id.clone(), library))
    }
}

impl page::Call for Call {
    type Answer = Answer;

    fn name(&self) -> &'static str {
        match self {
            Self::Read { read, .. } => read.name(),
            Self::Write { write, .. } => write.name(),
            Self::Save { .. } => "a playback choice",
            Self::Settle { .. } => "the writes before a read",
            Self::Auto { .. } => "the settings of the tracks",
            Self::Start { .. } => "a title to play",
            Self::Extra { .. } => "a trailer",
            Self::Person { .. } => "a person by name",
            #[cfg(any(test, feature = "debug-probes"))]
            Self::PickFile { .. } => "a title to pick a file of",
            Self::Card(call) => call.name(),
        }
    }

    fn make(&self, api: Api, memory: &Memory) -> Result<Answer, ApiError> {
        if let Some(title) = self.title() {
            return memory.titles.title(api, &title).map(Answer::Title);
        }
        match self {
            Self::Read { read, library, .. } => {
                read.make(api, memory, library.as_deref()).map(Answer::Part)
            }
            Self::Write { write, .. } => write.make(api).map(|()| Answer::Done),
            Self::Save { write, .. } => write.make(api).map(|()| Answer::Done),
            Self::Auto { audio_language } => {
                AutoSettings::read(api, audio_language.as_deref()).map(Answer::Auto)
            }
            Self::Person { name } => grid_calls::person_named(api, name).map(Answer::Person),
            Self::Card(call) => call.make(api, memory).map(Answer::Card),
            // `prepare` does all of it; the others read a title.
            _ => Ok(Answer::Done),
        }
    }

    fn may_be_at_hand(&self) -> bool {
        match self {
            Self::Read { read, .. } => matches!(read, Read::Title { .. } | Read::Episode { .. }),
            _ => self.title().is_some(),
        }
    }

    fn at_hand(&self, api: Api, memory: &Memory) -> Option<Answer> {
        if let Some(title) = self.title() {
            return memory.titles.title_at_hand(api, &title).map(Answer::Title);
        }
        let Self::Read { read, library, .. } = self else {
            return None;
        };
        let answer = read.at_hand(api, memory, library.as_deref());
        answer.map(Answer::Part)
    }

    fn begin_write(&self, titles: &TitleMemory) -> Option<title_calls::Write> {
        match self {
            Self::Write { .. } => Some(titles.begin_flag()),
            Self::Save { .. } => Some(titles.begin_track()),
            Self::Card(call) => call.begin_write(titles),
            _ => None,
        }
    }

    fn prepare(&self, memory: &Memory) {
        if matches!(self, Self::Settle { .. }) {
            memory.titles.settle();
            memory.titles.forget_all();
        }
    }

    fn outlives_the_visit(&self) -> bool {
        match self {
            Self::Read { .. } | Self::Write { .. } | Self::Save { .. } | Self::Settle { .. } => {
                true
            }
            Self::Card(call) => call.is_change(),
            _ => false,
        }
    }

    fn ends_with_the_page(&self) -> bool {
        matches!(self, Self::Read { .. } | Self::Settle { .. })
    }
}
