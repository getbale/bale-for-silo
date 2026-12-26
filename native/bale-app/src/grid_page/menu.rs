//! The Sort and Filter menus (TvLibraryBrowseControls.kt; ui-components.md B.3, decision 31).

use bale_core::grid_calls::{Facets, Filter};
use serde::Serialize;

use super::filter::{self, Facet, SortOption};
use super::header::Pill;
use super::source::Source;

/// A menu as the host shows it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Shown {
    pub title: &'static str,
    pub rows: Vec<Row>,
    /// The row that takes focus.
    pub focus: usize,
    /// A facet's values, reached from the list of facets: its title leads back.
    pub drill_in: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Row {
    pub title: String,
    pub value: Option<String>,
    pub selected: bool,
    /// There is nothing for it to do.
    pub muted: bool,
    /// It opens the values of a facet.
    pub drill_in: bool,
}

/// What a row does.
#[derive(Clone, Debug, PartialEq)]
enum Action {
    Sort(SortOption),
    Open(Facet),
    Toggle(Facet, String),
    Clear(Facet),
    Match { all: bool },
    Preserve,
    Reset,
    Done,
}

/// What the page does after a key in the menu.
#[derive(Debug, PartialEq)]
pub enum Outcome {
    /// It changed. `Rows`: in place, focus stays; `Menu`: it is another one.
    Rows,
    Menu,
    /// The menu is done; the page takes this filter.
    Take(Filter),
    /// The menu is done, and nothing changed.
    Close,
    /// A library keeps its choices from now on, or doesn't any more.
    Preserve,
}

pub struct Menu {
    /// Filter's; None: the Sort menu.
    draft: Option<Draft>,
    rows: Vec<(Action, Row)>,
    focus: usize,
}

/// The choices in the Filter menu, which count once it closes.
struct Draft {
    filter: Filter,
    /// The one whose values are shown.
    facet: Option<Facet>,
    offered: Option<Facets>,
}

/// What the rows depend on besides the menu.
pub struct Page<'a> {
    pub source: &'a Source,
    pub filter: &'a Filter,
    pub shown_ratings: &'a [String],
    pub preserve: bool,
}

impl Menu {
    pub fn sort(page: &Page) -> Self {
        let options = filter::sort_options(page.source, page.filter, page.shown_ratings);
        // Focus lands on the active sort, which is always listed.
        let now = options
            .iter()
            .position(|option| option.field == page.filter.sort);
        let (_, direction) = filter::sort_labels(page.source, page.filter);
        let rows = options.into_iter().map(|option| {
            let selected = option.field == page.filter.sort;
            let row = Row {
                title: option.label.to_owned(),
                value: selected.then(|| direction.to_owned()),
                selected,
                ..Row::default()
            };
            (Action::Sort(option), row)
        });
        Self {
            draft: None,
            rows: rows.collect(),
            focus: now.unwrap_or(0),
        }
    }

    /// `offered`: the values the server has; None when they can't be read, and the fixed ones remain.
    pub fn filter(page: &Page, offered: Option<Facets>) -> Self {
        let draft = Draft {
            filter: page.filter.clone(),
            facet: None,
            offered,
        };
        Self {
            rows: draft.rows(page),
            draft: Some(draft),
            focus: 0,
        }
    }

    pub fn is_filter(&self) -> bool {
        self.draft.is_some()
    }

    /// The pill it belongs to.
    pub fn pill(&self) -> Pill {
        if self.is_filter() {
            Pill::Filter
        } else {
            Pill::Sort
        }
    }

    fn facet(&self) -> Option<Facet> {
        self.draft.as_ref()?.facet
    }

    pub fn shown(&self) -> Shown {
        Shown {
            title: match (&self.draft, self.facet()) {
                (None, _) => "Sort by",
                (_, None) => "Filters",
                (_, Some(facet)) => facet.title(),
            },
            rows: self.rows.iter().map(|(_, row)| row.clone()).collect(),
            focus: self.focus,
            drill_in: self.facet().is_some(),
        }
    }

    /// A row was chosen. None: there is no such row.
    pub fn choose(&mut self, row: usize, page: &Page) -> Option<Outcome> {
        let (action, _) = self.rows.get(row)?;
        let action = action.clone();
        let Some(draft) = &mut self.draft else {
            let Action::Sort(option) = action else {
                return None;
            };
            return Some(Outcome::Take(filter::sorted_by(page.filter, &option)));
        };
        let outcome = match action {
            Action::Open(facet) => {
                draft.facet = Some(facet);
                self.focus = 0;
                Outcome::Menu
            }
            Action::Done => return Some(self.take(page)),
            Action::Preserve => return Some(Outcome::Preserve),
            Action::Toggle(facet, value) => {
                facet.toggle(&mut draft.filter, &value);
                Outcome::Rows
            }
            Action::Clear(facet) => {
                facet.clear(&mut draft.filter);
                Outcome::Rows
            }
            Action::Match { all } => {
                draft.filter.match_all = all;
                Outcome::Rows
            }
            Action::Reset => {
                draft.filter = filter::without_facets(&draft.filter);
                Outcome::Rows
            }
            Action::Sort(_) => return None,
        };
        self.refresh(page);
        Some(outcome)
    }

    /// The rows anew, after something they show has changed.
    pub fn refresh(&mut self, page: &Page) {
        if let Some(draft) = &self.draft {
            self.rows = draft.rows(page);
        }
    }

    /// Back: from a facet's values to the facets, else the menu closes; what was chosen in Filter counts.
    pub fn back(&mut self, page: &Page) -> Outcome {
        if self.leave_facet(page) {
            return Outcome::Menu;
        }
        match self.draft {
            Some(_) => self.take(page),
            None => Outcome::Close,
        }
    }

    /// From a facet's values back to the facets, with focus on that one. False when no facet is open.
    pub fn leave_facet(&mut self, page: &Page) -> bool {
        let left = self.draft.as_mut().and_then(|draft| draft.facet.take());
        let Some(left) = left else {
            return false;
        };
        self.refresh(page);
        let mut rows = self.rows.iter();
        let row = rows.position(|(action, _)| *action == Action::Open(left));
        self.focus = row.unwrap_or(0);
        true
    }

    fn take(&self, page: &Page) -> Outcome {
        match &self.draft {
            Some(draft) => Outcome::Take(filter::with_facets_of(page.filter, &draft.filter)),
            None => Outcome::Close,
        }
    }

    /// For the debug server.
    pub fn describe(&self) -> String {
        let is_set = self
            .draft
            .as_ref()
            .is_some_and(|draft| filter::can_clear(&draft.filter));
        format!(
            "{} facet={} draft={} rows={}",
            if self.is_filter() { "filter" } else { "sort" },
            self.facet().map_or("-", Facet::title),
            if is_set { "set" } else { "empty" },
            self.rows.len()
        )
    }
}

impl Draft {
    fn rows(&self, page: &Page) -> Vec<(Action, Row)> {
        match self.facet {
            Some(facet) => self.value_rows(facet),
            None => self.facet_rows(page),
        }
    }

    fn value_rows(&self, facet: Facet) -> Vec<(Action, Row)> {
        let chosen = facet.chosen(&self.filter);
        let values = facet.choices(self.offered.as_ref()).into_iter();
        let mut rows: Vec<_> = values
            .map(|(value, title)| {
                let row = Row {
                    title,
                    selected: chosen.contains(&value),
                    ..Row::default()
                };
                (Action::Toggle(facet, value), row)
            })
            .collect();
        let clear = Row {
            title: format!("Clear {}", facet.title()),
            muted: chosen.is_empty(),
            ..Row::default()
        };
        rows.push((Action::Clear(facet), clear));
        rows
    }

    fn facet_rows(&self, page: &Page) -> Vec<(Action, Row)> {
        let row = |title: &str| Row {
            title: title.to_owned(),
            ..Row::default()
        };
        let mut rows = Vec::new();
        for &facet in Facet::of_type(page.source.controls_type()) {
            let choices = facet.choices(self.offered.as_ref());
            if choices.is_empty() {
                continue;
            }
            let summary = match facet.chosen(&self.filter) {
                [] => "Any".to_owned(),
                [one] => {
                    let mut choices = choices.into_iter();
                    let label = choices.find(|(value, _)| value == one);
                    label.map_or(one.clone(), |(_, label)| label)
                }
                many => format!("{} selected", many.len()),
            };
            let row = Row {
                value: Some(summary),
                drill_in: true,
                ..row(facet.title())
            };
            rows.push((Action::Open(facet), row));
        }
        for (all, title) in [
            (true, "All selected filters"),
            (false, "Any selected filter"),
        ] {
            let row = Row {
                selected: self.filter.match_all == all,
                ..row(title)
            };
            rows.push((Action::Match { all }, row));
        }
        if page.source.is_library() {
            let row = Row {
                value: Some(if page.preserve { "On" } else { "Off" }.to_owned()),
                ..row("Preserve sort & filters")
            };
            rows.push((Action::Preserve, row));
        }
        let reset = Row {
            muted: !filter::can_clear(&self.filter),
            ..row("Reset filters")
        };
        rows.push((Action::Reset, reset));
        rows.push((Action::Done, row("Done")));
        rows
    }
}
