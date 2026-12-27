use serde::Deserialize;

use super::editor::Editor;
use super::*;

#[test]
fn titles_fall_back_to_the_default_and_then_the_type() {
    assert_eq!(display_title(" A ", "B", "c"), "A");
    assert_eq!(display_title("\u{a0}", " B", "c"), "B");
    assert_eq!(
        display_title("", "", "__because_YOU__watched_"),
        "Because You Watched"
    );
    assert_eq!(display_title("", "", "\u{10428}X_ıa_ᾳ"), "\u{10428}x ıa ᾼ");
    assert_eq!(display_title("", "", "_"), "");
}

#[test]
fn append_position_wraps_like_unchecked_csharp() {
    assert_eq!(next_append_position([].into_iter()), 0);
    assert_eq!(next_append_position([0, 20, 10].into_iter()), 21);
    assert_eq!(next_append_position([i64::MAX].into_iter()), i64::MIN);
}

/// A server's row of its own type, without a title.
pub fn row(id: &str, position: i64) -> Row {
    Row {
        id: id.to_owned(),
        section_type: "recently_added".to_owned(),
        title: "Recently Added".to_owned(),
        default_title: "Recently Added".to_owned(),
        featured: false,
        item_limit: ITEM_LIMIT,
        hidden: false,
        is_custom: false,
        customized: false,
        position,
        config: None,
    }
}

pub fn hidden(row: Row) -> Row {
    Row {
        hidden: true,
        ..row
    }
}

/// A row that the profile added.
pub fn added(row: Row) -> Row {
    Row {
        is_custom: true,
        customized: true,
        ..row
    }
}

pub fn with_config(row: Row, config: &str) -> Row {
    let config = config::canonical(Some(config)).unwrap();
    Row { config, ..row }
}

pub fn row_ids(rows: &[Row]) -> Vec<&str> {
    rows.iter().map(|row| row.id.as_str()).collect()
}

/// "new-1", "new-2"...
pub fn counted() -> impl FnMut() -> String {
    let mut count = 0;
    move || {
        count += 1;
        format!("new-{count}")
    }
}

/// One edit, and what the editor of the app's first version (HomeSectionsEditor.cs) said to it.
#[derive(Deserialize)]
struct EditCase {
    #[serde(flatten)]
    edit: Edit,
    said: Said,
}

#[derive(Deserialize)]
#[serde(tag = "edit", rename_all = "snake_case")]
enum Edit {
    Step {
        id: String,
        by: i32,
    },
    MoveToTop {
        id: String,
    },
    MoveToBottom {
        id: String,
    },
    SetHidden {
        id: String,
        hidden: bool,
    },
    Delete {
        id: String,
    },
    HasRecipe {
        section_type: String,
        config: Option<String>,
    },
    HasCollection {
        id: String,
        is_own: bool,
    },
    AddRecipe {
        section_type: String,
        title: String,
        config: Option<String>,
    },
    AddCollection {
        id: String,
        title: String,
        is_own: bool,
    },
}

#[derive(Debug, Deserialize, PartialEq)]
#[serde(untagged)]
enum Said {
    YesOrNo(bool),
    Row(String),
}

#[derive(Deserialize)]
struct StepCase {
    step: EditCase,
    /// The rows after it; a hidden one's id has a "-" before it.
    shown: Vec<String>,
}

#[derive(Deserialize)]
struct EditorCase {
    rows: Vec<Row>,
    saved: Vec<Override>,
    steps: Vec<StepCase>,
    has_changes: bool,
    overrides: Vec<Override>,
}

/// The first version numbered the ids it gave from one count, for the rows that were added and for what was saved.
struct Ids(u32);

impl Ids {
    fn next(&mut self) -> String {
        self.0 += 1;
        format!("{ID_PREFIX}{}", self.0)
    }
}

const ID_PREFIX: &str = "new-";

fn play(editor: &mut Editor, edit: Edit, ids: &mut Ids) -> Said {
    let changed = match edit {
        Edit::Step { id, by } => editor.step(&id, by),
        Edit::MoveToTop { id } => editor.move_to_top(&id),
        Edit::MoveToBottom { id } => editor.move_to_bottom(&id),
        Edit::SetHidden { id, hidden } => editor.set_hidden(&id, hidden),
        Edit::Delete { id } => editor.delete(&id),
        Edit::HasRecipe {
            section_type,
            config,
        } => editor.has(&Source::Recipe {
            section_type,
            config,
        }),
        Edit::HasCollection { id, is_own } => editor.has(&Source::Collection { id, is_own }),
        Edit::AddRecipe {
            section_type,
            title,
            config,
        } => {
            let source = Source::Recipe {
                section_type,
                config,
            };
            return Said::Row(add(editor, &title, &source, ids));
        }
        Edit::AddCollection { id, title, is_own } => {
            return Said::Row(add(editor, &title, &Source::Collection { id, is_own }, ids));
        }
    };
    Said::YesOrNo(changed)
}

/// The first version asked for an id only when it added a row.
fn add(editor: &mut Editor, title: &str, source: &Source, ids: &mut Ids) -> String {
    let count = editor.rows().len();
    let id = editor.add(title, source, format!("{ID_PREFIX}{}", ids.0 + 1));
    if editor.rows().len() > count {
        ids.next();
    }
    id
}

/// What HomeSectionsEditor.cs and ProfileHomeLayout.cs did with random layouts and edits.
#[test]
fn edits_and_saves_are_those_of_the_first_version() {
    let cases = include_str!("../../tests/fixtures/home-layout-editors.json");
    let cases: Vec<EditorCase> = serde_json::from_str(cases).unwrap();
    assert_eq!(cases.len(), 60);
    for (number, case) in cases.into_iter().enumerate() {
        let (rows, saved) = (case.rows, case.saved);
        let mut editor = Editor::new(HomeLayout { rows, saved });
        let mut ids = Ids(0);
        for (at, StepCase { step, shown }) in case.steps.into_iter().enumerate() {
            let said = play(&mut editor, step.edit, &mut ids);
            assert_eq!(said, step.said, "case {number}, step {at}");
            let now = editor.rows().iter();
            let now: Vec<_> = now
                .map(|row| format!("{}{}", if row.hidden { "-" } else { "" }, row.id))
                .collect();
            assert_eq!(now, shown, "case {number}, step {at}");
        }
        assert_eq!(editor.has_changes(), case.has_changes, "case {number}");
        let overrides = editor.overrides(|| ids.next());
        assert_eq!(overrides, case.overrides, "case {number}");
    }
}
