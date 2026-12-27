//! The settings of this device, whoever is signed in.

use super::names;
use super::{StoreError, Stores, Value};
use crate::home_layout::new_id;

/// The whites an HDR film can be mapped to on an SDR TV, in the order they are offered. The first is Bale's own choice.
pub const SDR_WHITES: [i32; 7] = [100, 80, 120, 150, 200, 250, 300];

const HARDWARE_ON: &str = "on";
/// Shown as "4K Only".
const HARDWARE_ABOVE_1080P: &str = "above_1080p";

/// The id this installation tells servers. The first start makes it.
pub fn device_id(stores: &Stores) -> Result<String, StoreError> {
    let name = names::DEVICE_ID.of("");
    if let Some(id) = stores.settings.text(&name)? {
        return Ok(id);
    }
    let id = new_plain_id();
    stores.settings.keep_text(&name, Some(&id))?;
    Ok(id)
}

/// A random UUID without hyphens, as Bale has always written its own ids.
pub fn new_plain_id() -> String {
    new_id().replace('-', "")
}

/// Whether the app opens the last profile instead of asking who's watching. A new device asks.
pub fn opens_last_profile(stores: &Stores) -> Result<bool, StoreError> {
    let name = names::OPEN_PROFILE_AUTOMATICALLY.of("");
    Ok(stores.settings.yes_no(&name)? == Some(true))
}

pub fn set_opens_last_profile(stores: &Stores, opens: bool) -> Result<(), StoreError> {
    let name = names::OPEN_PROFILE_AUTOMATICALLY.of("");
    stores.settings.write(&name, Value::YesNo(opens))
}

/// Whether the viewer answered the offer to remember the profile. It isn't made twice.
pub fn remember_offer_answered(stores: &Stores) -> Result<bool, StoreError> {
    let name = names::REMEMBER_OFFER_ANSWERED.of("");
    Ok(stores.settings.yes_no(&name)? == Some(true))
}

pub fn set_remember_offer_answered(stores: &Stores, answered: bool) -> Result<(), StoreError> {
    let name = names::REMEMBER_OFFER_ANSWERED.of("");
    stores.settings.write(&name, Value::YesNo(answered))
}

/// What isn't one of the choices, or can't be read, is the default and never another level.
pub fn sdr_white_nits(stores: &Stores) -> i32 {
    match stores.settings.read(&names::SDR_WHITE_NITS.of("")) {
        Ok(Some(Value::Whole(nits))) => known_white(nits),
        _ => SDR_WHITES[0],
    }
}

/// The default is stored as no value, so that it follows Bale's.
pub fn set_sdr_white_nits(stores: &Stores, nits: i32) -> Result<(), StoreError> {
    let name = names::SDR_WHITE_NITS.of("");
    match known_white(nits) {
        nits if nits == SDR_WHITES[0] => stores.settings.remove(&name),
        nits => stores.settings.write(&name, Value::Whole(nits)),
    }
}

fn known_white(nits: i32) -> i32 {
    if SDR_WHITES.contains(&nits) {
        nits
    } else {
        SDR_WHITES[0]
    }
}

/// Which films the hardware decodes: `on` for all it can, or `above_1080p`. Anything else that is stored counts as `on`.
pub fn hardware_decoding(stores: &Stores) -> &'static str {
    let stored = stores.settings.text(&names::HARDWARE_DECODING_MODE.of(""));
    known_decoding(stored.ok().flatten().as_deref())
}

/// `on` is stored as no value.
pub fn set_hardware_decoding(stores: &Stores, mode: &str) -> Result<(), StoreError> {
    let mode = known_decoding(Some(mode));
    let stored = (mode != HARDWARE_ON).then_some(mode);
    let name = names::HARDWARE_DECODING_MODE.of("");
    stores.settings.keep_text(&name, stored)
}

fn known_decoding(mode: Option<&str>) -> &'static str {
    if mode == Some(HARDWARE_ABOVE_1080P) {
        HARDWARE_ABOVE_1080P
    } else {
        HARDWARE_ON
    }
}

/// The calendar's view: Following, Trending or All.
pub fn calendar_filter(stores: &Stores) -> Result<Option<String>, StoreError> {
    stores.settings.text(&names::CALENDAR_FILTER.of(""))
}

pub fn set_calendar_filter(stores: &Stores, filter: Option<&str>) -> Result<(), StoreError> {
    let name = names::CALENDAR_FILTER.of("");
    stores.settings.keep_text(&name, filter)
}

/// Debug only (bale-debug.sh layout): the margin to compare with, from the next start on.
#[cfg(feature = "debug-probes")]
pub fn layout_margin(stores: &Stores) -> Result<Option<String>, StoreError> {
    stores.settings.text(&names::DEBUG_LAYOUT_MARGIN.of(""))
}

#[cfg(feature = "debug-probes")]
pub fn set_layout_margin(stores: &Stores, margin: Option<&str>) -> Result<(), StoreError> {
    let name = names::DEBUG_LAYOUT_MARGIN.of("");
    stores.settings.keep_text(&name, margin)
}

/// Debug only: the text sizes to compare with.
#[cfg(feature = "debug-probes")]
pub fn layout_text(stores: &Stores) -> Result<Option<String>, StoreError> {
    stores.settings.text(&names::DEBUG_LAYOUT_TEXT.of(""))
}

#[cfg(feature = "debug-probes")]
pub fn set_layout_text(stores: &Stores, text: Option<&str>) -> Result<(), StoreError> {
    let name = names::DEBUG_LAYOUT_TEXT.of("");
    stores.settings.keep_text(&name, text)
}
