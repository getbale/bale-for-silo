//! The accent chooser's colours (ui-pages.md B.2 item 8, Accent colour).

use bale_core::layout_helpers::{accent_backdrop_from_server_color, accent_parse_utf16};
use ui::settings_content::{AccentData, Paint};

/// In the strip, between Server and Custom.
const PRESETS: [&str; 8] = [
    "#4F46E5", "#0EA5E9", "#10B981", "#F59E0B", "#EF4444", "#EC4899", "#8B5CF6", "#64748B",
];

/// Of the panel behind Custom: each colour in [`SHADES`] shades.
const CUSTOM: [&str; 36] = [
    "#F87171", "#EF4444", "#DC2626", "#FB923C", "#F97316", "#EA580C", "#FBBF24", "#F59E0B",
    "#D97706", "#FACC15", "#EAB308", "#CA8A04", "#A3E635", "#84CC16", "#65A30D", "#4ADE80",
    "#22C55E", "#16A34A", "#2DD4BF", "#14B8A6", "#0D9488", "#22D3EE", "#06B6D4", "#0891B2",
    "#60A5FA", "#3B82F6", "#2563EB", "#818CF8", "#6366F1", "#4F46E5", "#C084FC", "#A855F7",
    "#9333EA", "#F472B6", "#EC4899", "#DB2777",
];
const SHADES: usize = 3;

const PAGE_BACKGROUND: u32 = 0xFF0C_0D10;
/// The gradient behind every page is this much of the accent's backdrop at its centre (ui-tokens.md §2.2).
const GRADIENT_OPACITY: f64 = 0.40;

/// The viewer's own accent as the row shows it; None: the server's.
pub fn label(own: Option<&str>) -> &'static str {
    let Some(own) = own.and_then(normalized) else {
        return "Server";
    };
    let preset = PRESETS.iter().find(|preset| **preset == own);
    preset.copied().unwrap_or("Custom")
}

/// The chooser on the viewer's own accent. `server`: the server's.
pub fn chooser(own: Option<&str>, server: &str) -> AccentData {
    let own = own.and_then(normalized);
    let place = |colors: &[&str]| {
        let own = own.as_deref()?;
        colors.iter().position(|color| *color == own)
    };
    let custom_selected = place(&CUSTOM);
    let custom_focus = custom_selected.unwrap_or(SHADES / 2);
    let presets = PRESETS.iter();
    let mut swatches = vec![(Paint::Server, "Server · your server’s colour".to_owned())];
    swatches.extend(presets.map(|color| (Paint::Color(argb(color)), (*color).to_owned())));
    swatches.push((Paint::Wheel, "Custom".to_owned()));
    let strip = [server].into_iter().chain(PRESETS);
    AccentData {
        title: "Accent colour".to_owned(),
        swatches,
        selected: match own {
            None => 0,
            Some(_) => place(&PRESETS).map_or(PRESETS.len() + 1, |preset| preset + 1),
        },
        custom_title: "Custom accent".to_owned(),
        custom_hint: "Left and Right change the colour, Up and Down the shade".to_owned(),
        custom: CUSTOM
            .iter()
            .map(|color| (argb(color), (*color).to_owned()))
            .collect(),
        custom_selected,
        custom_focus,
        shades: SHADES,
        samples: strip.chain([CUSTOM[custom_focus]]).map(sample).collect(),
        custom_samples: CUSTOM.into_iter().map(sample).collect(),
    }
}

/// The accent behind a swatch of the strip, None: the server's. The outer None: the swatch has no accent of its own.
pub fn of_swatch(index: usize) -> Option<Option<&'static str>> {
    match index.checked_sub(1) {
        None => Some(None),
        Some(preset) => PRESETS.get(preset).copied().map(Some),
    }
}

pub fn of_custom(index: usize) -> Option<&'static str> {
    CUSTOM.get(index).copied()
}

fn parsed(color: &str) -> Option<u32> {
    accent_parse_utf16(&color.encode_utf16().collect::<Vec<_>>())
}

fn normalized(color: &str) -> Option<String> {
    parsed(color).map(|color| format!("#{:06X}", color & 0xFF_FFFF))
}

/// Black for what is no colour, which none of the ones above are.
fn argb(color: &str) -> u32 {
    0xFF00_0000 | parsed(color).unwrap_or_default()
}

/// The colour that this accent gives the page around the chooser.
fn sample(accent: &str) -> u32 {
    let accent: Vec<u16> = accent.encode_utf16().collect();
    let backdrop = accent_backdrop_from_server_color(Some(&accent)).to_be_bytes();
    let mut mixed = PAGE_BACKGROUND.to_be_bytes();
    for (page, backdrop) in mixed.iter_mut().zip(backdrop).skip(1) {
        let from = f64::from(*page);
        *page = (from + (f64::from(backdrop) - from) * GRADIENT_OPACITY).round_ties_even() as u8;
    }
    u32::from_be_bytes(mixed)
}

#[cfg(test)]
mod tests {
    use super::PAGE_BACKGROUND;
    use crate::test_spec::Tokens;

    #[test]
    fn a_sample_is_mixed_over_the_specs_page_colour() {
        let page = Tokens::xbox().argb("/colors/page_background");
        assert_eq!(PAGE_BACKGROUND, page);
    }
}
