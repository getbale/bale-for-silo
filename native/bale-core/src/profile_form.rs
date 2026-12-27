//! `ProfileForm`'s and `ProfileAccessLimits`' rules (TvCreateProfileViewModel.kt, TvEditProfileViewModel.kt,
//! ProfileAccessLimits.kt). C# keeps the form's state, the request models and the PIN itself: only the PIN's
//! length and flags come here.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use crate::dotnet::{eq_ignore_case, is_blank, ordinal_cmp};

pub const RATINGS: [&str; 5] = ["G", "PG", "PG-13", "R", "NC-17"];

/// The limit Child sets when the rating is untouched.
const CHILD_RATING: &str = "PG";
const PIN_LENGTH: usize = 4;

/// A library id; null only when the server's list holds a null.
type LibraryId = Option<String>;

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct AccessLimits {
    pub max_content_rating: Option<String>,
    pub library_restrictions_enabled: bool,
    pub allowed_library_ids: Vec<LibraryId>,
}

impl AccessLimits {
    pub fn allowlist_changed_from(&self, loaded: &AccessLimits) -> bool {
        let ids = |limits: &'_ AccessLimits| -> HashSet<LibraryId> {
            limits.allowed_library_ids.iter().cloned().collect()
        };
        self.library_restrictions_enabled != loaded.library_restrictions_enabled
            || (self.library_restrictions_enabled && ids(self) != ids(loaded))
    }

    /// Restrictions are on, changed, and leave no library the household can assign.
    pub fn needs_library(
        &self,
        loaded: Option<&AccessLimits>,
        assignable: Option<&[LibraryId]>,
    ) -> bool {
        self.library_restrictions_enabled
            && loaded.is_none_or(|loaded| self.allowlist_changed_from(loaded))
            && !self
                .allowed_library_ids
                .iter()
                .any(|id| is_assignable(id, assignable))
    }
}

/// An unknown list (null) is not an empty list: every library counts.
fn is_assignable(id: &LibraryId, assignable: Option<&[LibraryId]>) -> bool {
    assignable.is_none_or(|assignable| assignable.contains(id))
}

#[derive(Deserialize)]
pub struct AllowlistArgs {
    pub access: AccessLimits,
    pub loaded: AccessLimits,
}

#[derive(Deserialize)]
pub struct NeedsLibraryArgs {
    pub access: AccessLimits,
    pub loaded: Option<AccessLimits>,
    pub assignable: Option<Vec<LibraryId>>,
}

#[derive(Deserialize)]
pub struct ChildArgs {
    pub child: bool,
    pub max_content_rating: Option<String>,
    pub library_restrictions_enabled: bool,
    pub rating_touched: bool,
    pub libraries_touched: bool,
}

/// What switching Child does to the limits.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct ChildChange {
    /// Every limit and touched flag goes back to its default; the other fields repeat that.
    pub reset: bool,
    pub max_content_rating: Option<String>,
    pub library_restrictions_enabled: bool,
    pub clear_libraries: bool,
}

/// Child fills untouched defaults; disabling Child clears the visible limits.
pub fn with_child(args: ChildArgs) -> ChildChange {
    if !args.child {
        return ChildChange {
            reset: true,
            max_content_rating: None,
            library_restrictions_enabled: false,
            clear_libraries: true,
        };
    }
    let fill_rating = !args.rating_touched && args.max_content_rating.is_none();
    let fill_libraries = !args.libraries_touched && !args.library_restrictions_enabled;
    ChildChange {
        reset: false,
        max_content_rating: if fill_rating {
            Some(CHILD_RATING.to_owned())
        } else {
            args.max_content_rating
        },
        library_restrictions_enabled: args.library_restrictions_enabled || fill_libraries,
        clear_libraries: fill_libraries,
    }
}

/// The ladder, with a current rating outside it first and "any" (null) last.
pub fn rating_options(current: Option<&str>) -> Vec<Option<String>> {
    current
        .filter(|current| !RATINGS.contains(current))
        .into_iter()
        .chain(RATINGS)
        .map(|rating| Some(rating.to_owned()))
        .chain([None])
        .collect()
}

pub fn rating_caption(ceiling: Option<&str>) -> String {
    match ceiling {
        None => "Can watch titles of any rating.".to_owned(),
        Some(ceiling) => format!("Can watch titles rated {ceiling} and below."),
    }
}

#[derive(Deserialize)]
pub struct OtherProfile {
    pub id: Option<String>,
    pub name: Option<String>,
}

#[derive(Deserialize)]
pub struct ValidateArgs {
    /// Null for a new profile.
    pub profile_id: Option<String>,
    pub name: Option<String>,
    pub profiles: Vec<OtherProfile>,
    pub pin_enabled: bool,
    pub pin_length: usize,
    pub access: AccessLimits,
    pub loaded: Option<AccessLimits>,
    pub assignable: Option<Vec<LibraryId>>,
}

/// The first problem, in the official app's order, or null.
pub fn validate(args: &ValidateArgs) -> Option<&'static str> {
    if is_blank(args.name.as_deref()) {
        return Some("Profile name is required");
    }
    let name = args.name.as_deref().unwrap_or_default().trim();
    if args.profiles.iter().any(|profile| {
        profile.id != args.profile_id
            && eq_ignore_case(profile.name.as_deref().map(str::trim), name)
    }) {
        return Some("A profile with this name already exists");
    }
    // An edit with the PIN on and no new digits keeps the stored PIN.
    let editing = args.profile_id.is_some();
    if args.pin_enabled && (!editing || args.pin_length > 0) && args.pin_length != PIN_LENGTH {
        return Some("PIN must be 4 digits");
    }
    if args
        .access
        .needs_library(args.loaded.as_ref(), args.assignable.as_deref())
    {
        return Some("Select at least one library for this profile.");
    }
    None
}

#[derive(Deserialize)]
pub struct PinArgs {
    pub pin_enabled: bool,
    pub pin_length: usize,
    pub loaded_has_pin: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PinChange {
    Keep,
    Set,
    Clear,
}

/// New digits set, switching off a stored PIN removes it, anything else keeps it.
pub fn pin_change(args: PinArgs) -> PinChange {
    if args.pin_enabled && args.pin_length > 0 {
        PinChange::Set
    } else if !args.pin_enabled && args.loaded_has_pin {
        PinChange::Clear
    } else {
        PinChange::Keep
    }
}

#[derive(Deserialize)]
pub struct UpdateArgs {
    pub access: AccessLimits,
    pub loaded: AccessLimits,
    pub assignable: Option<Vec<LibraryId>>,
}

/// Which limits an edit sends; a null field is left out of the request.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct UpdateChanges {
    pub max_content_rating: Option<String>,
    pub clear_rating: bool,
    pub library_restrictions_enabled: Option<bool>,
    pub allowed_library_ids: Option<Vec<LibraryId>>,
}

pub fn update(args: &UpdateArgs) -> UpdateChanges {
    let (access, loaded) = (&args.access, &args.loaded);
    let rating_changed = access.max_content_rating != loaded.max_content_rating;
    let restricted = access.library_restrictions_enabled;
    UpdateChanges {
        max_content_rating: access.max_content_rating.clone().filter(|_| rating_changed),
        clear_rating: rating_changed && access.max_content_rating.is_none(),
        library_restrictions_enabled: (restricted != loaded.library_restrictions_enabled)
            .then_some(restricted),
        allowed_library_ids: access.allowlist_changed_from(loaded).then(|| {
            if !restricted {
                return Vec::new();
            }
            let mut ids: Vec<LibraryId> = access
                .allowed_library_ids
                .iter()
                .filter(|id| is_assignable(id, args.assignable.as_deref()))
                .cloned()
                .collect();
            ids.sort_by(|a, b| ordinal_cmp(a.as_deref(), b.as_deref()));
            ids
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn limits(rating: Option<&str>, restricted: bool, ids: &[&str]) -> AccessLimits {
        AccessLimits {
            max_content_rating: rating.map(str::to_owned),
            library_restrictions_enabled: restricted,
            allowed_library_ids: ids.iter().map(|id| Some((*id).to_owned())).collect(),
        }
    }

    fn valid() -> ValidateArgs {
        ValidateArgs {
            profile_id: None,
            name: Some("New".to_owned()),
            profiles: Vec::new(),
            pin_enabled: false,
            pin_length: 0,
            access: AccessLimits::default(),
            loaded: None,
            assignable: None,
        }
    }

    #[test]
    fn the_first_problem_wins() {
        let mut args = valid();
        assert_eq!(validate(&args), None);
        args.access = limits(None, true, &[]);
        assert_eq!(
            validate(&args),
            Some("Select at least one library for this profile.")
        );
        args.pin_enabled = true;
        args.pin_length = 3;
        assert_eq!(validate(&args), Some("PIN must be 4 digits"));
        args.profiles = vec![OtherProfile {
            id: Some("1".to_owned()),
            name: Some(" nEW\u{a0}".to_owned()),
        }];
        assert_eq!(
            validate(&args),
            Some("A profile with this name already exists")
        );
        args.name = Some("\u{3000}".to_owned());
        assert_eq!(validate(&args), Some("Profile name is required"));
    }

    #[test]
    fn an_edit_may_keep_its_pin() {
        let mut args = valid();
        args.pin_enabled = true;
        assert_eq!(validate(&args), Some("PIN must be 4 digits"));
        args.profile_id = Some("1".to_owned());
        assert_eq!(validate(&args), None);
    }

    #[test]
    fn updates_send_only_changes_in_ordinal_order() {
        let same = UpdateArgs {
            access: limits(Some("PG"), true, &["b", "a"]),
            loaded: limits(Some("PG"), true, &["a", "b"]),
            assignable: Some(Vec::new()),
        };
        assert_eq!(
            update(&same),
            UpdateChanges {
                max_content_rating: None,
                clear_rating: false,
                library_restrictions_enabled: None,
                allowed_library_ids: None,
            }
        );
        let changed = UpdateArgs {
            access: limits(None, true, &["b", "\u{ffff}", "😀", "B", "gone"]),
            loaded: limits(Some("PG"), false, &[]),
            assignable: Some(
                ["\u{ffff}", "😀", "B", "b"]
                    .map(|id| Some(id.to_owned()))
                    .to_vec(),
            ),
        };
        let changes = update(&changed);
        assert!(changes.clear_rating);
        assert_eq!(changes.library_restrictions_enabled, Some(true));
        assert_eq!(
            changes.allowed_library_ids,
            Some(
                ["B", "b", "😀", "\u{ffff}"]
                    .map(|id| Some(id.to_owned()))
                    .to_vec()
            )
        );
    }

    #[test]
    fn unknown_ratings_lead_the_options() {
        assert_eq!(rating_options(Some("TV-Y7"))[0].as_deref(), Some("TV-Y7"));
        assert_eq!(rating_options(Some("R")).len(), 6);
        assert_eq!(rating_options(None).last(), Some(&None));
    }

    /// Two profiles' limits, the libraries there are, and three answers: whether the list changed, and whether a library is
    /// missing from an edit and from a new profile.
    type RecordedLimits = (
        AccessLimits,
        AccessLimits,
        Option<Vec<LibraryId>>,
        bool,
        bool,
        bool,
    );

    #[derive(Deserialize)]
    struct Recorded {
        limits: Vec<RecordedLimits>,
        /// A rating, the choices beside it, and what is said about it.
        ratings: Vec<(Option<String>, Vec<Option<String>>, String)>,
    }

    /// Random limits and what the C# original answered.
    #[test]
    fn limits_and_ratings_are_as_recorded() {
        let samples = include_str!("../tests/fixtures/profile-rules.json");
        let samples: Recorded = serde_json::from_str(samples).unwrap();
        assert!(samples.limits.len() >= 300 && samples.ratings.len() > 40);
        for (number, sample) in samples.limits.into_iter().enumerate() {
            let (access, loaded, assignable, is_changed, edit, new) = sample;
            let known = assignable.as_deref();
            let answers = (
                access.allowlist_changed_from(&loaded),
                access.needs_library(Some(&loaded), known),
                access.needs_library(None, known),
            );
            assert_eq!(answers, (is_changed, edit, new), "limits {number}");
        }
        for (rating, options, caption) in samples.ratings {
            assert_eq!(rating_options(rating.as_deref()), options);
            assert_eq!(rating_caption(rating.as_deref()), caption);
        }
    }
}
