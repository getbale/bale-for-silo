//! Which file, audio and subtitles Play starts (`title_choice.rs`), as this page shows and changes it. A pick applies at once
//! and stays, also when the server refuses it. A track is saved, beside whatever else the page writes, and then the title is
//! read again for its tracks. The viewer's last pick of a track is the one that counts: how an older one ends says nothing
//! any more.

use std::sync::Arc;

use super::TitlePage;
use super::events::{Extent, Read, Step};
use super::part::Part;
use crate::catalog::title::Title;
use crate::title_choice::{Launch, Pick, Picked, TitleChoice, owner_id};
use crate::track_preferences::PlayerTrackChoiceReturn;

const NOT_SAVED: &str = "Couldn't save that playback choice. Try again.";
const NOT_READ: &str = "Saved, but couldn't refresh playback choices. Try again.";

/// What the page holds for its picks.
#[derive(Debug, Default)]
pub struct Picks {
    pub choice: TitleChoice,
    /// The title whose rows the last opened selector showed. A pick is one of them, also when the title was read again
    /// meanwhile.
    menu_of: Option<Arc<Title>>,
    saving: Option<Saving>,
}

/// The track on its way to the server.
#[derive(Debug)]
struct Saving {
    ask: u32,
    title_id: String,
}

/// What the hero and the buttons say of the choice.
#[derive(Debug)]
pub struct Said {
    /// The details line after the credit: "English 5.1 · Subtitles off · 4K".
    pub details: String,
    /// Play may resume at the saved position.
    pub is_same_clock: bool,
}

impl Picks {
    /// The page is opened again: what was picked and what Auto goes by stay.
    pub fn reopened(&mut self) -> Self {
        Self {
            choice: std::mem::take(&mut self.choice),
            ..Self::default()
        }
    }

    /// A selector shows the rows of this title.
    pub fn opened(&mut self, title: Arc<Title>) {
        self.menu_of = Some(title);
    }
}

impl TitlePage {
    /// What Play plays, with its files: an episode once its own title is here, and never the files of its series.
    pub(super) fn playable(&self) -> Option<&Arc<Title>> {
        let title = self.title()?;
        if !title.plays_episodes() {
            return Some(title);
        }
        let own = self.own.as_ref()?;
        own.title.get().filter(|title| title.content_id == own.id)
    }

    pub(super) fn said(&mut self) -> Option<Said> {
        let title = Arc::clone(self.title()?);
        let playable = self.playable().cloned();
        // Until then the line stays that of what Play played before.
        let is_play_to_come = match (&self.own, self.series_id()) {
            (Some(own), _) => own.title.is_missing(),
            (None, Some(_)) => self.seasons.is_loading(),
            (None, None) => false,
        };
        let choice = &mut self.picks.choice;
        let values = choice.values(&title, playable.as_deref(), is_play_to_come);
        Some(Said {
            details: values.map_or_else(String::new, |values| values.details_line()),
            is_same_clock: playable.is_none_or(|title| !choice.of(&title).starts_over()),
        })
    }

    /// The viewer chose a row of the open selector.
    pub(super) fn pick(&mut self, pick: &Pick, steps: &mut Vec<Step>) {
        let menu_of = self.picks.menu_of.take();
        let Some(plays) = self.playable().cloned() else {
            return;
        };
        match menu_of {
            Some(title) if title.content_id != plays.content_id => {}
            Some(title) => self.pick_of(&title, pick, steps),
            None => self.pick_of(&plays, pick, steps),
        }
    }

    /// A file of the title that was `read` anew for it.
    pub(super) fn pick_file(&mut self, read: &Arc<Title>, file: String, steps: &mut Vec<Step>) {
        self.picks.menu_of = None;
        self.take_tracks(read);
        self.take_position(read);
        if let Some(plays) = self.playable().cloned() {
            self.pick_of(&plays, &Pick::Version { file: Some(file) }, steps);
        }
    }

    fn pick_of(&mut self, title: &Arc<Title>, pick: &Pick, steps: &mut Vec<Step>) {
        self.say("");
        self.show(Extent::Top);
        match self.picks.choice.pick(title, pick) {
            Picked::Kept => {}
            Picked::Track(write) => {
                self.drop_older_pick();
                let title_id = title.content_id.clone();
                let Some(write) = write else {
                    steps.push(self.reads.start(Read::Tracks { id: title_id }));
                    return;
                };
                let ask = self.reads.number();
                self.picks.saving = Some(Saving { ask, title_id });
                steps.push(Step::Save { ask, write });
            }
            Picked::Refused => {
                self.drop_older_pick();
                self.say(NOT_SAVED);
            }
        }
    }

    fn drop_older_pick(&mut self) {
        self.picks.saving = None;
        self.reads.drop_tracks();
    }

    /// The server took the choice with this number, or refused it. False when it isn't the last one.
    pub(super) fn save_ended(&mut self, ask: u32, is_taken: bool, steps: &mut Vec<Step>) -> bool {
        let Some(saved) = self.picks.saving.take_if(|saving| saving.ask == ask) else {
            return false;
        };
        if is_taken {
            let id = saved.title_id;
            steps.push(self.reads.start(Read::Tracks { id }));
        } else {
            self.say(NOT_SAVED);
        }
        true
    }

    /// Play's episode is what was read now. The page's own title takes the files and the tracks alone: its flags may have
    /// changed since.
    pub(super) fn take_tracks(&mut self, read: &Arc<Title>) {
        self.are_files_old = false;
        let own = self.own.as_mut().filter(|own| own.id == read.content_id);
        if let Some(own) = own {
            own.title = Part::Here(Arc::clone(read));
        } else if let Some(title) = self.title_mut()
            && title.content_id == read.content_id
        {
            title.take_tracks(read);
        }
        self.show(Extent::Top);
    }

    fn take_position(&mut self, read: &Title) {
        if let Some(title) = self.title_mut()
            && title.content_id == read.content_id
        {
            title.playback_position_seconds = read.playback_position_seconds;
        }
    }

    pub(super) fn tracks_failed(&mut self) {
        self.say(NOT_READ);
    }

    /// The server has the picks of these kinds, or something newer that was picked in the player.
    pub(super) fn saved_in_player(&mut self, audio: bool, subtitle: bool) {
        let Some(title) = self.title() else {
            return;
        };
        let saved = PlayerTrackChoiceReturn {
            owner_id: owner_id(title),
            audio,
            subtitle,
        };
        self.picks.choice.forget_tracks(&saved);
        self.show(Extent::Top);
    }

    /// The title with this id, to start the player with. `None` when the page lacks it, and also after a return that may
    /// have changed it, until it has been read again.
    pub fn title_to_start(&self, id: &str) -> Option<&Arc<Title>> {
        let own = self.own.as_ref().and_then(|own| own.title.get());
        let titles = self.title().into_iter().chain(own);
        let mut titles = titles.filter(|_| !self.are_files_old);
        titles.find(|title| title.content_id == id)
    }

    /// How a start of this title goes.
    pub fn launch(&mut self, title: &Title) -> Launch {
        self.picks.choice.of(title).launch()
    }
}
