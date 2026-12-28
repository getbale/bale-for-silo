//! The badges on cards: what a viewer chose, which a card gets, and their measures and colours.

use serde::Deserialize;

use super::*;
use crate::card_overlay::{
    self, CardOverlayColor, CardOverlayMetrics, CardOverlayPreset, CatalogValuesArgs,
    FromResponsesArgs, MeasureStyleInput, ResolveArgs, StyleShape,
};

#[derive(Default, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Style {
    size: Option<f64>,
    shape: Option<String>,
    background: Option<String>,
    border_width: Option<f64>,
    weight: Option<i32>,
    uppercase: Option<bool>,
    shadow: Option<bool>,
}

impl From<Style> for MeasureStyleInput {
    fn from(style: Style) -> Self {
        let shape = match style.shape.as_deref() {
            None => StyleShape::None,
            Some("pill") => StyleShape::Pill,
            Some("rounded") => StyleShape::Rounded,
            Some("square") => StyleShape::Square,
            Some(_) => StyleShape::Other,
        };
        Self {
            size: style.size,
            shape,
            background: style.background.as_deref().and_then(color),
            border_width: style.border_width,
            weight: style.weight,
            uppercase: style.uppercase,
            shadow: style.shadow,
        }
    }
}

/// The preferences, with their document read: a fixture doesn't keep the order of its fields.
fn preferences(with: &Value) -> Value {
    let mut preferences = json!(card_overlay::from_responses(&read::<FromResponsesArgs>(
        with
    )));
    let document = preferences["source_document"].as_str();
    if let Some(read) = document.and_then(|document| serde_json::from_str(document).ok()) {
        preferences["source_document"] = read;
    }
    preferences
}

fn color(hex: &str) -> Option<CardOverlayColor> {
    CardOverlayColor::parse_utf16(&hex.encode_utf16().collect::<Vec<_>>())
}

/// The measures on a card of this width, a wide one or a poster, next to posters of that width.
fn metrics(with: &Value) -> Value {
    let preset = with["preset"].as_str().expect("a preset").to_lowercase();
    let preset: CardOverlayPreset = read(&json!(preset));
    let style: Option<Style> = read(&with["style"]);
    let (card, is_wide, poster, scale): (f64, bool, f64, f64) = read(&with["args"]);
    let style = style.map(MeasureStyleInput::from);
    let metrics = CardOverlayMetrics::measure(preset, style, card, is_wide, poster, scale);
    json!({
        "Scale": metrics.scale, "FontSize": metrics.font_size, "PaddingInline": metrics.padding_inline,
        "PaddingBlock": metrics.padding_block, "Border": metrics.border, "Radius": metrics.radius,
        "StackGap": metrics.stack_gap, "IconSize": metrics.icon_size, "IconGap": metrics.icon_gap,
        "Weight": metrics.weight, "Tracking": metrics.tracking, "Uppercase": metrics.uppercase,
        "BoxShadow": metrics.box_shadow, "TextShadow": metrics.text_shadow,
    })
}

fn run(name: &str, with: &Value, _: Api, _: &Memory) -> Outcome {
    let answer = match name {
        "card_overlay.from_responses" => preferences(with),
        "card_overlay.resolve" => json!(card_overlay::resolve(&read::<ResolveArgs>(with))),
        "card_overlay.values_from_catalog" => {
            json!(card_overlay::values_from_catalog(
                &read::<CatalogValuesArgs>(with)
            ))
        }
        "metrics" => metrics(with),
        "color" => json!(
            color(with.as_str().expect("a colour"))
                .map(|color| json!({ "R": color.r, "G": color.g, "B": color.b, "A": color.a }))
        ),
        name => panic!("no call {name}"),
    };
    Ok((answer, None))
}

#[test]
fn a_viewers_badges_are_read_as_recorded() {
    let fixture = include_str!("../../tests/fixtures/card-badge-settings.txt");
    replay(fixture, 35, run);
}

#[test]
fn a_cards_badges_are_chosen_and_measured_as_recorded() {
    let fixture = include_str!("../../tests/fixtures/card-badge-answers.txt");
    replay(fixture, 200, run);
}
