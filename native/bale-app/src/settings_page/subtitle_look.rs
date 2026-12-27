//! How a subtitle look shows in the page's sample, and what the choice panels change of it. The player draws its subtitles
//! with the same rules (`SubtitleTextStyle` and `SystemCaptionStyle` in src/Bale.Core).

use bale_core::subtitle_appearance::{Appearance, hex, rgb};
use ui::settings::{Look, Position};

use crate::host::{CaptionFont, CaptionStyle};

/// One choice of the look.
#[derive(Clone, Debug, PartialEq)]
pub enum LookEdit {
    FontSize(&'static str),
    Font(&'static str),
    Colour(&'static str),
    Opacity(i32),
    OutlineColour(&'static str),
    BackgroundStyle(&'static str),
    BackgroundOpacity(i32),
    BackgroundColour(&'static str),
    Position(&'static str),
}

impl LookEdit {
    pub fn of(&self, look: &Appearance) -> Appearance {
        let mut look = look.clone();
        match *self {
            Self::FontSize(size) => size.clone_into(&mut look.font_size),
            Self::Font(font) => font.clone_into(&mut look.font_family),
            Self::Colour(color) => color.clone_into(&mut look.font_color),
            Self::Opacity(percent) => look.text_opacity = percent,
            Self::OutlineColour(color) => color.clone_into(&mut look.text_outline_color),
            Self::BackgroundStyle(style) => style.clone_into(&mut look.background_style),
            Self::BackgroundOpacity(percent) => look.background_opacity = percent,
            Self::BackgroundColour(color) => color.clone_into(&mut look.background_color),
            Self::Position(position) => position.clone_into(&mut look.position),
        }
        look
    }
}

/// The console's caption settings over Bale's look: its size, colours and font where it sets them, a box unless its
/// background is fully transparent, and an outline only for an even one. It has no position.
pub fn with_xbox_captions(captions: &CaptionStyle, look: &Appearance) -> Appearance {
    let size = match captions.font_scale.unwrap_or(1.0) {
        scale if scale < 0.75 => "small",
        scale if scale < 1.0 => "medium",
        scale if scale < 1.25 => "large",
        scale if scale < 1.75 => "xlarge",
        _ => "xxlarge",
    };
    let font = match captions.font {
        Some(CaptionFont::Monospace) => "monospace",
        Some(CaptionFont::Serif) => "serif",
        Some(CaptionFont::SansSerif) => "sans-serif",
        None => &look.font_family,
    };
    let color =
        |own: &Option<String>, other: &str| hex(own.as_deref()).unwrap_or_else(|| other.to_owned());
    let has_box = captions.background_opacity != Some(0);
    Appearance {
        font_size: size.to_owned(),
        font_family: font.to_owned(),
        font_color: color(&captions.font_color, &look.font_color),
        text_opacity: captions.font_opacity.unwrap_or(look.text_opacity),
        background_color: color(&captions.background_color, &look.background_color),
        background_style: if has_box { "box" } else { "none" }.to_owned(),
        background_opacity: captions
            .background_opacity
            .unwrap_or(look.background_opacity),
        text_outline: captions.has_outline,
        text_outline_color: look.text_outline_color.clone(),
        position: look.position.clone(),
    }
    .sanitized()
}

/// The sample in this look.
pub fn sample(look: &Appearance) -> Look {
    let look = look.clone().sanitized();
    let (size, script_size) = text_size(&look.font_size);
    let style = look.background_style.as_str();
    let has_shadow = style == "shadow";
    let has_outline = !has_shadow && (look.text_outline || style == "outline");
    let has_box = style == "box" && look.background_opacity > 0;
    // Of the player's text: a shadow 2 deep, an outline 3 wide.
    let effect = match (has_shadow, has_outline) {
        (true, _) => 2.0,
        (_, true) => 3.0,
        _ => 0.0,
    };
    let edge = argb(&look.text_outline_color, 100);
    Look {
        font: match look.font_family.as_str() {
            "sans-serif" => "Arial",
            "serif" => "Times New Roman",
            "monospace" => "Courier New",
            other => other,
        }
        .to_owned(),
        size,
        color: argb(&look.font_color, look.text_opacity),
        outline: has_outline.then_some(edge),
        shadow: has_shadow.then_some(edge),
        effect_size: effect * size / script_size,
        fill: has_box.then(|| argb(&look.background_color, look.background_opacity)),
        position: match look.position.as_str() {
            "top" => Position::Top,
            "lower-third" => Position::LowerThird,
            _ => Position::Bottom,
        },
    }
}

/// The sample's text size in epx, and the player's on its page 1080 high.
fn text_size(size: &str) -> (f32, f32) {
    match size {
        "small" => (11.15, 42.0),
        "medium" => (13.62, 51.0),
        "xlarge" => (21.05, 74.0),
        "xxlarge" => (25.39, 92.0),
        _ => (17.34, 60.0),
    }
}

fn argb(color: &str, percent: i32) -> u32 {
    let [red, green, blue] = rgb(color);
    let alpha = percent.clamp(0, 100) * 255 / 100;
    u32::from_be_bytes([alpha as u8, red, green, blue])
}
