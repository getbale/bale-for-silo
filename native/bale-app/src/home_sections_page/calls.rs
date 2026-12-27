//! What the page asks the server.

use std::sync::Arc;

use bale_core::api::{Api, ApiError};
use bale_core::artwork_settings::ArtworkSettings;
use bale_core::home_layout::{self, HomeLayout, Override, RowChoices, RowPreview};
use bale_core::landing_calls::{self, HomeArguments};
use bale_core::session_memory::Memory;

use crate::page;

/// The layout's read and that of Home's rows ([`page::Call::group`]): another read ends both.
pub const READS: u8 = 0;

/// `visit`: the one a write began in.
#[derive(Debug, PartialEq)]
pub enum Call {
    /// What Home says of its rows. It is asked only when it wasn't read for this viewer yet.
    Previews(HomeArguments),
    Layout,
    /// What Add row offers.
    Choices,
    Save {
        visit: u64,
        overrides: Vec<Override>,
    },
    Reset {
        visit: u64,
    },
}

#[derive(Debug)]
pub enum Answer {
    Previews {
        rows: Arc<[RowPreview]>,
        /// The settings a card's art follows, when Home was asked.
        artwork: Option<ArtworkSettings>,
    },
    Layout(HomeLayout),
    Choices(RowChoices),
    Written,
}

impl page::Call for Call {
    type Answer = Answer;

    fn name(&self) -> &'static str {
        match self {
            Self::Previews(_) => "the previews of Home's rows",
            Self::Layout => "the layout of Home",
            Self::Choices => "the rows to add to Home",
            Self::Save { .. } => "the change of Home's layout",
            Self::Reset { .. } => "the reset of Home's layout",
        }
    }

    fn make(&self, api: Api, memory: &Memory) -> Result<Answer, ApiError> {
        match self {
            Self::Previews(home) => previews(api, memory, home),
            Self::Layout => home_layout::load(api).map(Answer::Layout),
            Self::Choices => {
                home_layout::choices(api).map(|choices| Answer::Choices(choices.sorted()))
            }
            Self::Save { overrides, .. } => {
                home_layout::save(api, overrides).map(|()| Answer::Written)
            }
            Self::Reset { .. } => home_layout::reset(api).map(|()| Answer::Written),
        }
    }

    fn outlives_the_visit(&self) -> bool {
        matches!(self, Self::Save { .. } | Self::Reset { .. })
    }

    fn group(&self) -> Option<u8> {
        matches!(self, Self::Previews(_) | Self::Layout).then_some(READS)
    }

    #[cfg(any(test, feature = "debug-probes"))]
    fn empty_answer(&self) -> Option<Answer> {
        match self {
            Self::Previews(_) => Some(Answer::Previews {
                rows: Arc::default(),
                artwork: None,
            }),
            Self::Layout => Some(Answer::Layout(HomeLayout {
                rows: Vec::new(),
                saved: Vec::new(),
            })),
            _ => None,
        }
    }
}

fn previews(api: Api, memory: &Memory, home: &HomeArguments) -> Result<Answer, ApiError> {
    let viewer = memory.settings.viewer();
    if let Some(rows) = memory.home_previews.of(viewer) {
        let artwork = None;
        return Ok(Answer::Previews { rows, artwork });
    }
    let read = landing_calls::home_for_a_page(api, memory, home)?;
    Ok(Answer::Previews {
        rows: memory.home_previews.of(viewer).unwrap_or_default(),
        artwork: read.facts.artwork,
    })
}
