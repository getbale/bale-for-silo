//! What Customize Home's Add row offers (TVHomeCustomizeOverlay's sources): the server's recipes, the profile's own
//! collections and those of the libraries.

use std::collections::HashSet;
use std::panic::resume_unwind;

use serde::Serialize;

use super::Fields;
use super::home_rows::stored_config;
use crate::api::{Api, ApiError};
use crate::catalog::rows::is_visible_type;
use crate::dotnet::lower;
use crate::grid_calls::library_shelves;
use crate::home_layout::in_words;
use crate::name_order::{Case, compare_names};
use crate::page_calls::{at_once, unless_ended};

/// `AddRowCatalog`, but for what depends on the viewer's language ([`RowChoices::sorted`] for the names).
#[derive(Debug, Default, Serialize)]
pub struct RowChoices {
    /// Under the official headings, in their order.
    pub recipes: Vec<RecipeChoice>,
    /// Under headings of the server's own, which come after them by name.
    pub other_recipes: Vec<RecipeChoice>,
    pub own: Vec<OwnCollection>,
    /// Not in the order they are shown in: that is by title.
    pub server: Vec<CollectionChoice>,
}

impl RowChoices {
    /// What every server has, for when nothing of this one can be read.
    pub fn curated() -> Self {
        Self {
            recipes: curated_recipes(),
            ..Self::default()
        }
    }

    /// In the order they are shown in, with all recipes in the first list.
    pub fn sorted(mut self) -> Self {
        self.other_recipes.sort_by(|a, b| {
            // Two headings are never mixed, however alike the language finds them.
            compare_names(&a.group, &b.group, Case::Counts).then_with(|| a.group.cmp(&b.group))
        });
        self.recipes.append(&mut self.other_recipes);
        self.server
            .sort_by(|a, b| compare_names(&a.title, &b.title, Case::Ignored));
        self
    }
}

/// `RecipeChoice`: one preset of a recipe, under its heading.
#[derive(Debug, Serialize)]
pub struct RecipeChoice {
    pub group: String,
    pub section_type: String,
    pub key: String,
    pub title: String,
    pub description: String,
    /// Canonical JSON; None for an empty one.
    pub config: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct OwnCollection {
    pub id: String,
    pub name: String,
    /// 0 also when the server doesn't say.
    pub item_count: i64,
}

/// `CollectionChoice`, with the library's name as its detail.
#[derive(Debug, Serialize)]
pub struct CollectionChoice {
    pub collection_id: String,
    pub title: String,
    pub is_user_collection: bool,
    pub detail: String,
}

const KEEP_WATCHING: &str = "Keep Watching";
const WHATS_NEW: &str = "What's New";
const POPULAR: &str = "Popular";
const FOR_YOU: &str = "For You";
const MOODS: &str = "Moods & Discovery";

const GROUPS: [&str; 5] = [KEEP_WATCHING, WHATS_NEW, POPULAR, FOR_YOU, MOODS];

/// Collections have lists of their own; the others aren't for a profile to add.
const NOT_OFFERED: [&str; 4] = [
    "collection",
    "collection_posters",
    "custom_filter",
    "next_up",
];

/// A source that can't be read costs only itself, and the recipes have a stand-in.
pub fn choices(api: Api) -> Result<RowChoices, ApiError> {
    let (recipes, own, server) = std::thread::scope(|scope| {
        let recipes = scope.spawn(|| recipes(api));
        let own = scope.spawn(|| own_collections(api));
        let server = library_collections(api);
        let recipes = recipes.join().unwrap_or_else(|panic| resume_unwind(panic));
        let own = own.join().unwrap_or_else(|panic| resume_unwind(panic));
        (recipes, own, server)
    });
    let recipes = unless_ended(recipes)?.filter(|recipes| !recipes.is_empty());
    let place = |choice: &RecipeChoice| GROUPS.iter().position(|group| *group == choice.group);
    let (mut recipes, other_recipes): (Vec<_>, Vec<_>) = recipes
        .unwrap_or_else(curated_recipes)
        .into_iter()
        .partition(|choice| place(choice).is_some());
    recipes.sort_by_key(place);
    let own = unless_ended(own)?.unwrap_or_default();
    // A personal collection the household shares is in a library's list too: the profile's own stay out of it.
    let ids = own.iter().map(|collection| (true, collection.id.clone()));
    let mut seen: HashSet<_> = ids.collect();
    let mut server = unless_ended(server)?.unwrap_or_default();
    server.retain(|c| seen.insert((c.is_user_collection, c.collection_id.clone())));
    Ok(RowChoices {
        recipes,
        other_recipes,
        own,
        server,
    })
}

/// TVHomeCustomizeOverlay.recipesGrid: the presets of every recipe a profile may add, each key once.
fn recipes(api: Api) -> Result<Vec<RecipeChoice>, ApiError> {
    let answer = api.get_bytes("/api/v2/sections/recipes", &[])?;
    let mut choices = Vec::new();
    for category in Fields::read(&answer)?.list("categories") {
        let group = group_title(&category.get::<String>("category").unwrap_or_default());
        for recipe in category.list("recipes") {
            choices.extend(presets(&recipe, &group));
        }
    }
    let mut seen = HashSet::new();
    choices.retain(|choice| seen.insert(choice.key.clone()));
    Ok(choices)
}

fn presets(recipe: &Fields, group: &str) -> Vec<RecipeChoice> {
    let section_type: Option<String> = recipe.get("type");
    let Some(section_type) = section_type.filter(|kind| !NOT_OFFERED.contains(&kind.as_str()))
    else {
        return Vec::new();
    };
    if recipe.get("admin_only") == Some(true) {
        return Vec::new();
    }
    let presets = recipe.list("presets");
    let choices = presets.iter().filter_map(|preset| {
        let key: String = preset.get("key")?;
        // Without its config it would be another row.
        let config = stored_config(preset, "default_params").ok()?;
        (!key.is_empty()).then(|| RecipeChoice {
            group: group.to_owned(),
            section_type: section_type.clone(),
            title: preset.get("display_name").unwrap_or_else(|| key.clone()),
            description: preset.get("description_short").unwrap_or_default(),
            config: config.filter(|config| config != "{}"),
            key,
        })
    });
    choices.collect()
}

/// SectionRecipePresentation.categoryTitle (the English strings of home.addRow.group*).
fn group_title(category: &str) -> String {
    let title = match lower(category).as_str() {
        "keep_watching" | "personal" | "watch_activity" => KEEP_WATCHING,
        "whats_new" | "library_staples" | "new" | "fresh" => WHATS_NEW,
        "popular" | "trending" | "community" | "social" => POPULAR,
        "for_you" | "personalized" | "recommendations" => FOR_YOU,
        "moods" | "mood" | "discovery" | "curated" | "seasonal" | "editorial" => MOODS,
        "hand_picked" => "Your Collections",
        _ => return in_words(category),
    };
    title.to_owned()
}

/// APIv2RecipeCatalog.curatedFallback: recipes of every server, offered when its gallery can't be read.
pub fn curated_recipes() -> Vec<RecipeChoice> {
    let recipe = |group: &str, key: &str, title: &str, description: &str| RecipeChoice {
        group: group.to_owned(),
        section_type: key.to_owned(),
        key: key.to_owned(),
        title: title.to_owned(),
        description: description.to_owned(),
        config: None,
    };
    vec![
        recipe(
            KEEP_WATCHING,
            "continue_watching",
            "Continue Watching",
            "Pick up movies and episodes where you left off.",
        ),
        recipe(
            KEEP_WATCHING,
            "watchlist",
            "My Watchlist",
            "Titles you saved to watch later.",
        ),
        recipe(
            KEEP_WATCHING,
            "favorites",
            "Favorites",
            "Movies and shows you've hearted.",
        ),
        recipe(
            WHATS_NEW,
            "recently_added",
            "Recently Added",
            "Newest additions across your libraries.",
        ),
        recipe(
            WHATS_NEW,
            "recently_released",
            "Recently Released",
            "Fresh theatrical and streaming releases in your library.",
        ),
        recipe(
            POPULAR,
            "trending_on_server",
            "Trending on Server",
            "What people on this server are watching right now.",
        ),
        recipe(
            POPULAR,
            "most_watched",
            "Most Watched",
            "All-time favorites with the most plays on this server.",
        ),
        recipe(
            FOR_YOU,
            "recommended_for_you",
            "Recommended for You",
            "Tailored picks based on your watch history.",
        ),
        recipe(
            FOR_YOU,
            "because_you_watched",
            "Because You Watched",
            "Similar titles inspired by something you recently enjoyed.",
        ),
    ]
}

fn own_collections(api: Api) -> Result<Vec<OwnCollection>, ApiError> {
    let answer = api.get_bytes("/api/v2/collections", &[])?;
    let collections = Fields::read(&answer)?.list("items");
    let own = collections.iter().filter_map(|collection| {
        let id: String = collection.get("id")?;
        (!id.is_empty()).then(|| OwnCollection {
            id,
            name: collection.get("name").unwrap_or_default(),
            item_count: collection.get("item_count").unwrap_or_default(),
        })
    });
    Ok(own.collect())
}

/// The collections of every library TV shows, in the libraries' order. A library whose list can't be read has none.
fn library_collections(api: Api) -> Result<Vec<CollectionChoice>, ApiError> {
    let answer = api.get_bytes("/api/v2/user/libraries", &[])?;
    let libraries = Fields::read(&answer)?.list("items");
    let shown = libraries.iter().filter_map(|library| {
        let kind: Option<String> = library.get("type");
        let id: String = library.get("id")?;
        let name: String = library.get("name").unwrap_or_default();
        (!id.is_empty() && is_visible_type(kind.as_deref())).then_some((id, name))
    });
    let shown: Vec<_> = shown.collect();
    let mut choices = Vec::new();
    let lists = at_once(&shown, |(id, _)| library_shelves(api, id));
    for (shelves, (_, library)) in lists.into_iter().zip(&shown) {
        for shelf in unless_ended(shelves)?.unwrap_or_default() {
            choices.extend(shelf.collections.into_iter().filter_map(|collection| {
                Some(CollectionChoice {
                    collection_id: collection.id.filter(|id| !id.is_empty())?,
                    title: collection.title.unwrap_or_default(),
                    is_user_collection: shelf.user_collections,
                    detail: library.clone(),
                })
            }));
        }
    }
    Ok(choices)
}

#[cfg(test)]
mod tests;
