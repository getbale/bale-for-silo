//! How SubRip, WebVTT and captions look, from the viewer's settings, on the converter's page of 1920 by 1080. ASS and pictures
//! bring their own look.

use super::layer::{Look, Style};
use crate::subtitle_appearance::{Appearance, rgb};

/// Of the page's height, safe for a TV's edge.
const EDGE_MARGIN: u32 = 54;
/// Android TV's 18 per cent of the picture's height.
const LOWER_THIRD_MARGIN: u32 = 194;
const OUTLINE_WIDTH: f32 = 3.0;
/// Just clear of the outline that it stands in for.
const SHADOW_DEPTH: f32 = 2.0;

impl Style {
    /// A box is one behind each cue, padded by an eighth of the text's size. A shadow wins over the outline. The outline and
    /// the shadow are opaque however the text is.
    pub fn of(appearance: &Appearance) -> Self {
        let look = appearance.clone().sanitized();
        let font_size = font_size(&look.font_size);
        let background = look.background_style.as_str();
        // One that can't be seen is none.
        let has_box = background == "box" && look.background_opacity > 0;
        let has_shadow = background == "shadow";
        let has_outline = !has_shadow && (look.text_outline || background == "outline");
        let outline_colour = ass_colour(&look.text_outline_color, 100);
        let back_colour = match (has_box, has_shadow) {
            (true, _) => ass_colour(&look.background_color, look.background_opacity),
            (_, true) => outline_colour,
            _ => ass_colour(&look.background_color, 0),
        };
        Self {
            look: Look {
                font_size,
                primary_colour: ass_colour(&look.font_color, look.text_opacity),
                outline_colour,
                back_colour,
                // libass's one box per event, or an outline and a shadow.
                border_style: if has_box { 4 } else { 1 },
                outline: if has_outline { OUTLINE_WIDTH } else { 0.0 },
                shadow: match (has_box, has_shadow) {
                    // Its padding.
                    (true, _) => font_size as f32 / 8.0,
                    (_, true) => SHADOW_DEPTH,
                    _ => 0.0,
                },
                // As the numeric keypad has them: in the middle at the top or the bottom.
                alignment: if look.position == "top" { 8 } else { 2 },
                margin_v: if look.position == "lower-third" {
                    LOWER_THIRD_MARGIN
                } else {
                    EDGE_MARGIN
                },
            },
            font: font_name(&look.font_family).to_owned(),
        }
    }
}

/// In the steps of Android TV.
fn font_size(size: &str) -> u32 {
    match size {
        "small" => 42,
        "medium" => 51,
        "xlarge" => 74,
        "xxlarge" => 92,
        _ => 60,
    }
}

/// The console's fonts. An Apple client stores a font's own name; libass takes Arial if the console has no such font.
fn font_name(family: &str) -> &str {
    match family {
        "sans-serif" => "Arial",
        "serif" => "Times New Roman",
        "monospace" => "Courier New",
        own => own,
    }
}

/// 0xAABBGGRR, where 0 is opaque.
fn ass_colour(colour: &str, opacity_percent: i32) -> u32 {
    let [red, green, blue] = rgb(colour);
    let alpha = opacity_percent.clamp(0, 100) * 255 / 100;
    u32::from_be_bytes([255 - alpha as u8, blue, green, red])
}
