//! Settings › Accessibility › Closed captions.

use bale_core::system_captions::CaptionProperties;
use windows::Media::ClosedCaptioning::ClosedCaptionProperties as Captions;
use windows::UI::Color;

pub fn read() -> windows_core::Result<CaptionProperties> {
    Ok(CaptionProperties {
        font_color: Captions::FontColor()?.0,
        computed_font_color: rgb(Captions::ComputedFontColor()?),
        font_opacity: Captions::FontOpacity()?.0,
        font_size: Captions::FontSize()?.0,
        font_style: Captions::FontStyle()?.0,
        font_effect: Captions::FontEffect()?.0,
        background_color: Captions::BackgroundColor()?.0,
        computed_background_color: rgb(Captions::ComputedBackgroundColor()?),
        background_opacity: Captions::BackgroundOpacity()?.0,
    })
}

fn rgb(color: Color) -> [u8; 3] {
    [color.R, color.G, color.B]
}
