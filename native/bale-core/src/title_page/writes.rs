//! What the viewer changes: the title's flags, the shown season's Watched, and what the card menu does to a card. The page's
//! own writes run one at a time; each shows at once and goes back when the server refuses it. After a Watched write the
//! server's new state takes the place of what the page holds, nothing cleared.

use std::sync::Arc;

use super::TitlePage;
use super::events::{Extent, Read, Step, Write};
use super::part::Part;
use crate::catalog::TitleState;
use crate::catalog::edits;
use crate::catalog::title::{Flag, Title};
use crate::catalog::title_json::SectionKind;

const REFUSED: &str = "Couldn't update that. Try again.";

/// Why the page may show an older state than the server has. Only the viewer's own write tells of a failed re-read: a
/// return leaves the page as it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Outdated {
    ByReturn,
    ByWrite,
}

#[derive(Debug, Default)]
pub struct Writes {
    running: Option<Running>,
    /// The title's flags whose writes the re-read under way may have missed.
    newer: Vec<Flag>,
}

#[derive(Debug)]
struct Running {
    ask: u32,
    write: Write,
    of_title: bool,
}

impl Writes {
    /// The state is read from now on.
    pub fn state_asked(&mut self) {
        let running = self.running.iter().filter(|running| running.of_title);
        self.newer = running.map(|running| running.write.flag).collect();
    }
}

impl TitlePage {
    /// Does nothing while another write runs.
    pub(super) fn toggle(&mut self, flag: Flag, steps: &mut Vec<Step>) {
        if self.writes.running.is_some() {
            return;
        }
        let Some(title) = self.title_mut() else {
            return;
        };
        let on = !title.flags.get(flag);
        title.flags.set(flag, on);
        let id = title.content_id.clone();
        self.writes.newer.push(flag);
        self.write(Write { id, flag, on }, true, steps);
    }

    /// One write for the whole season. Its cards follow with the re-read.
    pub(super) fn toggle_season(&mut self, steps: &mut Vec<Step>) {
        let shown = self.seasons.shown();
        let season = shown.map(|at| &self.seasons.rows()[at].season);
        let season = season.filter(|season| !season.content_id.is_empty());
        if self.writes.running.is_none()
            && let Some(season) = season
        {
            let write = Write {
                id: season.content_id.clone(),
                flag: Flag::Watched,
                on: !season.played,
            };
            self.write(write, false, steps);
        }
    }

    fn write(&mut self, write: Write, of_title: bool, steps: &mut Vec<Step>) {
        self.say("");
        self.show(Extent::Top);
        let ask = self.reads.number();
        steps.push(Step::Write {
            ask,
            write: write.clone(),
        });
        self.writes.running = Some(Running {
            ask,
            write,
            of_title,
        });
    }

    /// The server took the write with this number, or refused it. False when there is none.
    pub(super) fn write_ended(&mut self, ask: u32, is_taken: bool) -> bool {
        let running = &mut self.writes.running;
        let Some(ended) = running.take_if(|running| running.ask == ask) else {
            return false;
        };
        let Write { flag, on, .. } = ended.write;
        if !is_taken {
            if ended.of_title
                && let Some(title) = self.title_mut()
            {
                title.flags.set(flag, !on);
            }
            self.say(REFUSED);
            self.show(Extent::Top);
        } else if flag == Flag::Watched {
            self.is_outdated(Outdated::ByWrite);
        }
        true
    }

    /// Shows a failure in the place of the details line, until the next action starts: then the text is empty.
    pub(super) fn say(&mut self, alert: &str) {
        if self.alert != alert {
            alert.clone_into(&mut self.alert);
            self.show(Extent::Top);
        }
    }

    /// The card menu's change, on every row that has the card. Its failure shows in the menu.
    pub(super) fn change_card(&mut self, edit: &edits::Flags) {
        self.say("");
        let mut is_here = false;
        if edit.clear_progress {
            is_here |= self.seasons.mark(&edit.content_id, edit.played);
        }
        for titles in self.other_titles_mut() {
            is_here |= titles.change(edit);
        }
        self.show_if(is_here);
    }

    pub(super) fn restore_card(&mut self, id: &str) {
        let mut is_here = self.seasons.restore(id);
        for titles in self.other_titles_mut() {
            is_here |= titles.restore(id);
        }
        self.show_if(is_here);
    }

    /// What the page shows of another title says nothing about this one.
    pub(super) fn card_watched(&mut self, id: &str) {
        if self.seasons.knows(id) {
            self.is_outdated(Outdated::ByWrite);
        }
    }

    /// The state is read again, and so is what is being read: its answer may be from before the change.
    pub(super) fn is_outdated(&mut self, by: Outdated) {
        self.reads.drop_watched();
        self.outdated = self.outdated.max(Some(by));
    }

    pub(super) fn state_read(&self, title: &Title) -> Read {
        let playing = self.play_episode();
        Read::State {
            id: title.content_id.clone(),
            series: self.series_id().map(str::to_owned),
            playing: playing.map(|episode| episode.id().to_owned()),
            seasons: self.seasons.loaded_numbers(),
        }
    }

    /// Puts the server's state in the place of the shown one, all of it in one drawing. `playing`: the episode whose own
    /// title was asked for; Play may have another one by now. The tracks are only taken after a return: else those that the
    /// viewer has chosen here may be newer.
    pub(super) fn take_state(&mut self, playing: Option<&str>, state: &TitleState) {
        self.outdated = None;
        let newer = std::mem::take(&mut self.writes.newer);
        let are_files_old = std::mem::take(&mut self.are_files_old);
        if let Some(title) = self.title_mut() {
            title.take_watched(&state.title, &newer);
            if are_files_old {
                title.take_tracks(&state.title);
            }
        }
        let own = self
            .own
            .as_mut()
            .filter(|own| Some(own.id.as_str()) == playing);
        if let Some((own, read)) = own.zip(state.playing.as_ref()) {
            match own.title.get_mut() {
                Some(title) => {
                    let title = Arc::make_mut(title);
                    title.take_watched(read, &[]);
                    if are_files_old {
                        title.take_tracks(read);
                    }
                }
                None => own.title = Part::Here(Arc::clone(read)),
            }
        }
        self.take_episodes(state);
        let has_episodes = self.series_id().is_some();
        self.show(if has_episodes {
            Extent::All
        } else {
            Extent::Top
        });
    }

    /// When the remembered episode is gone, the one in its place is remembered (RT-4).
    fn take_episodes(&mut self, state: &TitleState) {
        let remembered = self.focus.remembered(SectionKind::Episodes);
        let place = remembered.and_then(|id| self.seasons.place_of(id));
        self.seasons.take_watched(state);
        let Some((season, column)) = place else {
            return;
        };
        let episodes = self.seasons.rows()[season].episodes.get();
        let episodes = episodes.map_or(&[][..], Vec::as_slice);
        let is_gone = remembered.is_some_and(|id| self.seasons.playing(id).is_none());
        let next = episodes.get(column).or(episodes.last());
        if let Some(next) = next.filter(|_| is_gone) {
            let next = next.content_id.clone();
            self.focus.rename(SectionKind::Episodes, &next);
        }
    }

    pub(super) fn state_failed(&mut self) {
        let by = self.outdated.take();
        if by == Some(Outdated::ByWrite) {
            let has_episodes = self.title().is_some_and(|title| title.plays_episodes());
            self.say(if has_episodes {
                "Updated, but couldn't refresh episodes. Try again."
            } else {
                "Updated, but couldn't refresh this title. Try again."
            });
        }
    }
}
