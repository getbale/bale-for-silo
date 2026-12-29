//! A title's page: what it shows, what it reads and where focus goes (ui-pages.md B.1; behavior-spec.md PM-Series, RT and
//! FR). It reads nothing itself and has no clock: it takes one event at a time and answers with the steps that follow, which
//! its host carries out.
//!
//! Its state is made of parts that are missing, here or failed (`part.rs`). What to read follows from them (`reads.rs`), and so
//! does what is shown: an answer changes a part, never the page around it. That is why the order of the answers makes no
//! difference.

mod draw;
mod events;
mod focus;
mod other_titles;
mod part;
mod picks;
mod questions;
mod reads;
mod returns;
mod seasons;
mod server;
mod writes;

use std::sync::Arc;

use crate::catalog::artwork::WideArtRules;
use crate::catalog::edits;
use crate::catalog::episode_gaps::{EpisodeGap, RailCard};
use crate::catalog::episodes::{playing, suggested};
use crate::catalog::play_episode::PlayEpisode;
use crate::catalog::title::Title;
use crate::catalog::title_json::SectionKind;

use draw::{last_slot, middle_slot};
use focus::Focus;
use other_titles::{Collections, OtherTitles};
use part::Part;
use picks::Picks;
use reads::Reads;
use returns::{Lost, PlayerReturn};
use seasons::{Seasons, Start};
use writes::{Outdated, Writes};

pub use events::{Answer, Event, Extent, Loading, Read, Side, Step, Write};
pub use focus::{CardSpot, Spot};
pub use questions::{CardFacts, Ids, More, MoreAction, MoreRow, Progress, ShownFile, Target};
pub use returns::Played;

#[derive(Debug, Default)]
pub struct TitlePage {
    id: String,
    /// The title with that id. An episode or a season gives way to its series.
    opened: Part<Arc<Title>>,
    series: Part<Arc<Title>>,
    /// The own title of the episode Play plays, None while there is no such episode.
    own: Option<OwnTitle>,
    seasons: Seasons,
    /// The season the page was opened on: its own, or that of the episode or season that gave way to it.
    route_season: Option<i64>,
    /// The hero shows the remembered episode and not the series (PM-Series-10).
    episode_in_hero: bool,
    art: Part<WideArtRules>,
    collections: Part<Option<Collections>>,
    similar: Part<OtherTitles>,
    focus: Focus,
    /// The page's shape until its title is here.
    loading: Loading,
    /// Why there is no title: the server has none.
    not_found: bool,
    /// The last action's failure, which stands in the place of the details line; empty: none.
    alert: String,
    writes: Writes,
    picks: Picks,
    /// Since the titles were read one of them may have played, which moves where it resumes, and the viewer may have chosen
    /// other tracks: no start goes by them.
    are_files_old: bool,
    /// The server may have another state than the page shows.
    outdated: Option<Outdated>,
    is_away: bool,
    /// What a return reads again although it is here or has failed; it stays on screen meanwhile.
    is_art_due: bool,
    are_collections_due: bool,
    lost: Lost,
    player_return: Option<PlayerReturn>,
    reads: Reads,
    /// What has changed since the last step.
    redraw: Option<Extent>,
}

/// It has what the episode's row in its season lacks: the scores, and the files the player and the details line need.
#[derive(Debug)]
struct OwnTitle {
    id: String,
    title: Part<Arc<Title>>,
}

impl TitlePage {
    /// Takes one event and answers with the steps that follow.
    pub fn step(&mut self, event: Event) -> Vec<Step> {
        let mut steps = Vec::new();
        match event {
            Event::Open {
                id,
                kind,
                season,
                episode,
            } => {
                *self = Self {
                    id,
                    route_season: season,
                    episode_in_hero: season.is_some(),
                    loading: Loading::of(kind.as_deref()),
                    picks: self.picks.reopened(),
                    reads: self.reads.forgotten(),
                    ..Self::default()
                };
                if let Some(episode) = episode {
                    self.focus
                        .rest(SectionKind::Episodes, &episode, middle_slot());
                }
                steps.push(Step::State {
                    loading: Some(self.loading),
                    error: None,
                });
            }
            Event::Answer { ask, .. } if self.write_ended(ask, true) => {}
            Event::Answer { ask, .. } if self.save_ended(ask, true, &mut steps) => {}
            Event::Answer { ask, answer } => self.answered(ask, answer, &mut steps),
            Event::Failed { ask, .. } if self.write_ended(ask, false) => {}
            Event::Failed { ask, .. } if self.save_ended(ask, false, &mut steps) => {}
            Event::Failed {
                ask,
                not_found,
                can_pass,
                message,
            } => self.failed(ask, can_pass, not_found, message, &mut steps),
            Event::Focus(to) => self.focus_moved(to),
            Event::Key => self.key_pressed(),
            Event::Rested { tab } if self.focus.is_on_tab(tab) => self.pick_season(tab, false),
            Event::Rested { .. } => {}
            Event::Chosen { tab } => self.pick_season(tab, true),
            Event::Edge { side } => {
                let is_wanted_again = self.seasons.press_on(side);
                self.show_if(is_wanted_again);
            }
            Event::Unfold { item } => self.unfold(&item),
            Event::Info => self.show_series_info(),
            Event::Toggle { flag } => self.toggle(flag, &mut steps),
            Event::ToggleSeason => self.toggle_season(&mut steps),
            Event::Viewer(viewer) => {
                if self.picks.choice.set_viewer(*viewer) {
                    self.show(Extent::Top);
                }
            }
            Event::Pick(pick) => self.pick(&pick, &mut steps),
            Event::PickFile { title, file } => self.pick_file(&title, file, &mut steps),
            Event::Saved { audio, subtitle } => self.saved_in_player(audio, subtitle),
            Event::CardFlags {
                id,
                watchlist,
                favorite,
                played,
                clear_progress,
            } => self.change_card(&edits::Flags {
                content_id: id,
                in_watchlist: watchlist,
                favorite,
                played,
                clear_progress,
            }),
            Event::CardRestore { id } => self.restore_card(&id),
            Event::CardWatched { id } => self.card_watched(&id),
            Event::Alert { text } => self.say(&text),
            Event::ServerBack => self.server_back(&mut steps),
            Event::Left => self.left(),
            Event::Back { changed, played } => self.came_back(changed, played, &mut steps),
        }
        self.settle();
        self.ask(&mut steps);
        steps.extend(self.redraw.take().map(|what| Step::Draw { what }));
        steps
    }

    /// The title the page shows; None while an episode or a season still waits for its series.
    fn title(&self) -> Option<&Arc<Title>> {
        let opened = self.opened.get()?;
        if opened.series_entry().is_none() {
            return Some(opened);
        }
        match &self.series {
            Part::Missing => None,
            Part::Here(series) => Some(series),
            Part::Failed => Some(opened),
        }
    }

    /// To change it. A clone shares its files.
    fn title_mut(&mut self) -> Option<&mut Title> {
        self.title()?;
        let title = match &mut self.series {
            Part::Here(series) => series,
            Part::Missing | Part::Failed => self.opened.get_mut()?,
        };
        Some(Arc::make_mut(title))
    }

    fn other_titles_mut(&mut self) -> impl Iterator<Item = &mut OtherTitles> {
        let collections = self.collections.get_mut().and_then(Option::as_mut);
        let collections = collections.map(|row| &mut row.titles);
        collections.into_iter().chain(self.similar.get_mut())
    }

    /// The series whose seasons and episodes the page shows: its own, or that of a season that stayed.
    fn series_id(&self) -> Option<&str> {
        let title = self.title()?;
        if title.is_series() {
            return Some(&title.content_id);
        }
        let entry = title.series_entry().filter(|_| title.plays_episodes());
        entry.map(|entry| entry.series_id)
    }

    /// The remembered episode, which Play plays on a page of episodes (PM-Series-1).
    fn play_episode(&self) -> Option<PlayEpisode<'_>> {
        let id = self.focus.remembered(SectionKind::Episodes)?;
        if let Some((_, row)) = self.seasons.playing(id) {
            return Some(PlayEpisode::Row(row));
        }
        // Until its season is here.
        let own = self.own.as_ref().filter(|own| own.id == id)?;
        own.title.get().map(|title| PlayEpisode::Own(title))
    }

    fn hero_episode(&self) -> Option<PlayEpisode<'_>> {
        self.play_episode().filter(|_| self.episode_in_hero)
    }

    /// The upcoming or missing episode with focus, which the hero shows meanwhile (PM-Series-11).
    fn hero_gap(&self) -> Option<&EpisodeGap> {
        let (_, card) = self
            .seasons
            .gap_card(self.focus.card_in(SectionKind::Episodes)?)?;
        match card {
            RailCard::Gap(gap) => Some(gap),
            RailCard::Episode(_) | RailCard::Run(_) => None,
        }
    }

    fn show(&mut self, what: Extent) {
        self.redraw = self.redraw.max(Some(what));
    }

    fn show_if(&mut self, has_changed: bool) {
        if has_changed {
            self.show(Extent::All);
        }
    }

    fn focus_moved(&mut self, to: Option<Spot>) {
        match &to {
            Some(Spot::Card(card)) if card.row == SectionKind::Episodes => self.enter_episode(card),
            Some(Spot::Card(card)) => self.focus.remember(card),
            _ => {}
        }
        let gap = |page: &Self| page.hero_gap().map(|gap| gap.content_id.clone());
        let before = gap(self);
        self.focus.moved(to);
        if gap(self) != before {
            self.show(Extent::Top);
        }
    }

    /// An episode with focus is the remembered one, its season is the shown one, and the hero shows it (PM-Series-4 and 10).
    /// Only the top is drawn: focus is moving along the rail.
    fn enter_episode(&mut self, card: &CardSpot) {
        let Some((season, _)) = self.seasons.playing(&card.item) else {
            return self.enter_gap(card);
        };
        let remembered = self.focus.remembered(card.row);
        if remembered != Some(&card.item) || !self.episode_in_hero {
            self.show(Extent::Top);
        }
        self.episode_in_hero = true;
        self.episode_chosen();
        self.focus.remember(card);
        let is_new = self.seasons.enter(season);
        self.show_if(is_new);
    }

    /// Play keeps its episode; the tabs and the rail go with focus as they do for any card.
    fn enter_gap(&mut self, card: &CardSpot) {
        let Some((season, _)) = self.seasons.gap_card(&card.item) else {
            return;
        };
        if !self.episode_in_hero {
            self.show(Extent::Top);
        }
        self.episode_in_hero = true;
        self.episode_chosen();
        self.focus.step_aside(card);
        let is_new = self.seasons.enter(season);
        self.show_if(is_new);
    }

    /// The missing episodes of a run get a card each, the first where the run was.
    fn unfold(&mut self, run: &str) {
        if let Some(first) = self.seasons.unfold(run) {
            self.focus.replace_aside(SectionKind::Episodes, &first);
            self.show(Extent::All);
        }
    }

    fn pick_season(&mut self, number: i64, chosen: bool) {
        if let Some(season) = self.seasons.numbered(number)
            && self.seasons.pick(season, chosen)
        {
            self.player_return = None;
            self.show(Extent::All);
        }
    }

    /// The hero shows the series again, and the season, the rail and Play are those its page would open with now.
    fn show_series_info(&mut self) {
        self.show(Extent::All);
        self.episode_in_hero = false;
        self.route_season = None;
        self.player_return = None;
        if self.seasons.are_missing() {
            self.focus.forget(SectionKind::Episodes);
        } else {
            self.open_season(Start::Suggested);
        }
    }

    fn open_season(&mut self, start: Start) {
        let play_season = self.title().and_then(|title| title.play_season_number);
        self.seasons.open(self.route_season, play_season, start);
    }

    /// Draws the conclusions from what has come: which season is shown, which episode is the remembered one, and whose own
    /// title is wanted.
    fn settle(&mut self) {
        if self.series_id().is_none() {
            return;
        }
        if self.seasons.shown().is_none() {
            self.open_season(Start::Remembered);
        }
        if let Some((season, start)) = self.seasons.settle() {
            self.start_season(season, start);
        }
        self.episode_in_hero |= self.seasons.has_come_to_a_pick();
        self.land();
        self.follow_play_episode();
        // What is still on screen may still get focus, and a return looks for its episode from season to season.
        if self.redraw == Some(Extent::All) && self.player_return.is_none() {
            self.seasons.forget_distant();
        }
    }

    /// The season's episodes are here: the rail rests on one of them, which Play then plays (PM-Series-1 and 4).
    fn start_season(&mut self, season: usize, start: Start) {
        let episodes = self.seasons.rows()[season].episodes.get();
        let episodes = episodes.map_or(&[][..], Vec::as_slice);
        let remembered = || playing(episodes, self.focus.remembered(SectionKind::Episodes)?);
        let first = (!episodes.is_empty()).then_some(0);
        let episode = match start {
            Start::First => first,
            Start::Suggested => suggested(episodes),
            Start::Remembered => remembered().or_else(|| suggested(episodes)),
        };
        let id = episode.map(|at| episodes[at].content_id.clone());
        match id {
            // The rail shows the season from its start, missing episodes included.
            Some(id) if start == Start::First => {
                let slot = self.seasons.gaps_before_first(season).min(last_slot());
                self.focus.rest(SectionKind::Episodes, &id, slot);
            }
            Some(id) => self.focus.rest(SectionKind::Episodes, &id, middle_slot()),
            None => {}
        }
    }

    /// Play's episode goes by the id of its row, and its own title is the one that is wanted.
    fn follow_play_episode(&mut self) {
        let id = self.play_episode().map(|episode| episode.id().to_owned());
        if let Some(id) = &id {
            self.focus.rename(SectionKind::Episodes, id);
        }
        if self.own.as_ref().map(|own| &own.id) != id.as_ref() {
            self.own = id.map(|id| OwnTitle {
                id,
                title: Part::Missing,
            });
        }
    }
}

#[cfg(test)]
mod tests;
