//! The panels: a row's options, the page's options, and what Add row offers (TVHomeCustomizeOverlay.swift).

use bale_core::home_layout::{self, CollectionChoice, Editor, RecipeChoice, RowChoices, Source};
use bale_core::region_formats::Grouping;
use ui::home_sections_content::Places;
use ui::layout::{Layout, XBOX};

use super::Pill;
use crate::host::{Menu, MenuRow};

/// The first card's top, where a panel hangs that belongs to no row.
fn list_top() -> f32 {
    Places::new(&Layout::new(XBOX)).list_top
}

/// What a row of a panel does.
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    SetHidden { id: String, hidden: bool },
    MoveToTop(String),
    MoveToBottom(String),
    Delete(String),
    AskToReset,
    Add { title: String, source: Source },
}

/// An open panel.
#[derive(Debug, PartialEq)]
pub struct Panel {
    /// Of each row; None: it does nothing.
    pub actions: Vec<Option<Action>>,
    /// The pill that gets focus back; None: the row that has it.
    pub returns_to: Option<Pill>,
}

type Row = (MenuRow, Option<Action>);

fn split(rows: Vec<Row>, returns_to: Option<Pill>) -> (Panel, Vec<MenuRow>) {
    let (rows, actions) = rows.into_iter().unzip();
    let panel = Panel {
        actions,
        returns_to,
    };
    (panel, rows)
}

fn option(title: &str, action: Action) -> Row {
    let row = MenuRow {
        title: title.to_owned(),
        ..MenuRow::default()
    };
    (row, Some(action))
}

/// One that takes something away.
fn destructive((row, action): Row) -> Row {
    let destructive = true;
    (MenuRow { destructive, ..row }, action)
}

/// `top`: the row's, on the page. None: there is no such row.
pub fn of_row(editor: &Editor, id: &str, top: f32) -> Option<(Panel, Menu)> {
    let row = editor.row(id)?;
    let (first, last) = (editor.visible().next(), editor.visible().last());
    let is = |other: Option<&home_layout::Row>| other.is_some_and(|other| other.id == id);
    let id = || id.to_owned();
    let title = if row.hidden { "Show row" } else { "Hide row" };
    let hidden = !row.hidden;
    let mut rows = vec![option(title, Action::SetHidden { id: id(), hidden })];
    if row.hidden || !is(first) {
        rows.push(option("Move to top", Action::MoveToTop(id())));
    }
    if !row.hidden && !is(last) {
        rows.push(option("Move to bottom", Action::MoveToBottom(id())));
    }
    if row.is_custom {
        rows.push(destructive(option("Delete row", Action::Delete(id()))));
    }
    let (panel, rows) = split(rows, None);
    Some((panel, options_menu(rows, top)))
}

pub fn of_page() -> (Panel, Menu) {
    let reset = destructive(option("Reset to server default", Action::AskToReset));
    let (panel, rows) = split(vec![reset], Some(Pill::Options));
    (panel, options_menu(rows, list_top()))
}

/// Left closes it: Right opened it.
fn options_menu(rows: Vec<MenuRow>, top: f32) -> Menu {
    Menu {
        rows,
        closes_on_left: true,
        beside_rows: Some(top),
        ..Menu::default()
    }
}

/// The recipes under their headings, then the profile's collections and the server's. One that a visible row shows
/// already can't be added again.
pub fn of_choices(editor: &Editor, choices: RowChoices, thousands: &Grouping) -> (Panel, Menu) {
    let mut rows = Vec::new();
    let mut group = String::new();
    for recipe in choices.recipes {
        if recipe.group != group {
            group.clone_from(&recipe.group);
            rows.push(heading(&group));
        }
        rows.push(recipe_row(editor, recipe));
    }
    let own = choices.own.into_iter().map(|own| {
        let count = u64::try_from(own.item_count).unwrap_or(0);
        CollectionChoice {
            collection_id: own.id,
            title: own.name,
            is_user_collection: true,
            detail: match count {
                0 => String::new(),
                count => thousands.counted(count, "title", "titles"),
            },
        }
    });
    let lists = [
        ("Your Collections", own.collect()),
        ("Server Collections", choices.server),
    ];
    for (title, collections) in lists {
        if !collections.is_empty() {
            rows.push(heading(title));
        }
        let collections = collections.into_iter();
        rows.extend(collections.map(|collection| collection_row(editor, collection)));
    }
    let (panel, rows) = split(rows, Some(Pill::Add));
    let menu = Menu {
        title: Some("Add row".into()),
        rows,
        beside_rows: Some(list_top()),
        ..Menu::default()
    };
    (panel, menu)
}

fn heading(title: &str) -> Row {
    let row = MenuRow {
        title: title.to_owned(),
        heading: true,
        ..MenuRow::default()
    };
    (row, None)
}

fn recipe_row(editor: &Editor, recipe: RecipeChoice) -> Row {
    let source = Source::Recipe {
        section_type: recipe.section_type,
        config: recipe.config,
    };
    choice_row(editor, recipe.title, recipe.description, source)
}

fn collection_row(editor: &Editor, collection: CollectionChoice) -> Row {
    let source = Source::Collection {
        id: collection.collection_id,
        is_own: collection.is_user_collection,
    };
    choice_row(editor, collection.title, collection.detail, source)
}

fn choice_row(editor: &Editor, title: String, detail: String, source: Source) -> Row {
    let is_added = editor.has(&source);
    let row = MenuRow {
        title: title.clone(),
        value: Some(if is_added { "Added".to_owned() } else { detail }),
        muted: is_added,
        ..MenuRow::default()
    };
    let action = (!is_added).then_some(Action::Add { title, source });
    (row, action)
}
