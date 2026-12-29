//! A season's episodes that no file is here for, among the ones that are (behavior-spec.md PM-Series-11), and what their
//! cards say (ui-components.md "Upcoming and missing episodes"). The server names them with their air dates; which of them
//! are upcoming and which are missing follows from the viewer's date.

use std::collections::{BTreeSet, HashSet};
use std::sync::Arc;

use super::address::{Address, Resolver};
use super::episodes::{Episode, synopsis};
use super::metadata::{join, long_date, short_date, short_day};
use super::wire::{self, Date};
use crate::region_formats::Grouping;

/// So many missing episodes in a row keep a card each.
const LOOSE: usize = 3;

#[derive(Debug)]
pub struct EpisodeGap {
    pub content_id: String,
    pub title: String,
    pub overview: Option<String>,
    /// Its own: what the server offers for one without is its series' art.
    pub still_url: Option<Address>,
    number: i64,
    air_date: Date,
}

/// By number. One without a number or a date has no place in the rail.
pub fn episode_gaps(answer: wire::Episodes, resolver: &Resolver) -> Vec<EpisodeGap> {
    let mut known = HashSet::new();
    let gaps = answer.items.into_iter().flatten();
    let gaps = gaps.filter_map(|item| {
        let still = item
            .still_url
            .filter(|_| item.still_is_episode_still != Some(false));
        Some(EpisodeGap {
            content_id: item.content_id.filter(|id| known.insert(id.clone()))?,
            title: item.title.unwrap_or_default(),
            overview: item.overview,
            still_url: resolver.resolve(still.as_deref()),
            number: item.episode_number.filter(|&number| number > 0)?,
            air_date: item.air_date?,
        })
    });
    let mut gaps: Vec<EpisodeGap> = gaps.collect();
    gaps.sort_by_key(|gap| gap.number);
    gaps
}

/// A card among a season's episodes.
#[derive(Clone, Debug)]
pub enum RailCard<'a> {
    Episode(&'a Episode),
    /// An upcoming or a missing one.
    Gap(&'a EpisodeGap),
    /// Missing ones with nothing between them, in one card.
    Run(Vec<&'a EpisodeGap>),
}

/// What a card for episodes that aren't here says.
#[derive(Debug, PartialEq)]
pub struct GapWords {
    /// In the middle of its picture: "In 7 days", "Missing", "6 missing".
    pub heading: String,
    /// Under that: "Fri, Jan 1", "Aired Oct 4, 2024", "Oct 18 – Nov 22, 2024".
    pub date: String,
    /// Under the card: "5  The Last Dance", "4–9  Show all".
    pub caption: String,
    /// For Narrator: "5. The Last Dance, airs January 1, 2027".
    pub spoken: String,
}

impl EpisodeGap {
    /// It airs today or later.
    pub fn is_upcoming(&self, today: Date) -> bool {
        self.air_date >= today
    }

    pub fn words(&self, today: Date) -> GapWords {
        let Self { number, title, .. } = self;
        let (long, short) = (long_date(self.air_date), short_date(self.air_date));
        let is_upcoming = self.is_upcoming(today);
        GapWords {
            heading: self.standing(today),
            date: if is_upcoming {
                short_day(self.air_date, today)
            } else {
                format!("Aired {short}")
            },
            caption: format!("{number}  {title}"),
            spoken: if is_upcoming {
                format!("{number}. {title}, airs {long}")
            } else {
                format!("{number}. {title}, missing, aired {long}")
            },
        }
    }

    /// The hero's metadata line: "Airs Jan 1, 2027 · In 7 days", "Aired Oct 4, 2024 · Missing".
    pub fn facts(&self, today: Date) -> String {
        let airs = if self.is_upcoming(today) {
            "Airs"
        } else {
            "Aired"
        };
        let when = format!("{airs} {}", short_date(self.air_date));
        join([when.as_str(), &self.standing(today)])
    }

    pub fn synopsis(&self) -> String {
        synopsis(Some(&self.title), self.overview.as_deref())
    }

    /// "Today", "Tomorrow", "In 7 days"; "Missing" once it has aired.
    fn standing(&self, today: Date) -> String {
        match self.air_date.days() - today.days() {
            ..0 => "Missing".to_owned(),
            0 => "Today".to_owned(),
            1 => "Tomorrow".to_owned(),
            days => format!("In {days} days"),
        }
    }
}

impl RailCard<'_> {
    /// Names the card. A run goes by its first episode.
    pub fn id(&self) -> String {
        match self {
            Self::Episode(episode) => episode.content_id.clone(),
            Self::Gap(gap) => gap.content_id.clone(),
            Self::Run(gaps) => format!("missing:{}", gaps[0].content_id),
        }
    }
}

pub fn run_words(gaps: &[&EpisodeGap], thousands: &Grouping) -> GapWords {
    let numbers = || gaps.iter().map(|gap| gap.number);
    let dates = || gaps.iter().map(|gap| gap.air_date);
    let count = thousands.count(gaps.len() as u64);
    let (first, last) = (numbers().min().unwrap_or(0), numbers().max().unwrap_or(0));
    let aired = dates().min().zip(dates().max());
    GapWords {
        heading: format!("{count} missing"),
        date: aired.map_or_else(String::new, |(from, to)| date_range(from, to)),
        caption: format!("{first}–{last}  Show all"),
        spoken: format!("{count} missing episodes, {first} to {last}, show all"),
    }
}

/// "Oct 18 – Nov 22, 2024"; the first year only when it is another one.
fn date_range(from: Date, to: Date) -> String {
    let whole = short_date(from);
    if from == to {
        return whole;
    }
    let from = match whole.split_once(", ") {
        Some((day, _)) if from.year == to.year => day,
        _ => &whole,
    };
    format!("{from} – {}", short_date(to))
}

/// What a season's cards depend on besides its episodes.
#[derive(Debug, Default)]
pub struct GapView {
    /// The viewer's date in the last drawing. There are no gaps before the first one.
    pub today: Option<Date>,
    /// The episodes of the runs that the viewer has opened.
    shown_loose: BTreeSet<String>,
}

impl GapView {
    /// The season's cards: its episodes in the server's order, each gap before the first one with a higher number.
    pub fn cards<'a>(
        &self,
        episodes: &'a [Arc<Episode>],
        gaps: &'a [Arc<EpisodeGap>],
    ) -> Vec<RailCard<'a>> {
        let own = |episode: &'a Arc<Episode>| RailCard::Episode(episode);
        let Some(today) = self.today else {
            return episodes.iter().map(own).collect();
        };
        // The list of the gaps may be older than a file.
        let is_here = |gap: &EpisodeGap| {
            episodes.iter().any(|episode| {
                let numbers = episode.episode_number..=episode.last_number();
                episode.plays(&gap.content_id) || numbers.contains(&gap.number)
            })
        };
        let gaps = gaps.iter().map(|gap| &**gap);
        let mut gaps = gaps.filter(|gap| !is_here(gap)).peekable();
        let mut cards = Vec::new();
        for episode in episodes {
            while let Some(gap) = gaps.next_if(|gap| gap.number < episode.episode_number) {
                cards.push(RailCard::Gap(gap));
            }
            cards.push(own(episode));
        }
        cards.extend(gaps.map(RailCard::Gap));
        self.folded(&cards, today)
    }

    fn folded<'a>(&self, cards: &[RailCard<'a>], today: Date) -> Vec<RailCard<'a>> {
        let missing = |card: &RailCard<'a>| match *card {
            RailCard::Gap(gap) if !gap.is_upcoming(today) => Some(gap),
            _ => None,
        };
        let mut folded = Vec::new();
        for cards in cards.chunk_by(|a, b| missing(a).is_some() && missing(b).is_some()) {
            let run: Vec<&EpisodeGap> = cards.iter().filter_map(missing).collect();
            let is_loose = |gap: &&EpisodeGap| self.shown_loose.contains(&gap.content_id);
            if run.len() > LOOSE && !run.iter().any(is_loose) {
                folded.push(RailCard::Run(run));
            } else {
                folded.extend_from_slice(cards);
            }
        }
        folded
    }

    /// From now on these have a card each.
    pub fn show_loose<'a>(&mut self, run: impl Iterator<Item = &'a str>) {
        self.shown_loose.extend(run.map(str::to_owned));
    }
}

#[cfg(test)]
mod tests;
