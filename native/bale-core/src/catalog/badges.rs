//! A card's badges as `bale_ui.dll` draws them: text, corner and colours (in C#: `CardOverlayColors.ColorsFor`,
//! `RustGridItemsReference.BadgeText`), and the measures all badges of one card shape share.

use std::collections::HashMap;

use serde::Serialize;

use super::card::Card;
use crate::card_overlay::{
    CardOverlayBadge, CardOverlayColor, CardOverlayMetrics, CardOverlayPosition,
    CardOverlayPreferencesData, CardOverlayPreset, CardOverlayStyle, MeasureStyleInput, StyleShape,
    resolve_badges,
};
use crate::dotnet::upper;

const WHITE: CardOverlayColor = CardOverlayColor::new(255, 255, 255, 255);

#[derive(Serialize)]
pub struct Badge {
    position: CardOverlayPosition,
    text: String,
    fill: u32,
    ink: u32,
    edge: u32,
}

/// The profile's badges on one page.
pub struct Badges<'a> {
    preferences: &'a CardOverlayPreferencesData,
    /// The style's own colours.
    background: Option<CardOverlayColor>,
    text: Option<CardOverlayColor>,
    border: Option<CardOverlayColor>,
    /// Language code to its name on screen.
    language_names: &'a HashMap<String, String>,
}

impl<'a> Badges<'a> {
    pub fn new(
        preferences: &'a CardOverlayPreferencesData,
        language_names: &'a HashMap<String, String>,
    ) -> Self {
        let style = preferences.style.as_ref();
        let parse = |color: fn(&CardOverlayStyle) -> &Option<String>| {
            style.and_then(|style| CardOverlayColor::parse_str(color(style).as_deref()?))
        };
        Self {
            preferences,
            background: parse(|style| &style.background),
            text: parse(|style| &style.text_color),
            border: parse(|style| &style.border_color),
            language_names,
        }
    }

    /// The badges' measures on a card of this width (`CardOverlayMetrics.Measure`); wide cards have their own.
    pub fn metrics(
        &self,
        width: f64,
        wide: bool,
        poster_width: f64,
        raster: f64,
    ) -> CardOverlayMetrics {
        let style = self.preferences.style.as_ref();
        let style = style.map(|style| MeasureStyleInput {
            size: style.size,
            shape: match style.shape.as_deref() {
                None => StyleShape::None,
                Some("pill") => StyleShape::Pill,
                Some("rounded") => StyleShape::Rounded,
                Some("square") => StyleShape::Square,
                Some(_) => StyleShape::Other,
            },
            background: self.background,
            border_width: style.border_width,
            weight: style.weight,
            uppercase: style.uppercase,
            shadow: style.shadow,
        });
        let preset = self.preferences.preset;
        CardOverlayMetrics::measure(preset, style, width, wide, poster_width, raster)
    }

    pub fn style(&self, metrics: &CardOverlayMetrics) -> BadgeStyle {
        BadgeStyle::new(self.preferences.preset, metrics)
    }

    pub fn of(&self, card: &Card, metrics: &CardOverlayMetrics) -> Vec<Badge> {
        let CardOverlayPreferencesData {
            enabled,
            preset,
            items,
            order,
            ..
        } = self.preferences;
        resolve_badges(*enabled, *preset, items, order, &card.overlay)
            .into_iter()
            .map(|badge| {
                let (fill, ink, edge) = self.colors(badge.accent.as_deref());
                Badge {
                    position: badge.position,
                    fill: argb(fill),
                    ink: argb(ink),
                    edge: argb(edge),
                    text: self.text(badge, metrics.uppercase),
                }
            })
            .collect()
    }

    /// The source's mark before the label (not on Plate), uppercased if the style says so.
    fn text(&self, badge: CardOverlayBadge, uppercase: bool) -> String {
        let mut label = badge.label;
        if badge.id == "original_language"
            && let Some(name) = self.language_names.get(&label)
        {
            label.clone_from(name);
        }
        if let (Some(_), Some(mark)) = (&badge.icon_image, &badge.source_mark)
            && self.preferences.preset != CardOverlayPreset::Plate
        {
            label = format!("{mark} {label}");
        }
        if uppercase { upper(&label) } else { label }
    }

    /// Fill, text and border.
    fn colors(
        &self,
        accent: Option<&str>,
    ) -> (CardOverlayColor, CardOverlayColor, CardOverlayColor) {
        use CardOverlayPreset::*;
        let color = CardOverlayColor::new;
        let preset = self.preferences.preset;
        let accent = accent.and_then(CardOverlayColor::parse_str);
        let tinted = |base: CardOverlayColor, share: f64| {
            accent.map_or(base, |accent| base.tint(accent, share))
        };
        let tint_fill = matches!(preset, Classic | Pill | Vibrant);
        let tint_text = matches!(preset, Minimal | Square | Band);
        let border_accent = accent.filter(|_| matches!(preset, Square | Plate));

        let mut fill = match preset {
            Minimal | Band => CardOverlayColor::default(),
            Vibrant => accent.unwrap_or(color(220, 220, 220, 242)),
            Pill => tinted(color(20, 20, 30, 179), 0.20),
            Square => color(0, 0, 0, 204),
            Plate => color(0, 0, 0, 184),
            Classic => tinted(color(0, 0, 0, 153), 0.28),
        };
        let mut text = match (accent.filter(|_| tint_text), preset) {
            (Some(accent), _) => accent,
            (None, Vibrant) => fill.readable_text(),
            (None, Minimal) => color(255, 255, 255, 217),
            _ => WHITE,
        };
        let border = match (border_accent, preset) {
            (Some(accent), Plate) => CardOverlayColor::default().tint(accent, 0.45),
            (Some(accent), _) => accent,
            (None, Plate) => color(255, 255, 255, 26),
            _ => color(255, 255, 255, 38),
        };

        let solid = self.background.filter(|background| background.a >= 128);
        // The accent keeps colouring the text while it can be read on the style's own fill.
        let accent_text = matches!(preset, Minimal | Band)
            && accent.is_some_and(|accent| solid.is_none_or(|solid| accent.contrast(solid) >= 3.0));
        if let Some(background) = self.background {
            let tints = tint_fill || matches!(preset, Minimal | Band) && !accent_text;
            fill = match accent {
                Some(accent) if tints => background.tint(accent, 0.30),
                _ => background,
            };
        }
        if !accent_text {
            text = match (self.text, solid) {
                (Some(own), _) => own,
                (None, Some(solid)) => solid.readable_text(),
                (None, None) if tint_fill && self.background.is_some() => WHITE,
                _ => text,
            };
        }
        let border = match border_accent {
            Some(_) => border,
            None => self.border.unwrap_or(border),
        };
        (fill, text, border)
    }
}

/// 0xAARRGGBB.
fn argb(color: CardOverlayColor) -> u32 {
    u32::from_be_bytes([color.a, color.r, color.g, color.b])
}

/// `badge_style` (`RustGridItems.WriteStyle`).
#[derive(Clone, Copy, Serialize)]
pub struct BadgeStyle {
    band: bool,
    flush_edges: bool,
    font_size: f64,
    weight: i32,
    tracking: f64,
    height: f64,
    pad_x: f64,
    pad_y: f64,
    border: f64,
    radius: f64,
    gap: f64,
    inset: f64,
    status_reserve: f64,
    scale: f64,
}

impl BadgeStyle {
    fn new(preset: CardOverlayPreset, m: &CardOverlayMetrics) -> Self {
        let inset = 8.0 * m.scale;
        Self {
            band: preset == CardOverlayPreset::Band,
            flush_edges: !matches!(preset, CardOverlayPreset::Minimal | CardOverlayPreset::Band),
            font_size: m.font_size,
            weight: m.weight,
            // The metrics hold thousandths of an em.
            tracking: f64::from(m.tracking) * m.font_size / 1000.0,
            height: m.font_size + 2.0 * (m.padding_block + m.border),
            pad_x: m.padding_inline,
            pad_y: m.padding_block,
            border: m.border,
            radius: m.radius,
            gap: m.stack_gap,
            inset,
            // The watch-status mark and its margin.
            status_reserve: 22.0 * m.scale + inset,
            scale: m.scale,
        }
    }
}
