//! A library tab's menu (TVCascadeSelector.swift): the sections of its one library, or its libraries and beside them the
//! sections of one of them, which follow the focus.

use std::collections::HashSet;

use bale_core::dotnet::upper;

use super::tabs::{Library, LibraryTab, LibraryType};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    Recommended,
    Browse,
    Collections,
}

impl Section {
    pub fn title(self) -> &'static str {
        match self {
            Self::Recommended => "Recommended",
            Self::Browse => "Browse",
            Self::Collections => "Collections",
        }
    }
}

/// The libraries that have a collection; None: not known yet.
pub type WithCollections = Option<HashSet<String>>;

/// What a menu's row does.
#[derive(Clone, Debug, PartialEq)]
pub enum Row {
    /// The tab shows this library from now on.
    Library(Library),
    Section(Library, Section),
}

#[derive(Clone, Debug, PartialEq)]
pub struct LibraryMenu {
    pub tab: LibraryTab,
    /// The library that the tab shows, by its place.
    pub current: usize,
    /// The library whose sections are there.
    pub anchor: usize,
}

impl LibraryMenu {
    /// `current`: the library that the tab shows, by its place.
    pub fn new(tab: LibraryTab, current: usize) -> Self {
        Self {
            tab,
            current,
            anchor: current,
        }
    }

    pub fn kind(&self) -> LibraryType {
        self.tab.kind
    }

    /// There is nothing to choose between: the menu has only the sections.
    pub fn is_single(&self) -> bool {
        self.tab.libraries.len() == 1
    }

    /// The library whose sections are there.
    pub fn library(&self) -> &Library {
        &self.tab.libraries[self.anchor]
    }

    /// Collections stays until it is known that the library has none (TvCascadeSelector.kt). Music never has any.
    pub fn sections(&self, with_collections: &WithCollections) -> Vec<Section> {
        let mut sections = vec![Section::Recommended, Section::Browse];
        let known = with_collections.as_ref();
        let has_none = known.is_some_and(|known| !known.contains(&self.library().id));
        if self.kind() != LibraryType::Music && !has_none {
            sections.push(Section::Collections);
        }
        sections
    }

    /// The rows of each column.
    pub fn counts(&self, with_collections: &WithCollections) -> [usize; 2] {
        let sections = self.sections(with_collections).len();
        if self.is_single() {
            [sections, 0]
        } else {
            [self.tab.libraries.len(), sections]
        }
    }

    /// The row that focus enters on: the library that the tab shows, or the first section.
    pub fn entry(&self) -> usize {
        if self.is_single() { 0 } else { self.current }
    }

    /// The column with the sections.
    fn section_column(&self) -> usize {
        usize::from(!self.is_single())
    }

    pub fn row(&self, column: usize, row: usize, known: &WithCollections) -> Option<Row> {
        if column == self.section_column() {
            let section = *self.sections(known).get(row)?;
            return Some(Row::Section(self.library().clone(), section));
        }
        let libraries = (column == 0).then_some(&self.tab.libraries)?;
        libraries.get(row).cloned().map(Row::Library)
    }

    /// The names of a column's rows, as they are drawn and read out.
    pub fn labels(&self, column: usize, known: &WithCollections) -> Vec<String> {
        if column == self.section_column() {
            let sections = self.sections(known).into_iter();
            return sections.map(|section| section.title().to_owned()).collect();
        }
        if column != 0 {
            return Vec::new();
        }
        let libraries = self.tab.libraries.iter();
        libraries
            .map(|library| library.name.clone().unwrap_or_default())
            .collect()
    }

    pub fn header(&self) -> String {
        if self.is_single() {
            return upper(self.tab.name_of(self.library()));
        }
        let header = match self.kind() {
            LibraryType::Movies => "MOVIE LIBRARIES",
            LibraryType::Series => "SERIES LIBRARIES",
            LibraryType::Audiobooks => "AUDIOBOOK LIBRARIES",
            LibraryType::Music => "MUSIC LIBRARIES",
        };
        header.to_owned()
    }

    /// Of the second column; empty without one.
    pub fn section_header(&self) -> String {
        if self.is_single() {
            return String::new();
        }
        upper(self.library().name.as_deref().unwrap_or_default())
    }
}

#[cfg(test)]
mod tests;
