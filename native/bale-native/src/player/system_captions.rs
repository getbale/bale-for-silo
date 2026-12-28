//! The console's own caption settings (Settings › Accessibility › Closed captions). What is left at "Default" is the app's.

use bale_app::host::{CaptionFont, CaptionStyle};
use bale_app::player_flow::errors::Trouble;
use windows::Media::ClosedCaptioning::{
    ClosedCaptionColor, ClosedCaptionEdgeEffect, ClosedCaptionOpacity,
    ClosedCaptionProperties as Xbox, ClosedCaptionSize, ClosedCaptionStyle,
};
use windows::UI::Color;
use windows_core::Result;

use super::host::Host;

/// None: they can't be read.
pub fn read(host: &Host) -> Option<CaptionStyle> {
    let style = try_read();
    let said = style.inspect_err(|error| {
        let hresult = error.code().0;
        let name = Trouble::of_hresult(hresult).name;
        host.write(&format!(
            "System captions: read FAILS ({name} 0x{hresult:08X})"
        ));
    });
    said.ok()
}

fn try_read() -> Result<CaptionStyle> {
    let font_color = match Xbox::FontColor()? {
        ClosedCaptionColor::Default => None,
        _ => Some(hex(Xbox::ComputedFontColor()?)),
    };
    let background_color = match Xbox::BackgroundColor()? {
        ClosedCaptionColor::Default => None,
        _ => Some(hex(Xbox::ComputedBackgroundColor()?)),
    };
    Ok(CaptionStyle {
        font_color,
        font_opacity: per_cent(Xbox::FontOpacity()?),
        font_scale: match Xbox::FontSize()? {
            ClosedCaptionSize::FiftyPercent => Some(0.5),
            ClosedCaptionSize::OneHundredPercent => Some(1.0),
            ClosedCaptionSize::OneHundredFiftyPercent => Some(1.5),
            ClosedCaptionSize::TwoHundredPercent => Some(2.0),
            _ => None,
        },
        font: match Xbox::FontStyle()? {
            ClosedCaptionStyle::MonospacedWithSerifs
            | ClosedCaptionStyle::MonospacedWithoutSerifs => Some(CaptionFont::Monospace),
            ClosedCaptionStyle::ProportionalWithSerifs => Some(CaptionFont::Serif),
            ClosedCaptionStyle::ProportionalWithoutSerifs => Some(CaptionFont::SansSerif),
            _ => None,
        },
        has_outline: Xbox::FontEffect()? == ClosedCaptionEdgeEffect::Uniform,
        background_color,
        background_opacity: per_cent(Xbox::BackgroundOpacity()?),
    })
}

fn per_cent(opacity: ClosedCaptionOpacity) -> Option<i32> {
    match opacity {
        ClosedCaptionOpacity::OneHundredPercent => Some(100),
        ClosedCaptionOpacity::SeventyFivePercent => Some(75),
        ClosedCaptionOpacity::TwentyFivePercent => Some(25),
        ClosedCaptionOpacity::ZeroPercent => Some(0),
        _ => None,
    }
}

fn hex(Color { R, G, B, .. }: Color) -> String {
    format!("#{R:02x}{G:02x}{B:02x}")
}
