//! A new profile, or the change of one, as the viewer fills it in (TvCreateProfileViewModel.kt,
//! TvEditProfileViewModel.kt). The rules are profile_form.rs's. It holds a PIN: no `Debug`.

use std::collections::HashSet;

use serde_json::{Map, Value};

use super::Member;
use crate::avatar_presets::{self, EffectiveArgs, Preset, effective_reference, preview_tint};
use crate::catalog::address::Address;
use crate::dotnet::ordinal_cmp;
use crate::profile_form::{
    self, AccessLimits, ChildArgs, OtherProfile, PinArgs, PinChange, UpdateArgs, ValidateArgs,
};

/// What the profile may watch, and which of it the viewer has set.
#[derive(Clone, Default, PartialEq)]
pub struct Access {
    is_child: bool,
    limits: AccessLimits,
    rating_touched: bool,
    libraries_touched: bool,
}

impl Access {
    fn of(member: &Member) -> Self {
        let profile = &member.profile;
        let rating = profile.max_content_rating.clone();
        // Each once, however often the server names it.
        let mut allowed = profile.allowed_library_ids.clone().unwrap_or_default();
        let mut seen = HashSet::new();
        allowed.retain(|id| seen.insert(id.clone()));
        Self {
            is_child: member.is_child(),
            limits: AccessLimits {
                max_content_rating: rating.filter(|rating| !rating.is_empty()),
                library_restrictions_enabled: profile.library_restrictions_enabled == Some(true),
                allowed_library_ids: allowed,
            },
            ..Self::default()
        }
    }

    pub fn is_child(&self) -> bool {
        self.is_child
    }

    /// None: any rating.
    pub fn rating(&self) -> Option<&str> {
        self.limits.max_content_rating.as_deref()
    }

    pub fn has_all_libraries(&self) -> bool {
        !self.limits.library_restrictions_enabled
    }

    pub fn allows(&self, library: &str) -> bool {
        let mut allowed = self.limits.allowed_library_ids.iter();
        allowed.any(|id| id.as_deref() == Some(library))
    }

    /// A child gets limits where the viewer has set none; whoever isn't one any more has none.
    pub fn set_child(&mut self, is_child: bool) {
        let change = profile_form::with_child(ChildArgs {
            child: is_child,
            max_content_rating: self.limits.max_content_rating.take(),
            library_restrictions_enabled: self.limits.library_restrictions_enabled,
            rating_touched: self.rating_touched,
            libraries_touched: self.libraries_touched,
        });
        if change.reset {
            *self = Self::default();
            return;
        }
        self.is_child = true;
        self.limits.max_content_rating = change.max_content_rating;
        self.limits.library_restrictions_enabled = change.library_restrictions_enabled;
        if change.clear_libraries {
            self.limits.allowed_library_ids.clear();
        }
    }

    pub fn set_rating(&mut self, rating: Option<String>) {
        self.limits.max_content_rating = rating;
        self.rating_touched = true;
    }

    pub fn allow_all_libraries(&mut self) {
        self.limits.library_restrictions_enabled = false;
        self.libraries_touched = true;
    }

    /// The first library that is picked takes the place of all of them; after that, each pick turns one on or off.
    pub fn toggle_library(&mut self, library: &str) {
        self.libraries_touched = true;
        let had_all = !std::mem::replace(&mut self.limits.library_restrictions_enabled, true);
        let is_allowed = self.allows(library);
        let allowed = &mut self.limits.allowed_library_ids;
        if !is_allowed {
            allowed.push(Some(library.to_owned()));
        } else if !had_all {
            allowed.retain(|id| id.as_deref() != Some(library));
        }
    }
}

#[derive(Clone, PartialEq)]
pub struct ProfileForm {
    /// None: a new profile.
    id: Option<String>,
    pub name: String,
    avatar: Option<String>,
    /// Of `avatar`, as the server has it.
    picture: Option<Address>,
    style: String,
    seed: Option<String>,
    batch: i32,
    pub access: Access,
    loaded: Option<Access>,
    had_pin: bool,
    has_pin: bool,
    pin: String,
    /// What Bale doesn't show, and keeps.
    quality_preference: Option<String>,
    subtitle_mode: Option<String>,
}

impl Default for ProfileForm {
    fn default() -> Self {
        Self {
            id: None,
            name: String::new(),
            avatar: None,
            picture: None,
            style: avatar_presets::DEFAULT_STYLE_ID.to_owned(),
            seed: None,
            batch: 0,
            access: Access::default(),
            loaded: None,
            had_pin: false,
            has_pin: false,
            pin: String::new(),
            quality_preference: None,
            subtitle_mode: None,
        }
    }
}

impl ProfileForm {
    /// To change this profile.
    pub fn of(member: &Member) -> Self {
        let profile = &member.profile;
        let (style, seed) = match avatar_presets::parse(profile.avatar.as_deref()) {
            Some(preset) => (preset.style_id, Some(preset.seed)),
            None => (avatar_presets::DEFAULT_STYLE_ID.to_owned(), None),
        };
        let access = Access::of(member);
        Self {
            id: profile.id.clone(),
            name: member.name().to_owned(),
            avatar: profile.avatar.clone(),
            picture: member.picture.clone(),
            style,
            seed,
            batch: 0,
            access: access.clone(),
            loaded: Some(access),
            had_pin: member.has_pin(),
            has_pin: member.has_pin(),
            pin: String::new(),
            quality_preference: profile.quality_preference.clone(),
            subtitle_mode: profile.subtitle_mode.clone(),
        }
    }

    pub fn id(&self) -> Option<&str> {
        self.id.as_deref()
    }

    pub fn has_name(&self) -> bool {
        !self.name.trim().is_empty()
    }

    // ---- The picture

    pub fn style(&self) -> &str {
        &self.style
    }

    /// Which of the style's sets of pictures the chosen one is from.
    pub fn batch(&self) -> i32 {
        self.batch
    }

    /// What the profile is saved with.
    pub fn avatar(&self) -> String {
        effective_reference(&EffectiveArgs {
            style_id: self.style.clone(),
            selected_seed: self.seed.clone(),
            batch: self.batch,
            name: Some(self.name.clone()),
            fallback_avatar: self.avatar.clone(),
        })
    }

    /// The profile's own picture, or the one chosen here.
    pub fn picture(&self) -> Option<Address> {
        let avatar = self.avatar();
        let own = self.picture.clone();
        own.filter(|_| self.avatar.as_ref() == Some(&avatar))
            .or_else(|| avatar_presets::parse(Some(&avatar))?.picture())
    }

    /// Behind the picture while it loads.
    pub fn tint(&self) -> u32 {
        preview_tint(&self.name, &self.avatar())
    }

    pub fn select_style(&mut self, style: &str) {
        style.clone_into(&mut self.style);
        self.batch = 0;
        self.avatar = None;
        self.picture = None;
        self.seed = None;
    }

    /// `batch`: which set of its style it is from, so that the page opens on it again.
    pub fn select_picture(&mut self, preset: &Preset, batch: i32) {
        self.batch = batch;
        self.style.clone_from(&preset.style_id);
        self.avatar = Some(preset.reference());
        self.seed = Some(preset.seed.clone());
        self.picture = None;
    }

    // ---- The PIN

    pub fn has_pin(&self) -> bool {
        self.has_pin
    }

    pub fn remove_pin(&mut self) {
        self.has_pin = false;
        self.pin.clear();
    }

    /// TvProfileForm.kt: nothing entered leaves the PIN as it is; only [`Self::remove_pin`] takes it away.
    pub fn set_pin(&mut self, digits: &str) {
        let digits = digits.chars().filter(char::is_ascii_digit);
        self.pin = digits.take(4).collect();
        self.has_pin |= !self.pin.is_empty();
    }

    // ---- To the server

    /// Why it can't be saved. `assignable`: the libraries there are; None: not known.
    pub fn problem(
        &self,
        others: &[Member],
        assignable: Option<&[Option<String>]>,
    ) -> Option<&'static str> {
        let others = others.iter().map(|member| OtherProfile {
            id: member.profile.id.clone(),
            name: member.profile.name.clone(),
        });
        profile_form::validate(&ValidateArgs {
            profile_id: self.id.clone(),
            name: Some(self.name.clone()),
            profiles: others.collect(),
            pin_enabled: self.has_pin,
            pin_length: self.pin.len(),
            access: self.access.limits.clone(),
            loaded: self.loaded.as_ref().map(|loaded| loaded.limits.clone()),
            assignable: assignable.map(<[_]>::to_vec),
        })
    }

    /// The new profile, for the server. Only what differs from a profile without limits is in it.
    pub fn creation(&self) -> String {
        let limits = &self.access.limits;
        let mut body = self.common();
        if self.has_pin {
            body.insert("pin".into(), self.pin.clone().into());
        }
        if self.access.is_child {
            body.insert("is_child".into(), true.into());
        }
        if let Some(rating) = &limits.max_content_rating {
            body.insert("max_content_rating".into(), rating.clone().into());
        }
        if limits.library_restrictions_enabled {
            let mut allowed = limits.allowed_library_ids.clone();
            allowed.sort_by(|a, b| ordinal_cmp(a.as_deref(), b.as_deref()));
            body.insert("library_restrictions_enabled".into(), true.into());
            body.insert("allowed_library_ids".into(), allowed.into());
        }
        Value::Object(body).to_string()
    }

    /// The change of a profile, for the server (ProfileApi.kt toProfileUpdate). What it leaves out stays as it is; a null
    /// takes something away.
    pub fn change(&self, assignable: Option<&[Option<String>]>) -> String {
        let loaded = self.loaded.clone().unwrap_or_default();
        let changes = profile_form::update(&UpdateArgs {
            access: self.access.limits.clone(),
            loaded: loaded.limits,
            assignable: assignable.map(<[_]>::to_vec),
        });
        let pin = profile_form::pin_change(PinArgs {
            pin_enabled: self.has_pin,
            pin_length: self.pin.len(),
            loaded_has_pin: self.had_pin,
        });
        let mut body = self.common();
        body.insert("is_child".into(), self.access.is_child.into());
        match pin {
            PinChange::Keep => {}
            PinChange::Set => _ = body.insert("pin".into(), self.pin.clone().into()),
            PinChange::Clear => _ = body.insert("pin".into(), Value::Null),
        }
        if changes.clear_rating || changes.max_content_rating.is_some() {
            let rating = changes.max_content_rating.into();
            body.insert("max_content_rating".into(), rating);
        }
        if let Some(is_restricted) = changes.library_restrictions_enabled {
            body.insert("library_restrictions_enabled".into(), is_restricted.into());
        }
        if let Some(allowed) = changes.allowed_library_ids {
            body.insert("allowed_library_ids".into(), allowed.into());
        }
        if let Some(quality) = &self.quality_preference {
            body.insert("quality_preference".into(), quality.clone().into());
        }
        Value::Object(body).to_string()
    }

    fn common(&self) -> Map<String, Value> {
        let mut body = Map::new();
        body.insert("name".into(), self.name.clone().into());
        body.insert("avatar".into(), self.avatar().into());
        if let Some(mode) = &self.subtitle_mode {
            body.insert("subtitle_mode".into(), mode.clone().into());
        }
        body
    }
}

#[cfg(test)]
mod tests;
