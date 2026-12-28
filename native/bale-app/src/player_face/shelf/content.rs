//! What the shelf shows, as its model for the drawing.

use std::collections::VecDeque;

use bale_core::catalog::address::Address;
use bale_core::catalog::address::Resolver;
use bale_core::models::VersionChapter;
use bale_core::playback_stats::options_facts::options_facts;
use ui::shelf::{Content, Info, Pill, Pills, Shelf, Stats, Tile};

use super::{PlayerFace, Tab};
use crate::player_face::facts::Facts;
use crate::player_face::texts::{self, Clocks};

/// "‹ 2 / 3 ›"
fn page_label(page: usize, pages: usize) -> String {
    format!("‹ {} / {pages} ›", page + 1)
}

fn on_or_off(is_on: bool) -> &'static str {
    if is_on { "On" } else { "Off" }
}

impl PlayerFace {
    /// Those of the file that plays whose place is known, in their order.
    pub(super) fn chapters(&self) -> Vec<&VersionChapter> {
        let file = self.playing_file();
        let chapters = file.and_then(|file| file.chapters.as_ref());
        let start = |chapter: &VersionChapter| chapter.start_seconds.unwrap_or(f64::NAN);
        let is_placed = |chapter: &&VersionChapter| {
            let start = start(chapter);
            start.is_finite() && start >= 0.0
        };
        let mut chapters: Vec<_> = chapters.into_iter().flatten().filter(is_placed).collect();
        chapters.sort_by(|a, b| start(a).total_cmp(&start(b)));
        chapters
    }

    pub(super) fn chapter_pictures(&self) -> VecDeque<(usize, Address)> {
        let resolver = Resolver::new(&self.console.server);
        let chapters = self.chapters().into_iter().enumerate();
        let address = |chapter: &VersionChapter| {
            let url = chapter.thumbnail_url.as_deref();
            resolver.resolve(url.filter(|url| !url.trim().is_empty()))
        };
        chapters
            .filter_map(|(index, chapter)| Some((index, address(chapter)?)))
            .collect()
    }

    pub(super) fn shelf_to_draw(&mut self, facts: &Facts) -> Shelf {
        let shelf = &mut self.shelf;
        if shelf.tab != Tab::Stats {
            shelf.is_on_figures = false;
        }
        let shelf = &self.shelf;
        let names = shelf.tabs.iter().map(|tab| tab.name().to_uppercase());
        let place = shelf.tabs.iter().position(|tab| *tab == shelf.tab);
        Shelf {
            opener: shelf.opener.to_owned(),
            tabs: names.collect(),
            tab: place.unwrap_or(0),
            on_tab: shelf.item.is_none() && !shelf.is_on_figures,
            item: shelf.item.or(shelf.is_on_figures.then_some(0)),
            content: self.content(facts),
        }
    }

    fn content(&self, facts: &Facts) -> Content {
        let shelf = &self.shelf;
        match shelf.tab {
            Tab::Info => self.info(facts).map_or(Content::Empty, Content::Info),
            Tab::Stats => {
                let pages = shelf.pages.len().max(1);
                Content::Stats(Stats {
                    rows: shelf.pages.get(shelf.page).cloned().unwrap_or_default(),
                    page: shelf.page,
                    pages,
                    label: page_label(shelf.page, pages),
                })
            }
            Tab::Video => Content::Pills(Pills {
                items: vec![Pill {
                    label: format!(
                        "Auto-play next · {}",
                        on_or_off(self.up_next.plays_by_itself())
                    ),
                    selected: true,
                    enabled: !self.opened.is_debug_url,
                }],
                hint: "Plays the next episode when this one ends".to_owned(),
            }),
            Tab::Audio | Tab::Subtitles => {
                let rows = shelf.tracks().unwrap_or_default().iter();
                let pill = |row: &super::TrackRow| Pill {
                    label: row.label(),
                    selected: row.is_selected,
                    enabled: row.is_enabled,
                };
                Content::Pills(Pills {
                    items: rows.map(pill).collect(),
                    hint: String::new(),
                })
            }
            Tab::Chapters => {
                let has_hours = facts.length().is_some_and(|length| length >= 3600.0);
                let chapters = self.chapters().into_iter().enumerate();
                let tile = |(index, chapter): (usize, &VersionChapter)| {
                    let start = texts::whole(chapter.start_seconds.unwrap_or(0.0));
                    let start = texts::clock(start, has_hours);
                    Tile {
                        caption: format!("{:02} · {start}", index + 1),
                        key: index.to_string(),
                    }
                };
                Content::Chapters(chapters.map(tile).collect())
            }
        }
    }

    fn info(&self, facts: &Facts) -> Option<Info> {
        let plan = &self.attempt.as_ref()?.playing.as_ref()?.plan;
        let length = facts.length();
        let length = length.map(|length| texts::clock(texts::whole(length), length >= 3600.0));
        let subtitles = self.shelf.subtitles.iter().find(|row| row.is_selected);
        let subtitles = subtitles.map(super::TrackRow::name);
        let ends = Clocks::at(facts.position, facts, true).ends;
        let title = &self.opened.title;
        Some(Info {
            eyebrow: texts::eyebrow(title, self.opened.episode_number_end),
            title: texts::headline(title).to_owned(),
            facts: options_facts(plan, length, subtitles, self.playing_audio()),
            ends: ends.map_or(String::new(), |ends| {
                format!("Ends at {}", texts::day_time(ends, &self.console.clock))
            }),
        })
    }

    /// What Narrator says of the shelf's focus.
    pub(super) fn focused_name(&self) -> String {
        let shelf = &self.shelf;
        let Some(item) = shelf.item else {
            return if shelf.is_on_figures {
                page_label(shelf.page, shelf.pages.len())
            } else {
                shelf.tab.name().to_owned()
            };
        };
        if shelf.tab == Tab::Video {
            let state = on_or_off(self.up_next.plays_by_itself());
            return format!("Auto-play next {state}");
        }
        if let Some(track) = shelf.tracks().and_then(|rows| rows.get(item)) {
            return track.spoken_name();
        }
        let title = |chapter: &&VersionChapter| chapter.title.clone();
        let title = self.chapters().get(item).and_then(title);
        title.unwrap_or_else(|| format!("Chapter {}", item + 1))
    }
}
