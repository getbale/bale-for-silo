//! The connected display as the view has it. UI thread.

use bale_core::models::DisplayMode;
use windows::Graphics::Display::Core::{HdmiDisplayInformation, HdmiDisplayMode};
use windows::Graphics::Display::{AdvancedColorKind, DisplayInformation};
use windows_core::Result;

use super::CurrentMode;

/// All or none: a list that ends early says nothing of what the display can't do.
pub fn modes() -> Option<Vec<DisplayMode>> {
    let modes = HdmiDisplayInformation::GetForCurrentView().ok()?;
    let modes = modes.GetSupportedDisplayModes().ok()?;
    let modes: Result<_> = modes.into_iter().map(|mode| facts(&mode)).collect();
    modes.ok()
}

fn facts(mode: &HdmiDisplayMode) -> Result<DisplayMode> {
    Ok(DisplayMode {
        smpte2084: mode.IsSmpte2084Supported()?,
        metadata2086: mode.Is2086MetadataSupported()?,
        stereo: mode.StereoEnabled()?,
        width: mode.ResolutionWidthInRawPixels()?,
        height: mode.ResolutionHeightInRawPixels()?,
        refresh_rate: mode.RefreshRate()?,
    })
}

pub fn mode() -> std::result::Result<Option<CurrentMode>, i32> {
    match read_mode() {
        Ok(mode) => Ok(Some(mode)),
        // Windows gave nothing and no failure: this view has no HDMI display.
        Err(error) if error.code().is_ok() => Ok(None),
        Err(error) => Err(error.code().0),
    }
}

fn read_mode() -> Result<CurrentMode> {
    let mode = HdmiDisplayInformation::GetForCurrentView()?.GetCurrentDisplayMode()?;
    Ok(CurrentMode {
        width: mode.ResolutionWidthInRawPixels()?,
        height: mode.ResolutionHeightInRawPixels()?,
        refresh_rate: mode.RefreshRate()?,
        bits_per_pixel: mode.BitsPerPixel().ok(),
    })
}

/// A mode that can show PQ shows SDR as well: only this says which it is now.
pub fn is_hdr() -> Option<bool> {
    let colour = DisplayInformation::GetForCurrentView().ok()?;
    let colour = colour.GetAdvancedColorInfo().ok()?;
    let kind = colour.CurrentAdvancedColorKind().ok()?;
    Some(kind == AdvancedColorKind::HighDynamicRange)
}
