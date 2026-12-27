//! The Options shelf (docs/ui/ui-components.md §B.3 item 5): tabs over one row of pills or chapters, or over the pages of
//! the playback's figures. It covers the controls, and the bar runs on under it.

mod content;
mod moves;

use std::collections::VecDeque;
use std::path::PathBuf;

use bale_core::catalog::address::Address;
use bale_core::playback_stats::rows::{ShelfArgs, official_sections, shelf_pages};
use bale_core::viewer_settings::NextEpisodeMode;
use ui::shelf::Shelf as Drawn;

use super::calls::Call;
use super::focus::{Focus, Move};
use super::request::{Picture, Request, Step};
use super::tracks::{Kind, TrackRow};
use super::{Cx, PlayerFace};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Info,
    Stats,
    Video,
    Audio,
    Subtitles,
    Chapters,
}

impl Tab {
    pub fn name(self) -> &'static str {
        match self {
            Self::Info => "Info",
            Self::Stats => "Stats",
            Self::Video => "Video",
            Self::Audio => "Audio",
            Self::Subtitles => "Subtitles",
            Self::Chapters => "Chapters",
        }
    }

    /// The button of the controls that opens it, and has the focus again afterwards.
    fn opener(self) -> &'static str {
        match self {
            Self::Audio => "audio",
            Self::Subtitles => "subtitles",
            _ => "options",
        }
    }
}

/// A page of the playback's figures: names and values.
type Page = Vec<(String, String)>;

#[derive(Default)]
pub struct OptionsShelf {
    is_open: bool,
    /// It opens once the host has said what the playback's figures are: they decide whether there is a tab for them.
    waits_for_figures: bool,
    opener: &'static str,
    tabs: Vec<Tab>,
    tab: Tab,
    /// The focused one of the tab's row; None: the tab itself, or the figures.
    item: Option<usize>,
    is_on_figures: bool,
    page: usize,
    pages: Vec<Page>,
    audio: Vec<TrackRow>,
    subtitles: Vec<TrackRow>,
    /// Something of it may look different.
    is_outdated: bool,
    drawn: Option<Drawn>,
    /// Counts the shelves, so that a picture for an earlier one does nothing.
    count: u32,
    /// The chapters' pictures come one after another. None: nobody has looked at the chapters yet.
    pictures: Option<VecDeque<(usize, Address)>>,
}

impl OptionsShelf {
    pub fn is_open(&self) -> bool {
        self.is_open
    }

    /// Something of it may look different: the entry into the face that did this draws it at its end.
    pub fn outdate(&mut self) {
        self.is_outdated = true;
    }

    fn tracks(&self) -> Option<&[TrackRow]> {
        match self.tab {
            Tab::Audio => Some(&self.audio),
            Tab::Subtitles => Some(&self.subtitles),
            _ => None,
        }
    }
}

impl PlayerFace {
    pub(super) fn open_shelf(&mut self, tab: Tab, cx: &mut Cx) {
        let has_plan = self.attempt.as_ref().is_some_and(|a| a.playing.is_some());
        let can_open = cx.facts.is_open() && cx.facts.has_attempt() && has_plan;
        if !can_open || !self.ensure_layer(true, cx) {
            return;
        }
        self.focus = Focus::None;
        self.controls.put_away();
        self.feedback.hide();
        self.shelf = OptionsShelf {
            is_open: true,
            waits_for_figures: true,
            opener: tab.opener(),
            tab,
            count: self.shelf.count + 1,
            is_outdated: true,
            ..OptionsShelf::default()
        };
        self.fill_track_rows();
        if self.shelf.tracks().is_some() {
            self.move_in_shelf(Move::Down);
        }
        self.show_host(true, cx);
        self.let_host_focus(true, cx);
        self.send_controls(cx);
        cx.drawing.set_active(true);
        cx.drawing.show_controls(true);
        self.update_controls(true, cx);
        cx.ask(Request::ReadFigures);
        cx.ask(Request::FocusHost);
    }

    /// The figures of the playback, which the host reads: as the shelf opens, and then every second.
    pub(super) fn take_figures(&mut self, figures: Option<&ShelfArgs>) {
        let shelf = &mut self.shelf;
        if !shelf.is_open {
            return;
        }
        let pages = figures.map(shelf_pages).unwrap_or_default();
        let row = |row: bale_core::playback_stats::rows::Row| (row.label.to_owned(), row.value);
        let pages = pages
            .into_iter()
            .map(|page| page.into_iter().map(row).collect());
        shelf.pages = pages.collect();
        shelf.page = shelf.page.min(shelf.pages.len().saturating_sub(1));
        shelf.is_outdated = true;
        if std::mem::take(&mut shelf.waits_for_figures) {
            let has_figures = figures.is_some_and(|all| !official_sections(&all.stats).is_empty());
            self.shelf.tabs = self.visible_tabs(has_figures);
        }
    }

    /// Info and Video are always there; the others while they have something to show.
    fn visible_tabs(&self, has_figures: bool) -> Vec<Tab> {
        let shelf = &self.shelf;
        let has_track = |rows: &[TrackRow]| rows.iter().any(TrackRow::is_track);
        // Off alone is worth a tab only for the button that asked for it.
        let is_asked = shelf.tab == Tab::Subtitles && !shelf.subtitles.is_empty();
        let tabs = [
            (Tab::Info, true),
            (Tab::Stats, has_figures),
            (Tab::Video, true),
            (Tab::Audio, has_track(&shelf.audio)),
            (Tab::Subtitles, is_asked || has_track(&shelf.subtitles)),
            (Tab::Chapters, !self.chapters().is_empty()),
        ];
        let shown = tabs.into_iter().filter(|(_, is_shown)| *is_shown);
        shown.map(|(tab, _)| tab).collect()
    }

    pub(super) fn fill_track_rows(&mut self) {
        self.shelf.audio = self.track_rows(Kind::Audio);
        self.shelf.subtitles = self.track_rows(Kind::Subtitles);
        let count = self.shelf.tracks().map(<[TrackRow]>::len);
        let shelf = &mut self.shelf;
        if count.is_some_and(|count| shelf.item.is_some_and(|item| item >= count)) {
            shelf.item = None;
        }
        shelf.is_outdated = true;
    }

    /// Back to the controls, on the button that it came from.
    pub(super) fn close_shelf(&mut self, cx: &mut Cx) {
        if !self.shelf.is_open {
            return;
        }
        self.put_shelf_away(cx);
        self.show_controls(self.shelf.opener, cx);
    }

    /// Without the controls coming back, they go with it.
    pub(super) fn put_shelf_away(&mut self, cx: &mut Cx) {
        if !self.shelf.is_open {
            return;
        }
        self.shelf.is_open = false;
        if self.shelf.drawn.take().is_some() && cx.drawing.is_open() {
            cx.drawing.set_shelf(None);
        }
        if !self.controls.is_visible() {
            self.take_controls_down(cx);
        }
    }

    /// False: not a key of the shelf.
    pub(super) fn shelf_key(&mut self, key: Move, is_repeat: bool, cx: &mut Cx) -> bool {
        if key != Move::Choose {
            self.move_in_shelf(key);
        } else if !is_repeat {
            self.choose_in_shelf(cx);
        }
        true
    }

    fn choose_in_shelf(&mut self, cx: &mut Cx) {
        let Some(item) = self.shelf.item else {
            return;
        };
        match self.shelf.tab {
            Tab::Video => self.switch_auto_play(cx),
            Tab::Chapters => {
                let chapters = self.chapters();
                let Some(start) = chapters.get(item).and_then(|c| c.start_seconds) else {
                    return;
                };
                self.close_shelf(cx);
                self.seek_to(start, cx);
            }
            tab => {
                let row = self.shelf.tracks().and_then(|rows| rows.get(item));
                let Some(row) = row.filter(|row| row.is_enabled) else {
                    return;
                };
                cx.ask(if tab == Tab::Audio {
                    Request::PickAudio(row.index)
                } else {
                    Request::PickSubtitle(row.index)
                });
            }
        }
    }

    /// "Auto-play next" (TvPlayerHud.kt): Next episode between Auto-play and Ask, for this device and for the card that is up.
    /// From Off it goes to Auto-play.
    fn switch_auto_play(&mut self, cx: &mut Cx) {
        let Some(attempt) = self.attempt.as_ref().map(|attempt| attempt.number) else {
            return;
        };
        if !cx.facts.is_open() || !cx.facts.has_attempt() || self.opened.is_debug_url {
            return;
        }
        let mode = if self.up_next.plays_by_itself() {
            NextEpisodeMode::Ask
        } else {
            NextEpisodeMode::AutoPlay
        };
        self.apply_next_episode(mode, cx);
        cx.step(Step::Call(Call::SaveMode {
            attempt,
            viewer: self.settings.viewer,
            mode,
        }));
    }

    /// At the end of every entry into the face.
    pub(super) fn draw_shelf(&mut self, cx: &mut Cx) {
        let shelf = &self.shelf;
        if !shelf.is_open || shelf.waits_for_figures || !shelf.is_outdated {
            return;
        }
        if !cx.drawing.is_open() {
            return self.put_shelf_away(cx);
        }
        self.shelf.is_outdated = false;
        let shelf = self.shelf_to_draw(&cx.facts);
        if self.shelf.drawn.as_ref() == Some(&shelf) {
            return;
        }
        cx.drawing.set_shelf(Some(shelf.clone()));
        self.shelf.drawn = Some(shelf);
        let name = self.focused_name();
        if self.announced != name {
            self.announce(name, cx);
        }
        if self.shelf.tab == Tab::Chapters && self.shelf.pictures.is_none() {
            self.shelf.pictures = Some(self.chapter_pictures());
            self.ask_for_chapter_picture(cx);
        }
    }

    fn ask_for_chapter_picture(&mut self, cx: &mut Cx) {
        let shelf = self.shelf.count;
        let waiting = self.shelf.pictures.as_mut();
        if let Some((index, address)) = waiting.and_then(VecDeque::pop_front) {
            cx.step(Step::Picture(Picture::Chapter { shelf, index }, address));
        }
    }

    pub(super) fn show_chapter_picture(
        &mut self,
        shelf: u32,
        index: usize,
        file: Option<PathBuf>,
        cx: &mut Cx,
    ) {
        if self.shelf.count != shelf || !self.shelf.is_open || !cx.drawing.is_open() {
            return;
        }
        cx.drawing.set_shelf_picture(&index.to_string(), file);
        self.ask_for_chapter_picture(cx);
    }
}
