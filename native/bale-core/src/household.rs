//! The account's profiles, as the pages share them that choose one, manage them and fill one in (native/bale-app): who
//! there is, who may change them, and a profile that is being filled in.
//!
//! The profiles belong to the account, not to the viewer. So the list names no profile: the server would answer "not
//! found" for one that was deleted. And they are changed as the household's primary profile, with the proof of its PIN
//! (HouseholdManagementSession.kt); that never becomes the viewer's own profile, and it is never written anywhere.

mod form;
#[cfg(any(test, feature = "debug-probes"))]
mod sample;
#[cfg(test)]
mod tests;

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use crate::account_calls::profiles;
use crate::api::{Api, ApiError};
use crate::avatar_presets::picture_of;
use crate::catalog::address::{Address, Resolver};
use crate::catalog::rows::is_visible_with;
use crate::dotnet::is_blank;

pub use crate::account_calls::profiles::{
    CreateArguments, DeleteArguments, PinArguments, Profile, UpdateArguments,
};
pub use form::{Access, ProfileForm};

const PROFILE: &str = "X-Profile-Id";
const PROOF: &str = "X-Profile-Token";
/// It ended while the call was on its way: nothing is sent.
const NOBODY_MANAGES: ApiError = ApiError::Invalid("the primary profile's PIN is needed");

/// A profile, and where its picture is loaded from.
#[derive(Clone, Default, PartialEq)]
pub struct Member {
    pub profile: Profile,
    pub picture: Option<Address>,
}

impl Member {
    fn new(profile: Profile, resolver: &Resolver) -> Self {
        let picture = picture_of(profile.avatar_url.as_deref(), resolver);
        Self { profile, picture }
    }

    /// None for the empty id too, which names nobody.
    pub fn id(&self) -> Option<&str> {
        self.profile.id.as_deref().filter(|id| !id.is_empty())
    }

    pub fn name(&self) -> &str {
        self.profile.name.as_deref().unwrap_or_default()
    }

    pub fn has_pin(&self) -> bool {
        self.profile.has_pin == Some(true)
    }

    pub fn is_child(&self) -> bool {
        self.profile.is_child == Some(true)
    }

    /// The primary profile stays.
    pub fn can_be_deleted(&self) -> bool {
        self.profile.is_primary != Some(true)
    }
}

/// The account's profiles, as the server listed them last.
#[derive(Clone, Default, PartialEq)]
pub struct Members {
    pub all: Arc<[Member]>,
    /// How many there can be; None: the server doesn't say.
    pub limit: Option<i64>,
}

impl Members {
    pub fn by_id(&self, id: &str) -> Option<&Member> {
        self.all.iter().find(|member| member.id() == Some(id))
    }

    /// The profile that may change the others: the primary one, or the only one. It has nothing to do with what the account
    /// is on its server (TvProfileSelectionViewModel.kt).
    pub fn primary(&self) -> Option<&Member> {
        let primary = |member: &&Member| member.profile.is_primary == Some(true);
        self.all.iter().find(primary).or(match &self.all[..] {
            [only] => Some(only),
            _ => None,
        })
    }

    pub fn has_room(&self) -> bool {
        self.limit
            .is_none_or(|limit| (self.all.len() as i64) < limit)
    }
}

/// The libraries that a profile can be given.
#[derive(Clone, Default, PartialEq)]
pub struct Libraries {
    /// All of them, by their ids.
    pub assignable: Vec<Option<String>>,
    /// Those a TV shows, each with its id and its name, in their order.
    pub shown: Vec<(String, String)>,
}

/// Who changes the profiles, with the proof of their PIN. It is a credential: no `Debug`.
#[derive(Clone)]
struct Manager {
    id: String,
    proof: Option<String>,
}

#[derive(Default)]
struct State {
    /// Counts the accounts that were forgotten: an answer for an earlier one changes nothing.
    account: u64,
    members: Members,
    manager: Option<Manager>,
    draft: Option<ProfileForm>,
    #[cfg(any(test, feature = "debug-probes"))]
    sample: Option<sample::Sample>,
}

#[derive(Default)]
pub struct Household(Mutex<State>);

impl Household {
    fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The account is another one, or was signed out.
    pub fn forget(&self) {
        let mut state = self.state();
        *state = State {
            account: state.account + 1,
            ..State::default()
        };
    }

    /// Nobody before the first list.
    pub fn members(&self) -> Members {
        self.state().members.clone()
    }

    // ---- Who may change them

    /// The profiles can be changed from now on, as `primary`. False: `proof` is missing for its PIN.
    pub fn manage(&self, primary: &Member, proof: Option<String>) -> bool {
        let has_proof = !is_blank(proof.as_deref());
        let Some(id) = primary.id().filter(|_| has_proof || !primary.has_pin()) else {
            return false;
        };
        let id = id.to_owned();
        self.state().manager = Some(Manager { id, proof });
        true
    }

    /// The profile whose PIN was given for that.
    pub fn manager(&self) -> Option<Member> {
        let state = self.state();
        state.members.by_id(&state.manager.as_ref()?.id).cloned()
    }

    pub fn is_managed(&self) -> bool {
        self.state().manager.is_some()
    }

    /// Nobody can change the profiles any more before the primary's PIN is given again.
    pub fn end_managing(&self) {
        let mut state = self.state();
        state.manager = None;
        state.draft = None;
    }

    // ---- The profile that is filled in, while its picture is chosen

    pub fn keep_draft(&self, draft: ProfileForm) {
        self.state().draft = Some(draft);
    }

    pub fn draft(&self) -> Option<ProfileForm> {
        self.state().draft.clone()
    }

    pub fn take_draft(&self) -> Option<ProfileForm> {
        self.state().draft.take()
    }

    // ---- The server

    pub fn read(&self, api: Api) -> Result<Members, ApiError> {
        #[cfg(any(test, feature = "debug-probes"))]
        if let State {
            sample: Some(sample),
            members: known,
            ..
        } = &mut *self.state()
        {
            let members = sample.members();
            *known = members.clone();
            return Ok(members);
        }
        let account = self.state().account;
        // It names no profile, but keeps the viewer's proof.
        let headers = without(api.headers, &[PROFILE]);
        let list = profiles::list(Api {
            headers: &headers,
            ..api
        })?;
        let resolver = Resolver::new(api.server);
        let all = list.profiles.into_iter();
        let members = Members {
            all: all.map(|profile| Member::new(profile, &resolver)).collect(),
            limit: list.max_profiles,
        };
        let mut state = self.state();
        if state.account != account {
            return Err(ApiError::Stopped);
        }
        state.members = members.clone();
        Ok(members)
    }

    pub fn libraries(&self, api: Api) -> Result<Libraries, ApiError> {
        #[cfg(any(test, feature = "debug-probes"))]
        if self.state().sample.is_some() {
            return Ok(sample::libraries());
        }
        let headers = without(api.headers, &[PROFILE, PROOF]);
        let all = profiles::libraries(Api {
            headers: &headers,
            ..api
        })?;
        Ok(libraries(all.unwrap_or_default()))
    }

    /// The proof that this is the profile's PIN; None: it isn't.
    pub fn check_pin(&self, api: Api, pin: &PinArguments) -> Result<Option<String>, ApiError> {
        #[cfg(any(test, feature = "debug-probes"))]
        if let Some(sample) = &self.state().sample {
            return Ok(sample.check_pin(pin));
        }
        let account = self.state().account;
        let headers = without(api.headers, &[PROFILE, PROOF]);
        let proof = profiles::verify_pin(
            Api {
                headers: &headers,
                ..api
            },
            pin,
        );
        if self.state().account != account {
            return Err(ApiError::Stopped);
        }
        proof
    }

    pub fn create(&self, api: Api, profile: &CreateArguments) -> Result<Member, ApiError> {
        #[cfg(any(test, feature = "debug-probes"))]
        if let Some(made) = self.in_sample(|sample| Ok(sample.create(&profile.body))) {
            return made;
        }
        let made = self.as_manager(api, |api| profiles::create(api, profile))?;
        shown(made, api)
    }

    pub fn update(&self, api: Api, change: &UpdateArguments) -> Result<Member, ApiError> {
        #[cfg(any(test, feature = "debug-probes"))]
        if let Some(changed) = self.in_sample(|sample| sample.update(&change.id, &change.body)) {
            return changed;
        }
        let changed = self.as_manager(api, |api| profiles::update(api, change))?;
        shown(changed, api)
    }

    pub fn delete(&self, api: Api, profile: &DeleteArguments) -> Result<(), ApiError> {
        #[cfg(any(test, feature = "debug-probes"))]
        if let Some(deleted) = self.in_sample(|sample| sample.delete(&profile.id)) {
            return deleted;
        }
        self.as_manager(api, |api| profiles::delete(api, profile))
    }

    /// The profiles are made up from now on, and reach no server: the previews of the debug server.
    #[cfg(any(test, feature = "debug-probes"))]
    pub fn become_sample(&self) {
        let mut state = self.state();
        if state.sample.is_some() {
            return;
        }
        let sample = sample::Sample::new();
        state.members = sample.members();
        // The previews of what the PIN opens start with it given.
        state.manager = Some(sample::manager());
        state.sample = Some(sample);
    }

    #[cfg(any(test, feature = "debug-probes"))]
    fn in_sample<T>(
        &self,
        change: impl FnOnce(&mut sample::Sample) -> Result<T, ApiError>,
    ) -> Option<Result<T, ApiError>> {
        let mut state = self.state();
        let is_managed = state.manager.is_some();
        let sample = state.sample.as_mut()?;
        Some(if is_managed {
            change(sample)
        } else {
            Err(NOBODY_MANAGES)
        })
    }

    /// Makes a call as the profile that may change the others.
    fn as_manager<T>(
        &self,
        api: Api,
        call: impl FnOnce(Api) -> Result<T, ApiError>,
    ) -> Result<T, ApiError> {
        let manager = self.state().manager.clone();
        let manager = manager.ok_or(NOBODY_MANAGES)?;
        let mut headers = without(api.headers, &[PROFILE, PROOF]);
        headers.push((PROFILE.to_owned(), manager.id));
        headers.extend(manager.proof.map(|proof| (PROOF.to_owned(), proof)));
        call(Api {
            headers: &headers,
            ..api
        })
    }
}

/// The server wants the PIN once more before it takes a change; it did nothing.
pub fn needs_pin_again(error: &ApiError) -> bool {
    let ApiError::Refused(refusal) = error else {
        return false;
    };
    let kind = refusal.problem.kind.as_deref();
    let kind = kind.and_then(|kind| kind.rsplit('/').next());
    refusal.status == 403
        && matches!(
            kind,
            Some("profile_verification_required" | "profile_unverified")
        )
}

/// What the server made of a profile. An answer that doesn't show it tells nothing.
fn shown(profile: Option<Profile>, api: Api) -> Result<Member, ApiError> {
    let profile = profile.ok_or(ApiError::Unreadable)?;
    Ok(Member::new(profile, &Resolver::new(api.server)))
}

fn libraries(all: Vec<profiles::UserLibrary>) -> Libraries {
    let has_id = |id: &Option<String>| id.as_deref().is_some_and(|id| !id.is_empty());
    let mut all: Vec<_> = all.into_iter().filter(|one| has_id(&one.id)).collect();
    let assignable = all.iter().map(|library| library.id.clone()).collect();
    // TvProfileAccessControls.kt shownOnTv: a TV has nothing to read books with.
    all.retain(|library| is_visible_with(library.kind.as_deref(), true));
    all.sort_by_key(|library| library.sort_order.unwrap_or(i64::MAX));
    let shown = all.into_iter().filter_map(|library| {
        let name = library.name.unwrap_or_default();
        Some((library.id?, name))
    });
    Libraries {
        assignable,
        shown: shown.collect(),
    }
}

fn without(headers: &[(String, String)], names: &[&str]) -> Vec<(String, String)> {
    let is_left = |header: &&(String, String)| {
        let mut names = names.iter();
        !names.any(|name| header.0.eq_ignore_ascii_case(name))
    };
    headers.iter().filter(is_left).cloned().collect()
}
