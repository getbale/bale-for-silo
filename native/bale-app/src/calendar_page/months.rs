//! The months around the selected day, and the picker's: which are read, kept and let go.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use bale_core::api::Stop;
use bale_core::artwork_settings::ArtworkSettings;
use bale_core::calendar_calls::{CardArt, Month, MonthArguments, MonthFacts};
use bale_core::calendar_view;
use bale_core::page_calls::Widths;

use super::calls::{Call, MonthId};
use crate::host::LocalTime;

/// What every month of a visit is asked for with.
#[derive(Clone)]
pub struct Terms {
    /// The filter's name for the server.
    pub filter: &'static str,
    pub time: LocalTime,
    pub widths: Widths,
    /// What is known of the settings the cards' art follows, for when they can't be read.
    pub known: ArtworkSettings,
}

pub struct LoadedMonth {
    pub start: i32,
    pub month: Month,
    /// How many releases each day has.
    pub releases: Vec<usize>,
    /// What the art of its cards follows.
    pub settings: ArtworkSettings,
}

impl LoadedMonth {
    /// None on a day of another month.
    pub fn releases(&self, day: i32) -> usize {
        let releases = self.place(day).and_then(|place| self.releases.get(place));
        releases.copied().unwrap_or(0)
    }

    /// The day counted from the month's first; None before it.
    pub fn place(&self, day: i32) -> Option<usize> {
        usize::try_from(day - self.start).ok()
    }
}

enum Read {
    /// For the visit's first month, which reads the settings too.
    Waits,
    IsMade,
    Done(Box<LoadedMonth>),
}

struct Load {
    start: i32,
    read: Read,
    /// Nothing wants it any more: it goes when it comes.
    is_let_go: bool,
}

/// The visit's first month reads the settings the cards' art follows, and the others take them from it.
#[derive(Clone, Copy, PartialEq)]
enum First {
    None,
    Read(MonthId),
    Settings(ArtworkSettings),
}

/// What came of a month's answer.
#[derive(Default)]
pub struct Arrival {
    /// The months that waited for this one's settings.
    pub calls: Vec<Call>,
    /// What was read of the settings, for the app to remember.
    pub read: Option<ArtworkSettings>,
}

pub struct Months {
    issued: MonthId,
    /// The page's own, by their first day.
    of_page: BTreeMap<i32, MonthId>,
    loads: HashMap<MonthId, Load>,
    first: First,
    stop: Arc<Stop>,
}

impl Months {
    pub fn new() -> Self {
        Self {
            issued: 0,
            of_page: BTreeMap::new(),
            loads: HashMap::new(),
            first: First::None,
            stop: Arc::default(),
        }
    }

    /// Ends every read and forgets every month. The next one reads the settings again.
    pub fn reset(&mut self) {
        self.stop.stop();
        self.stop = Arc::default();
        self.of_page.clear();
        self.loads.clear();
        self.first = First::None;
    }

    /// The first days of the page's months.
    pub fn starts(&self) -> Vec<i32> {
        self.of_page.keys().copied().collect()
    }

    /// Lets every other month of the page go, but the one the picker waits for: that is the picker's own from now on.
    pub fn keep_only(&mut self, starts: &[i32], picker: Option<MonthId>) {
        let others = |start: &i32, _: &mut MonthId| !starts.contains(start);
        let gone: Vec<_> = self.of_page.extract_if(.., others).collect();
        for (_, id) in gone.into_iter().filter(|(_, id)| Some(*id) != picker) {
            self.let_go(id);
        }
    }

    /// The page's month from this day on: the one it has or is reading, else a new one, with its call unless it waits.
    pub fn of_page(&mut self, start: i32, terms: &Terms) -> (MonthId, Option<Call>) {
        if let Some(id) = self.of_page.get(&start) {
            return (*id, None);
        }
        let (id, call) = self.load(start, terms);
        self.of_page.insert(start, id);
        (id, call)
    }

    /// The page's month from this day on, unless it has none.
    pub fn found(&self, start: i32) -> Option<MonthId> {
        self.of_page.get(&start).copied()
    }

    /// A month that was read for the picker becomes the page's, unless the page has it.
    pub fn adopt(&mut self, start: i32, id: MonthId) {
        if self.loads.contains_key(&id) {
            self.of_page.entry(start).or_insert(id);
        }
    }

    pub fn is_of_page(&self, id: MonthId) -> bool {
        self.of_page.values().any(|own| *own == id)
    }

    /// Asks for a month. While the first one is on its way, the others wait for its settings.
    pub fn load(&mut self, start: i32, terms: &Terms) -> (MonthId, Option<Call>) {
        self.issued += 1;
        let id = self.issued;
        let (read, call) = match self.first {
            First::None => {
                self.first = First::Read(id);
                (Read::IsMade, Some(self.call(id, start, terms, None)))
            }
            First::Read(_) => (Read::Waits, None),
            First::Settings(settings) => {
                let call = self.call(id, start, terms, Some(settings));
                (Read::IsMade, Some(call))
            }
        };
        let load = Load {
            start,
            read,
            is_let_go: false,
        };
        self.loads.insert(id, load);
        (id, call)
    }

    fn call(
        &self,
        id: MonthId,
        start: i32,
        terms: &Terms,
        settings: Option<ArtworkSettings>,
    ) -> Call {
        let end = calendar_view::month(start).map_or(start, |month| month.end);
        let arguments = MonthArguments {
            start,
            end,
            filter: terms.filter.to_owned(),
            timezone: terms.time.zone.clone(),
            offsets: terms.time.offsets.clone(),
            widths: terms.widths,
            settings,
            known: terms.known,
        };
        Call::Month {
            id,
            arguments: Box::new(arguments),
            stop: Arc::clone(&self.stop),
        }
    }

    /// Whether this month is still wanted.
    pub fn has(&self, id: MonthId) -> bool {
        self.loads.get(&id).is_some_and(|load| !load.is_let_go)
    }

    /// Nothing wants this month any more. Its read isn't ended: the settings it finds may be the visit's.
    pub fn let_go(&mut self, id: MonthId) {
        let is_done = |load: &mut Load| matches!(load.read, Read::Done(_));
        let done = self.loads.get_mut(&id).map(|load| {
            load.is_let_go = true;
            is_done(load)
        });
        if done == Some(true) {
            self.loads.remove(&id);
        }
    }

    /// A month the picker asked for goes, unless it is one of the page's.
    pub fn let_go_of_picker(&mut self, asked: Option<MonthId>) {
        if let Some(id) = asked.filter(|id| !self.is_of_page(*id)) {
            self.let_go(id);
        }
    }

    pub fn loaded(&self, id: MonthId) -> Option<&LoadedMonth> {
        match &self.loads.get(&id)?.read {
            Read::Done(month) => Some(month),
            _ => None,
        }
    }

    /// The page's month with this day, once it is here.
    pub fn with_day(&self, day: i32) -> Option<&LoadedMonth> {
        let start = calendar_view::month(day)?.start;
        self.loaded(self.found(start)?)
    }

    /// The month's answer; None: it couldn't be read, and is asked for again when it is wanted again.
    pub fn answered(
        &mut self,
        id: MonthId,
        given: Option<ArtworkSettings>,
        answer: Option<(MonthFacts, Month)>,
        terms: &mut Terms,
    ) -> Arrival {
        let is_known = self.loads.contains_key(&id);
        let mut arrival = Arrival::default();
        let settings = answer.as_ref().map(|(facts, _)| {
            given.unwrap_or_else(|| {
                arrival.read = is_known.then_some(facts.settings);
                merged(facts.settings, terms.known)
            })
        });
        if let Some(settings) = settings.filter(|_| arrival.read.is_some()) {
            terms.known = settings;
        }
        if self.first == First::Read(id) {
            self.first = settings.map_or(First::None, First::Settings);
            arrival.calls = self.release_waiting(settings, terms);
        }
        self.keep(id, settings.zip(answer));
        arrival
    }

    /// Those that waited for the first month: with its settings, or each reads them itself when it has none.
    fn release_waiting(&mut self, settings: Option<ArtworkSettings>, terms: &Terms) -> Vec<Call> {
        let loads = self.loads.iter_mut();
        let waiting = loads.filter(|(_, load)| matches!(load.read, Read::Waits));
        let mut waiting: Vec<_> = waiting
            .map(|(id, load)| {
                load.read = Read::IsMade;
                (*id, load.start)
            })
            .collect();
        waiting.sort_unstable();
        let calls = waiting.into_iter();
        calls
            .map(|(id, start)| self.call(id, start, terms, settings))
            .collect()
    }

    fn keep(&mut self, id: MonthId, answer: Option<(ArtworkSettings, (MonthFacts, Month))>) {
        let is_wanted = self.has(id);
        let Some((settings, (facts, month))) = answer.filter(|_| is_wanted) else {
            self.loads.remove(&id);
            self.of_page.retain(|_, own| *own != id);
            return;
        };
        if let Some(load) = self.loads.get_mut(&id) {
            load.read = Read::Done(Box::new(LoadedMonth {
                start: load.start,
                month,
                releases: facts.releases,
                settings,
            }));
        }
    }

    /// A card's art goes into its month. False: the month is gone.
    pub fn take_art(&mut self, id: MonthId, day: i32, card: &str, art: &CardArt) -> bool {
        let Some(Load {
            read: Read::Done(loaded),
            ..
        }) = self.loads.get_mut(&id)
        else {
            return false;
        };
        let Some(place) = loaded.place(day) else {
            return false;
        };
        loaded.month = loaded.month.with_art(place, card, art);
        true
    }
}

/// What counts of the settings: what was read, what was known, and title art unless the server said otherwise.
fn merged(read: ArtworkSettings, known: ArtworkSettings) -> ArtworkSettings {
    let settings = read.or(known);
    ArtworkSettings {
        title_art: settings.title_art.or(Some(true)),
        ..settings
    }
}
