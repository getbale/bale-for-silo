//! The Customize Home page's list edits (`HomeSectionsEditor.cs`; silo-apple HomeSectionsEditorModel.swift). Hidden
//! rows keep their slots in the full list, so moving visible rows never disturbs the admin order around them. Results
//! are indexes into the caller's rows, so C# keeps the records it has.

use serde::{Deserialize, Serialize};

use crate::dotnet::eq_ignore_case;
use crate::home_layout::config::{self, InvalidConfig};
use crate::home_layout::{display_title, is_collection_type, next_append_position};

/// What a move or show/hide needs to know of a row.
#[derive(Deserialize)]
pub struct Slot {
    pub id: String,
    pub hidden: bool,
    pub is_custom: bool,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Action {
    /// One place up (-1) or down (1) within the visible group, never past its ends.
    Move {
        offset: i64,
    },
    /// A hidden row is shown and put first.
    MoveToTop,
    /// To the end of the visible slots.
    MoveToBottom,
    SetHidden {
        hidden: bool,
    },
    /// Only rows the profile added (Yours).
    RemoveCustom,
}

#[derive(Deserialize)]
pub struct EditArgs {
    rows: Vec<Slot>,
    id: String,
    action: Action,
}

/// The new order as indexes into the old rows, and the one old row whose hidden flag flips.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Edit {
    order: Vec<usize>,
    toggled: Option<usize>,
}

/// `None` when the action changes nothing.
pub fn edit(args: &EditArgs) -> Option<Edit> {
    let rows = &args.rows;
    let index = rows.iter().position(|row| row.id == args.id)?;
    let mut order: Vec<usize> = (0..rows.len()).collect();
    let toggled = match args.action {
        Action::Move { offset } => {
            return reorder_visible(args, |visible, at| {
                let to = usize::try_from(at as i64 + offset).ok()?;
                (to < visible.len()).then(|| visible.swap(at, to))
            });
        }
        Action::MoveToTop if !rows[index].hidden => {
            return reorder_visible(args, |visible, at| {
                (at > 0).then(|| visible[..=at].rotate_right(1))
            });
        }
        Action::MoveToTop => {
            order[..=index].rotate_right(1);
            Some(index)
        }
        Action::MoveToBottom => {
            return reorder_visible(args, |visible, at| {
                (at + 1 < visible.len()).then(|| visible[at..].rotate_left(1))
            });
        }
        Action::SetHidden { hidden } => {
            if rows[index].hidden == hidden {
                return None;
            }
            Some(index)
        }
        Action::RemoveCustom => {
            if !rows[index].is_custom {
                return None;
            }
            order.remove(index);
            None
        }
    };
    Some(Edit { order, toggled })
}

/// Reorders only the visible slots; every hidden row stays at its index. `change` gets the visible rows and the
/// edited row's place among them.
fn reorder_visible(
    args: &EditArgs,
    change: impl FnOnce(&mut Vec<usize>, usize) -> Option<()>,
) -> Option<Edit> {
    let rows = &args.rows;
    let slots: Vec<usize> = (0..rows.len()).filter(|&i| !rows[i].hidden).collect();
    let at = slots.iter().position(|&i| rows[i].id == args.id)?;
    let mut visible = slots.clone();
    change(&mut visible, at)?;
    let mut order: Vec<usize> = (0..rows.len()).collect();
    for (slot, row) in slots.into_iter().zip(visible) {
        order[slot] = row;
    }
    Some(Edit {
        order,
        toggled: None,
    })
}

/// What adding a row needs to know of the rows that are there.
#[derive(Deserialize)]
pub struct AddRow {
    id: String,
    section_type: String,
    title: String,
    default_title: String,
    featured: bool,
    item_limit: i64,
    hidden: bool,
    position: i64,
    config: Option<String>,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Addition {
    Recipe {
        section_type: String,
        config: Option<String>,
    },
    Collection {
        id: String,
        user: bool,
    },
}

#[derive(Deserialize)]
pub struct AddArgs {
    rows: Vec<AddRow>,
    title: String,
    addition: Addition,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AddOutcome {
    /// Nothing changes.
    None,
    /// The hidden row at this index already is the wanted row: show it.
    Show { row: usize },
    /// A new Yours row goes to the end; the caller makes its id.
    Append {
        position: i64,
        config: Option<String>,
    },
    /// A config that can't be read: the wanted one, or that of the row at this index.
    InvalidConfig { row: Option<usize> },
}

/// addRecipeRow / addCollectionRow: a hidden row of the same recipe or collection and title, otherwise at its
/// defaults, is shown again instead of adding a second one.
pub fn add(args: &AddArgs) -> AddOutcome {
    let wanted = match &args.addition {
        Addition::Recipe { config, .. } => config::canonical(config.as_deref()),
        Addition::Collection { id, user } => Ok(Some(config::single(collection_key(*user), id))),
    };
    let Ok(config) = wanted else {
        return AddOutcome::InvalidConfig { row: None };
    };
    for (index, row) in args.rows.iter().enumerate() {
        if !row.hidden {
            continue;
        }
        let Ok(same) = shows(row, &args.addition, config.as_deref()) else {
            return AddOutcome::InvalidConfig { row: Some(index) };
        };
        let title = || display_title(&row.title, &row.default_title, &row.section_type);
        if same
            && row.item_limit == 20
            && !row.featured
            && eq_ignore_case(Some(&title()), &args.title)
        {
            // Rows are edited by id, so with a repeated id the first one decides.
            return match args.rows.iter().position(|other| other.id == row.id) {
                Some(first) if args.rows[first].hidden => AddOutcome::Show { row: first },
                _ => AddOutcome::None,
            };
        }
    }
    AddOutcome::Append {
        position: next_append_position(args.rows.iter().map(|row| row.position)),
        config,
    }
}

fn shows(
    row: &AddRow,
    addition: &Addition,
    canonical: Option<&str>,
) -> Result<bool, InvalidConfig> {
    let config = row.config.as_deref();
    Ok(match addition {
        Addition::Recipe { section_type, .. } => {
            eq_ignore_case(Some(&row.section_type), section_type)
                && config::canonical(config)?.as_deref() == canonical
        }
        Addition::Collection { id, user } => {
            is_collection_type(&row.section_type)
                && config::string_member(config, collection_key(*user))?.as_ref() == Some(id)
        }
    })
}

fn collection_key(user: bool) -> &'static str {
    if user {
        super::USER_COLLECTION_ID
    } else {
        super::LIBRARY_COLLECTION_ID
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Rows "a", "b"...; upper case is hidden.
    fn run(rows: &str, id: &str, action: Action) -> Option<(String, Option<usize>)> {
        let slot = |c: char| Slot {
            id: c.to_lowercase().to_string(),
            hidden: c.is_uppercase(),
            is_custom: c == 'c',
        };
        let args = EditArgs {
            rows: rows.chars().map(slot).collect(),
            id: id.into(),
            action,
        };
        edit(&args).map(|edit| {
            let rows: Vec<char> = rows.chars().collect();
            (edit.order.iter().map(|&i| rows[i]).collect(), edit.toggled)
        })
    }

    #[test]
    fn moves_skip_hidden_rows() {
        let order = |text: &str| Some((text.to_owned(), None));
        assert_eq!(run("aHbc", "b", Action::Move { offset: -1 }), order("bHac"));
        assert_eq!(run("aHbc", "a", Action::Move { offset: -1 }), None);
        assert_eq!(run("aHbc", "c", Action::Move { offset: 1 }), None);
        assert_eq!(run("aHbc", "h", Action::Move { offset: 1 }), None);
        assert_eq!(run("aHbc", "c", Action::MoveToTop), order("cHab"));
        assert_eq!(run("aHbc", "a", Action::MoveToBottom), order("bHca"));
        assert_eq!(run("aHbcD", "c", Action::MoveToBottom), None);
        assert_eq!(run("aHb", "x", Action::MoveToTop), None);
    }

    #[test]
    fn shows_hides_and_removes() {
        assert_eq!(
            run("abH", "h", Action::MoveToTop),
            Some(("Hab".into(), Some(2)))
        );
        assert_eq!(
            run("ab", "b", Action::SetHidden { hidden: true }),
            Some(("ab".into(), Some(1)))
        );
        assert_eq!(run("ab", "b", Action::SetHidden { hidden: false }), None);
        assert_eq!(
            run("acb", "c", Action::RemoveCustom),
            Some(("ab".into(), None))
        );
        assert_eq!(run("acb", "a", Action::RemoveCustom), None);
    }
}
