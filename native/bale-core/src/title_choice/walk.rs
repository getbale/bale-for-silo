//! Debug only: a viewer's walk through the choice, for the tests that compare every step with the C# rules.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use serde_json::value::RawValue;

use super::{Pick, Picked, TitleChoice, TrackWrite, Viewer};
use crate::catalog::title::Title;
use crate::formatting::options::{SelectorKind, SelectorOption, SelectorStates};
use crate::formatting::summary::Summary;
use crate::track_preferences::PlayerTrackChoiceReturn;

#[derive(Deserialize)]
pub struct Walk {
    /// The server's answers, which the steps name by their place.
    titles: Vec<Box<RawValue>>,
    steps: Vec<Step>,
}

#[derive(Deserialize)]
#[serde(tag = "step", rename_all = "snake_case")]
enum Step {
    Viewer(Box<Viewer>),
    /// The page shows other titles, or the same ones read again.
    Show(Shown),
    /// On the title that plays.
    Pick(Pick),
    Saved(PlayerTrackChoiceReturn),
}

#[derive(Clone, Copy, Default, Deserialize)]
struct Shown {
    page: usize,
    playable: Option<usize>,
    transitioning: bool,
}

/// What the page says after a step.
#[derive(Default, Serialize)]
pub struct State {
    line: String,
    values: Option<Summary>,
    selectors: SelectorStates,
    /// Version, Audio, Subtitles and Edition; `None` for one that can't open.
    menus: [Option<Vec<SelectorOption>>; 4],
    launch: Value,
    /// What the pick has the server keep.
    write: Option<Box<TrackWrite>>,
    /// The pick has the title read again.
    is_read_again: bool,
    is_refused: bool,
}

pub fn walk(walk: Walk) -> Result<Vec<State>, &'static str> {
    let read = |answer: &RawValue| Title::read(answer.get().as_bytes(), "https://server.example");
    let titles = walk.titles.iter().map(|answer| read(answer));
    let titles = titles.collect::<Result<Vec<_>, _>>();
    let titles = titles.map_err(|_| "walk: a title that can't be read")?;
    let mut choice = TitleChoice::default();
    let mut shown = Shown::default();
    let mut states = Vec::with_capacity(walk.steps.len());
    for step in walk.steps {
        let mut picked = Picked::Kept;
        match step {
            Step::Viewer(viewer) => choice.set_viewer(*viewer),
            Step::Show(titles) => shown = titles,
            Step::Pick(pick) => {
                if let Some(title) = shown.playable {
                    picked = choice.pick(&titles[title], &pick);
                }
            }
            Step::Saved(saved) => choice.forget_tracks(&saved),
        }
        states.push(state(&mut choice, &titles, shown, picked));
    }
    Ok(states)
}

fn state(choice: &mut TitleChoice, titles: &[Title], shown: Shown, picked: Picked) -> State {
    let playable = shown.playable.map(|title| &titles[title]);
    let values = choice.values(&titles[shown.page], playable, shown.transitioning);
    let mut state = State {
        line: values
            .as_ref()
            .map(Summary::details_line)
            .unwrap_or_default(),
        values,
        is_read_again: matches!(picked, Picked::Track(_)),
        is_refused: picked == Picked::Refused,
        ..State::default()
    };
    if let Picked::Track(write) = picked {
        state.write = write;
    }
    if let Some(title) = playable {
        let chosen = choice.of(title);
        state.selectors = chosen.selectors();
        state.menus = [
            SelectorKind::Version,
            SelectorKind::Audio,
            SelectorKind::Subtitles,
            SelectorKind::Edition,
        ]
        .map(|kind| chosen.menu(kind));
        state.launch = serde_json::to_value(chosen.launch()).unwrap_or_default();
    }
    state
}
