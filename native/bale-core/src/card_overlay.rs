//! Card overlay preferences, catalog value extraction, and preset metrics.
//!
//! Ported from `src/Bale.Core/Browse/CardOverlayPreferences.cs`, `CardOverlayMetrics.cs`, and
//! `CardOverlayValues.cs` (docs/rust-port.md, slice 14).

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::{Value, value::RawValue};

use crate::dotnet::{dotnet_max, dotnet_min, format_fixed, lower};
use crate::language::tag_name;

/// `CardOverlayPosition` enum values, matching C# enum ordinals.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[repr(i32)]
pub enum CardOverlayPosition {
    TopLeft = 0,
    BottomLeft = 1,
    BottomRight = 2,
    LeftEdge = 3,
    RightEdge = 4,
}

impl CardOverlayPosition {
    fn index(self) -> usize {
        self as usize
    }

    fn limit(self) -> usize {
        match self {
            Self::LeftEdge | Self::RightEdge => 4,
            Self::TopLeft | Self::BottomLeft | Self::BottomRight => 3,
        }
    }
}

/// `CardOverlayPreset` enum values, matching C# enum ordinals.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[repr(i32)]
pub enum CardOverlayPreset {
    Minimal = 0,
    Classic = 1,
    Vibrant = 2,
    Pill = 3,
    Square = 4,
    Plate = 5,
    Band = 6,
}

impl CardOverlayPreset {
    pub fn from_i32(value: i32) -> Self {
        match value {
            0 => Self::Minimal,
            2 => Self::Vibrant,
            3 => Self::Pill,
            4 => Self::Square,
            5 => Self::Plate,
            6 => Self::Band,
            _ => Self::Classic,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardOverlayValue {
    pub label: String,
    pub key: Option<String>,
    pub source_mark: Option<String>,
    pub score: Option<String>,
    pub accent: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardOverlayBadge {
    pub id: String,
    pub position: CardOverlayPosition,
    pub label: String,
    pub accent: Option<String>,
    pub show_icon: Option<bool>,
    pub icon_image: Option<String>,
    pub replacement_image: Option<String>,
    pub source_mark: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardOverlayImage {
    pub r#ref: String,
    pub width: i32,
    pub height: i32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CardOverlayStyle {
    pub size: Option<f64>,
    pub shape: Option<String>,
    pub background: Option<String>,
    pub text_color: Option<String>,
    pub border_color: Option<String>,
    pub border_width: Option<f64>,
    pub weight: Option<i32>,
    pub uppercase: Option<bool>,
    pub shadow: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardOverlayItemConfig {
    pub enabled: bool,
    pub position: CardOverlayPosition,
    pub accent: Option<String>,
    pub show_icon: Option<bool>,
    pub image: Option<String>,
    pub value_images: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CardOverlayPreferencesData {
    pub enabled: bool,
    pub source: String,
    pub source_document: Option<String>,
    pub preset: CardOverlayPreset,
    pub style: Option<CardOverlayStyle>,
    pub items: BTreeMap<String, CardOverlayItemConfig>,
    pub order: Vec<String>,
    pub images: BTreeMap<String, CardOverlayImage>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct FromResponsesArgs {
    #[serde(default)]
    pub effective: Option<Box<RawValue>>,
    #[serde(default)]
    pub config: Option<Box<RawValue>>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ResolveArgs {
    pub enabled: bool,
    pub preset: CardOverlayPreset,
    pub items: BTreeMap<String, CardOverlayItemConfig>,
    pub order: Vec<String>,
    pub values: BTreeMap<String, CardOverlayValue>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CatalogValuesArgs {
    pub raw_resolution: Option<String>,
    pub pretty_resolution: Option<String>,
    pub hdr: Option<String>,
    pub audio: Option<String>,
    pub audio_channels: Option<String>,
    pub video_codec: Option<String>,
    pub container: Option<String>,
    pub aspect_ratio: Option<String>,
    pub release_type: Option<String>,
    pub edition: Option<String>,
    pub multi_audio: Option<bool>,
    pub multi_sub: Option<bool>,
    pub rating_imdb: Option<f64>,
    pub rating_tmdb: Option<f64>,
    pub rating_rt_critic: Option<f64>,
    pub rating_rt_audience: Option<f64>,
    pub content_rating: Option<String>,
    pub advisory_age: Option<i64>,
    pub year: Option<i64>,
    pub runtime_label: Option<String>,
    pub original_language: Option<String>,
    pub studios: Option<Vec<String>>,
    pub networks: Option<Vec<String>>,
    pub show_status: Option<String>,
    pub availability_have: Option<i64>,
    pub availability_total: Option<i64>,
}

const REGISTRY: &[(&str, CardOverlayPosition, bool)] = &[
    ("resolution", CardOverlayPosition::TopLeft, true),
    ("hdr", CardOverlayPosition::TopLeft, true),
    ("resolution_hdr", CardOverlayPosition::TopLeft, false),
    ("resolution_hdr_audio", CardOverlayPosition::TopLeft, false),
    ("audio", CardOverlayPosition::TopLeft, true),
    ("audio_channels", CardOverlayPosition::TopLeft, false),
    ("video_codec", CardOverlayPosition::TopLeft, false),
    ("container", CardOverlayPosition::BottomLeft, false),
    ("aspect_ratio", CardOverlayPosition::BottomRight, false),
    ("release_type", CardOverlayPosition::BottomLeft, true),
    ("edition", CardOverlayPosition::BottomLeft, false),
    ("multi_audio", CardOverlayPosition::BottomRight, false),
    ("multi_sub", CardOverlayPosition::BottomRight, false),
    ("rating_imdb", CardOverlayPosition::LeftEdge, false),
    ("rating_tmdb", CardOverlayPosition::LeftEdge, false),
    ("rating_rt", CardOverlayPosition::LeftEdge, false),
    ("rating_rt_audience", CardOverlayPosition::LeftEdge, false),
    ("content_rating", CardOverlayPosition::BottomRight, false),
    ("advisory_age", CardOverlayPosition::BottomRight, false),
    ("year", CardOverlayPosition::BottomLeft, false),
    ("runtime", CardOverlayPosition::BottomLeft, false),
    ("original_language", CardOverlayPosition::BottomLeft, false),
    ("studio", CardOverlayPosition::BottomRight, false),
    ("network", CardOverlayPosition::BottomRight, false),
    ("show_status", CardOverlayPosition::RightEdge, false),
    ("request_status", CardOverlayPosition::TopLeft, true),
    ("availability", CardOverlayPosition::TopLeft, false),
];

pub fn from_responses(args: &FromResponsesArgs) -> CardOverlayPreferencesData {
    let effective_raw = args.effective.as_deref().map(RawValue::get);
    let config_raw = args.config.as_deref().map(RawValue::get);

    let effective_val: Value = effective_raw
        .and_then(|s| serde_json::from_str(s).ok())
        .unwrap_or(Value::Null);
    let config_val: Value = config_raw
        .and_then(|s| serde_json::from_str(s).ok())
        .unwrap_or(Value::Null);

    let profile_raw = effective_raw.and_then(|s| extract_setting_raw(s, "ui.card_overlays"));
    let server_raw = config_raw.and_then(|s| extract_field_raw(s, "defaults"));

    let profile_val = setting(&effective_val, "ui.card_overlays");
    let server_val = field(&config_val, "defaults");

    let has_profile = is_set(profile_val);
    let has_server = is_set(server_val);

    let enabled = boolean(setting(&effective_val, "ui.card_overlays_enabled"))
        .or_else(|| boolean(field(&config_val, "enabled")))
        .unwrap_or(true);

    let mut images = BTreeMap::new();
    for image in entries(field(&config_val, "images")) {
        let Some(image_ref) = text(field(image, "ref")).filter(|r| is_image_ref(r)) else {
            continue;
        };
        let width = integer(field(image, "width")).unwrap_or(0);
        let height = integer(field(image, "height")).unwrap_or(0);
        images.insert(
            image_ref.to_owned(),
            CardOverlayImage {
                r#ref: image_ref.to_owned(),
                width,
                height,
            },
        );
    }

    let (raw_val, raw_str, source) = if has_profile {
        (profile_val, profile_raw, "profile")
    } else if has_server {
        (server_val, server_raw, "server-default")
    } else {
        (server_val, server_raw, "built-in")
    };

    parse_document(raw_val, raw_str.as_deref(), source, enabled, images)
}

fn parse_document(
    raw: &Value,
    raw_str: Option<&str>,
    source: &str,
    enabled: bool,
    images: BTreeMap<String, CardOverlayImage>,
) -> CardOverlayPreferencesData {
    let decoded = decode_legacy(raw);
    let doc = decoded.as_ref().unwrap_or(raw);
    let source_document = if is_set(raw) {
        if let Some(s) = text(raw) {
            Some(s.to_owned())
        } else if let Some(raw_text) = raw_str {
            Some(raw_text.to_owned())
        } else {
            serde_json::to_string(raw).ok()
        }
    } else {
        None
    };

    let is_v2 = integer(field(doc, "version")) == Some(2)
        || (text(field(doc, "preset")).is_some() && field(doc, "items").is_object());

    let preset = if is_v2 {
        match text(field(doc, "preset")) {
            Some("minimal") => CardOverlayPreset::Minimal,
            Some("vibrant") => CardOverlayPreset::Vibrant,
            Some("pill") => CardOverlayPreset::Pill,
            Some("square") => CardOverlayPreset::Square,
            Some("plate") => CardOverlayPreset::Plate,
            Some("band") => CardOverlayPreset::Band,
            _ => CardOverlayPreset::Classic,
        }
    } else {
        CardOverlayPreset::Classic
    };

    let stored_items = if is_v2 { field(doc, "items") } else { doc };
    let mut items = BTreeMap::new();

    for &(id, default_position, default_enabled) in REGISTRY {
        let item = field(stored_items, id);
        let image = text(field(item, "image"));
        let values = field(item, "valueImages");
        let mut value_images = BTreeMap::new();
        if let Some(obj) = values.as_object() {
            for (k, v) in obj
                .iter()
                .filter(|(k, v)| {
                    !k.is_empty() && text(v).is_some_and(|val| images.contains_key(val))
                })
                .take(32)
            {
                if let Some(val) = text(v) {
                    value_images.insert(k.clone(), val.to_owned());
                }
            }
        }
        items.insert(
            id.to_owned(),
            CardOverlayItemConfig {
                enabled: boolean(field(item, "enabled")).unwrap_or(default_enabled),
                position: parse_position(text(field(item, "position"))).unwrap_or(default_position),
                accent: color_hex(field(item, "accentColor"), 6),
                show_icon: boolean(field(item, "showIcon")),
                image: image
                    .filter(|img| images.contains_key(*img))
                    .map(str::to_owned),
                value_images,
            },
        );
    }

    let mut order = Vec::with_capacity(REGISTRY.len());
    let mut seen = BTreeSet::new();
    if is_v2 {
        for entry in entries(field(doc, "order")) {
            if let Some(id) = text(entry)
                && items.contains_key(id)
                && seen.insert(id.to_owned())
            {
                order.push(id.to_owned());
            }
        }
    }
    for &(id, _, _) in REGISTRY {
        if seen.insert(id.to_owned()) {
            order.push(id.to_owned());
        }
    }

    let style = if is_v2 {
        parse_style(field(doc, "style"))
    } else {
        None
    };

    CardOverlayPreferencesData {
        enabled,
        source: source.to_owned(),
        source_document,
        preset,
        style,
        items,
        order,
        images,
    }
}

pub fn resolve(args: &ResolveArgs) -> Vec<CardOverlayBadge> {
    resolve_badges(
        args.enabled,
        args.preset,
        &args.items,
        &args.order,
        &args.values,
    )
}

pub fn resolve_badges(
    enabled: bool,
    preset: CardOverlayPreset,
    items: &BTreeMap<String, CardOverlayItemConfig>,
    order: &[String],
    values: &BTreeMap<String, CardOverlayValue>,
) -> Vec<CardOverlayBadge> {
    if !enabled || values.is_empty() {
        return Vec::new();
    }
    let combined = items.get("resolution_hdr").is_some_and(|item| item.enabled);
    let full = items
        .get("resolution_hdr_audio")
        .is_some_and(|item| item.enabled);

    let mut badges = Vec::new();
    let mut counts = [0usize; 5];

    for id in order {
        let Some(item) = items.get(id) else {
            continue;
        };
        if !item.enabled
            || (matches!(id.as_str(), "resolution" | "hdr") && (combined || full))
            || (full && matches!(id.as_str(), "audio" | "resolution_hdr"))
        {
            continue;
        }
        let Some(value) = values.get(id) else {
            continue;
        };
        let position = item.position;
        if counts[position.index()] >= position.limit() {
            continue;
        }
        counts[position.index()] += 1;

        let replacement = value
            .key
            .as_deref()
            .and_then(|key| item.value_images.get(key))
            .cloned();
        let label = match value.score.as_deref() {
            Some(score) if item.image.is_some() || preset == CardOverlayPreset::Plate => {
                score.to_owned()
            }
            _ => value.label.clone(),
        };

        badges.push(CardOverlayBadge {
            id: id.clone(),
            position,
            label,
            accent: item.accent.clone().or_else(|| value.accent.clone()),
            show_icon: item.show_icon,
            icon_image: item.image.clone(),
            replacement_image: replacement,
            source_mark: value.source_mark.clone(),
        });
    }

    badges
}

pub fn values_from_catalog(args: &CatalogValuesArgs) -> BTreeMap<String, CardOverlayValue> {
    let mut result = BTreeMap::new();

    fn add(
        result: &mut BTreeMap<String, CardOverlayValue>,
        id: &str,
        label: Option<&str>,
        key: Option<&str>,
        accent: Option<&str>,
    ) {
        if let Some(label) = label
            && !label.trim().is_empty()
        {
            result.insert(
                id.to_owned(),
                CardOverlayValue {
                    label: label.to_owned(),
                    key: key.map(str::to_owned),
                    source_mark: None,
                    score: None,
                    accent: accent.map(str::to_owned),
                },
            );
        }
    }

    fn add_rating(
        result: &mut BTreeMap<String, CardOverlayValue>,
        id: &str,
        mark: &str,
        value: Option<f64>,
        percent: bool,
    ) {
        let Some(rating) = value else {
            return;
        };
        let max = if percent { 100.0 } else { 10.0 };
        if !(rating > 0.0 && rating <= max) {
            return;
        }
        let formatted = format_fixed(rating, if percent { 0 } else { 1 });
        let score = if percent {
            format!("{formatted}%")
        } else {
            formatted
        };
        result.insert(
            id.to_owned(),
            CardOverlayValue {
                label: format!("{mark} {score}"),
                key: None,
                source_mark: Some(mark.to_owned()),
                score: Some(score),
                accent: None,
            },
        );
    }

    let resolution = args.pretty_resolution.as_deref();
    let raw_resolution = args.raw_resolution.as_deref();
    let hdr = args.hdr.as_deref();
    let suffix = match hdr {
        None | Some("") => None,
        Some(h) if h.contains("DV") => Some("DV"),
        Some(h) if h.contains("HDR10+") => Some("HDR10+"),
        Some(_) => Some("HDR"),
    };

    add(&mut result, "resolution", resolution, raw_resolution, None);
    add(&mut result, "hdr", hdr, hdr, None);
    if resolution.is_some() {
        let label = join_parts(&[resolution, suffix]);
        let key = join_parts(&[raw_resolution, hdr]);
        add(
            &mut result,
            "resolution_hdr",
            Some(&label),
            Some(&key),
            None,
        );
    }
    let full_label = join_parts(&[resolution, suffix, args.audio.as_deref()]);
    let full_key = join_parts(&[raw_resolution, hdr, args.audio.as_deref()]);
    add(
        &mut result,
        "resolution_hdr_audio",
        Some(&full_label),
        Some(&full_key),
        None,
    );
    add(
        &mut result,
        "audio",
        args.audio.as_deref(),
        args.audio.as_deref(),
        None,
    );
    add(
        &mut result,
        "audio_channels",
        args.audio_channels.as_deref(),
        args.audio_channels.as_deref(),
        None,
    );
    add(
        &mut result,
        "video_codec",
        args.video_codec.as_deref(),
        args.video_codec.as_deref(),
        None,
    );
    add(
        &mut result,
        "container",
        args.container.as_deref(),
        args.container.as_deref(),
        None,
    );
    add(
        &mut result,
        "aspect_ratio",
        args.aspect_ratio.as_deref(),
        args.aspect_ratio.as_deref(),
        None,
    );
    add(
        &mut result,
        "release_type",
        args.release_type.as_deref(),
        args.release_type.as_deref(),
        None,
    );
    add(
        &mut result,
        "edition",
        args.edition.as_deref(),
        args.edition.as_deref(),
        None,
    );
    if args.multi_audio == Some(true) {
        add(&mut result, "multi_audio", Some("Multi Audio"), None, None);
    }
    if args.multi_sub == Some(true) {
        add(&mut result, "multi_sub", Some("Multi Subs"), None, None);
    }

    add_rating(&mut result, "rating_imdb", "IMDb", args.rating_imdb, false);
    add_rating(&mut result, "rating_tmdb", "TMDB", args.rating_tmdb, false);
    add_rating(&mut result, "rating_rt", "RT", args.rating_rt_critic, true);
    add_rating(
        &mut result,
        "rating_rt_audience",
        "RT Audience",
        args.rating_rt_audience,
        true,
    );

    add(
        &mut result,
        "content_rating",
        args.content_rating.as_deref(),
        args.content_rating.as_deref(),
        None,
    );
    if let Some(age) = args.advisory_age
        && age > 0
    {
        let label = format!("{age}+");
        add(&mut result, "advisory_age", Some(&label), None, None);
    }
    if let Some(year) = args.year
        && year > 0
    {
        let label = year.to_string();
        add(&mut result, "year", Some(&label), None, None);
    }
    add(
        &mut result,
        "runtime",
        args.runtime_label.as_deref(),
        None,
        None,
    );
    let language = args.original_language.as_deref();
    let language_name = language.map(|tag| tag_name(tag).unwrap_or_else(|| tag.to_owned()));
    add(
        &mut result,
        "original_language",
        language_name.as_deref(),
        language,
        None,
    );

    let studio = first_non_whitespace(args.studios.as_deref());
    let network = first_non_whitespace(args.networks.as_deref());
    add(
        &mut result,
        "studio",
        studio.as_deref(),
        studio.as_deref(),
        None,
    );
    add(
        &mut result,
        "network",
        network.as_deref(),
        network.as_deref(),
        None,
    );

    let status =
        args.show_status
            .as_deref()
            .map(|raw| match lower(raw).as_str() {
                "returning" | "returning series" | "continuing" | "in_production"
                | "in production" => "Returning".to_owned(),
                "ended" => "Ended".to_owned(),
                "cancelled" | "canceled" => "Cancelled".to_owned(),
                "upcoming" | "planned" => "Upcoming".to_owned(),
                _ => raw.to_owned(),
            });
    add(
        &mut result,
        "show_status",
        status.as_deref(),
        status.as_deref(),
        None,
    );

    if let (Some(have), Some(total)) = (args.availability_have, args.availability_total)
        && total > 0
    {
        let (label, accent) = if have >= total {
            ("Complete".to_owned(), "#21c452")
        } else {
            (format!("{have}/{total}"), "#f59e0b")
        };
        add(
            &mut result,
            "availability",
            Some(&label),
            None,
            Some(accent),
        );
    }

    result
}

fn join_parts(parts: &[Option<&str>]) -> String {
    let mut out = String::new();
    for part in parts.iter().flatten() {
        if part.is_empty() {
            continue;
        }
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(part);
    }
    out
}

fn first_non_whitespace(values: Option<&[String]>) -> Option<String> {
    values?
        .iter()
        .find(|value| !value.trim().is_empty())
        .map(|value| value.trim().to_owned())
}

fn parse_style(style: &Value) -> Option<CardOverlayStyle> {
    if !style.is_object() {
        return None;
    }
    let shape = match text(field(style, "shape")) {
        Some(s @ ("pill" | "rounded" | "square")) => Some(s.to_owned()),
        _ => None,
    };
    let weight = match text(field(style, "fontWeight")) {
        Some("regular") => Some(400),
        Some("semibold") => Some(600),
        Some("extrabold") => Some(800),
        _ => None,
    };
    let size = number(field(style, "size")).filter(|&v| (0.75..=2.0).contains(&v));
    let border_width =
        number(field(style, "borderWidth")).filter(|&v| (0.0..=3.0).contains(&v) && v == v.trunc());

    Some(CardOverlayStyle {
        size,
        shape,
        background: color_hex(field(style, "background"), 8),
        text_color: color_hex(field(style, "textColor"), 6),
        border_color: color_hex(field(style, "borderColor"), 8),
        border_width,
        weight,
        uppercase: boolean(field(style, "uppercase")),
        shadow: boolean(field(style, "shadow")),
    })
}

fn parse_position(value: Option<&str>) -> Option<CardOverlayPosition> {
    match value? {
        "top-left" => Some(CardOverlayPosition::TopLeft),
        "bottom-left" => Some(CardOverlayPosition::BottomLeft),
        "bottom-right" => Some(CardOverlayPosition::BottomRight),
        "left-edge" => Some(CardOverlayPosition::LeftEdge),
        "right-edge" | "top-right" => Some(CardOverlayPosition::RightEdge),
        _ => None,
    }
}

fn decode_legacy(raw: &Value) -> Option<Value> {
    let text = text(raw).filter(|s| !s.is_empty())?;
    serde_json::from_str(text).ok()
}

fn setting<'a>(response: &'a Value, key: &str) -> &'a Value {
    for item in entries(field(response, "items")) {
        if text(field(item, "key")) == Some(key) {
            return field(item, "value");
        }
    }
    &Value::Null
}

fn extract_setting_raw(response_raw: &str, key: &str) -> Option<String> {
    let obj: BTreeMap<String, Box<RawValue>> = serde_json::from_str(response_raw).ok()?;
    let items_raw = obj.get("items")?.get();
    let items: Vec<Box<RawValue>> = serde_json::from_str(items_raw).ok()?;
    for item in items {
        let Ok(item_obj) = serde_json::from_str::<BTreeMap<String, Box<RawValue>>>(item.get())
        else {
            continue;
        };
        let Some(k_raw) = item_obj.get("key") else {
            continue;
        };
        let Ok(k) = serde_json::from_str::<String>(k_raw.get()) else {
            continue;
        };
        if k == key {
            return item_obj.get("value").map(|v| v.get().to_owned());
        }
    }
    None
}

fn extract_field_raw(raw: &str, name: &str) -> Option<String> {
    let obj: BTreeMap<String, Box<RawValue>> = serde_json::from_str(raw).ok()?;
    obj.get(name).map(|v| v.get().to_owned())
}

fn is_set(value: &Value) -> bool {
    !value.is_null()
}

fn field<'a>(value: &'a Value, name: &str) -> &'a Value {
    value
        .as_object()
        .and_then(|obj| obj.get(name))
        .unwrap_or(&Value::Null)
}

fn entries(value: &Value) -> &[Value] {
    value.as_array().map(Vec::as_slice).unwrap_or(&[])
}

fn text(value: &Value) -> Option<&str> {
    value.as_str()
}

fn boolean(value: &Value) -> Option<bool> {
    value.as_bool()
}

fn number(value: &Value) -> Option<f64> {
    value.as_f64()
}

fn integer(value: &Value) -> Option<i32> {
    value.as_i64().and_then(|v| i32::try_from(v).ok())
}

fn color_hex(value: &Value, digits: usize) -> Option<String> {
    let s = text(value)?;
    if s.len() == digits + 1
        && s.as_bytes()[0] == b'#'
        && s.as_bytes()[1..].iter().all(u8::is_ascii_hexdigit)
    {
        Some(s.to_owned())
    } else {
        None
    }
}

fn is_image_ref(value: &str) -> bool {
    value.len() == 69
        && value.ends_with(".webp")
        && value.as_bytes()[..64]
            .iter()
            .all(|&b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

// --- Metrics & Color (#[repr(C)] ABI in abi_card_overlay.rs) ---

pub const REFERENCE_WIDTH: f64 = 185.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CardOverlayColor {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl CardOverlayColor {
    pub const fn new(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    /// Matches C#'s `CardOverlayColor.Parse(string? hex)`:
    /// `hex is { Length: 7 or 9 } && uint.TryParse(hex.AsSpan(1), NumberStyles.HexNumber, ...)`
    pub fn parse_utf16(units: &[u16]) -> Option<Self> {
        if units.len() != 7 && units.len() != 9 {
            return None;
        }
        // NumberStyles.HexNumber = AllowLeadingWhite | AllowTrailingWhite | AllowHexSpecifier
        let slice = trim_ascii_and_unicode_whitespace_utf16(&units[1..]);
        if slice.is_empty() {
            return None;
        }
        let mut value: u32 = 0;
        let mut saw_nonzero = false;
        let mut significant_digits = 0usize;
        for &u in slice {
            let digit = match u {
                0x30..=0x39 => (u - 0x30) as u32,
                0x41..=0x46 => (u - 0x41 + 10) as u32,
                0x61..=0x66 => (u - 0x61 + 10) as u32,
                _ => return None,
            };
            if digit != 0 {
                saw_nonzero = true;
            }
            if saw_nonzero {
                significant_digits += 1;
                if significant_digits > 8 {
                    return None;
                }
            }
            value = (value << 4) | digit;
        }
        if units.len() == 7 {
            Some(Self::new(
                (value >> 16) as u8,
                (value >> 8) as u8,
                value as u8,
                255,
            ))
        } else {
            Some(Self::new(
                (value >> 24) as u8,
                (value >> 16) as u8,
                (value >> 8) as u8,
                value as u8,
            ))
        }
    }

    pub fn parse_str(hex: &str) -> Option<Self> {
        let units: Vec<u16> = hex.encode_utf16().collect();
        Self::parse_utf16(&units)
    }

    /// CSS `color-mix(in srgb, ...)` interpolates the premultiplied channels.
    pub fn tint(self, accent: Self, share: f64) -> Self {
        let source_alpha = f64::from(self.a);
        let accent_alpha = f64::from(accent.a);
        let alpha = (1.0 - share) * source_alpha + share * accent_alpha;
        if alpha <= 0.0 {
            return Self::default();
        }
        let mix = |source: u8, tint: u8| -> u8 {
            let v = ((1.0 - share) * source_alpha * f64::from(source)
                + share * accent_alpha * f64::from(tint))
                / alpha;
            round_to_byte(v)
        };
        Self::new(
            mix(self.r, accent.r),
            mix(self.g, accent.g),
            mix(self.b, accent.b),
            round_to_byte(alpha),
        )
    }

    fn linear(value: u8) -> f64 {
        let channel = f64::from(value) / 255.0;
        if channel <= 0.03928 {
            channel / 12.92
        } else {
            ((channel + 0.055) / 1.055).powf(2.4)
        }
    }

    fn luminance(self) -> f64 {
        0.2126 * Self::linear(self.r)
            + 0.7152 * Self::linear(self.g)
            + 0.0722 * Self::linear(self.b)
    }

    pub fn contrast(self, other: Self) -> f64 {
        let l1 = self.luminance();
        let l2 = other.luminance();
        (dotnet_max(l1, l2) + 0.05) / (dotnet_min(l1, l2) + 0.05)
    }

    pub fn readable_text(self) -> Self {
        let black = Self::new(0, 0, 0, 255);
        let white = Self::new(255, 255, 255, 255);
        if self.contrast(black) > self.contrast(white) {
            black
        } else {
            white
        }
    }
}

fn trim_ascii_and_unicode_whitespace_utf16(mut s: &[u16]) -> &[u16] {
    let is_ws = |u: u16| char::from_u32(u32::from(u)).is_some_and(char::is_whitespace);
    while let Some(&first) = s.first() {
        if is_ws(first) {
            s = &s[1..];
        } else {
            break;
        }
    }
    while let Some(&last) = s.last() {
        if is_ws(last) {
            s = &s[..s.len() - 1];
        } else {
            break;
        }
    }
    s
}

#[inline]
fn round_to_byte(v: f64) -> u8 {
    let rounded = v.round_ties_even();
    // Matches C# unchecked `(byte)Math.Round(v)` for finite values in range.
    (rounded as i64) as u8
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StyleShape {
    None = 0,
    Pill = 1,
    Rounded = 2,
    Square = 3,
    Other = 4,
}

impl StyleShape {
    pub fn from_i32(value: i32) -> Self {
        match value {
            1 => Self::Pill,
            2 => Self::Rounded,
            3 => Self::Square,
            4 => Self::Other,
            _ => Self::None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MeasureStyleInput {
    pub size: Option<f64>,
    pub shape: StyleShape,
    pub background: Option<CardOverlayColor>,
    pub border_width: Option<f64>,
    pub weight: Option<i32>,
    pub uppercase: Option<bool>,
    pub shadow: Option<bool>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CardOverlayMetrics {
    pub scale: f64,
    pub font_size: f64,
    pub padding_inline: f64,
    pub padding_block: f64,
    pub border: f64,
    pub radius: f64,
    pub stack_gap: f64,
    pub icon_size: f64,
    pub icon_gap: f64,
    pub weight: i32,
    pub tracking: i32,
    pub uppercase: bool,
    pub box_shadow: bool,
    pub text_shadow: bool,
}

struct PresetDef {
    font: f64,
    inline: f64,
    block: f64,
    border: f64,
    radius: f64,
    gap: f64,
    icon: f64,
    icon_gap: f64,
    weight: i32,
    tracking: i32,
    box_shadow: bool,
    text_shadow: bool,
}

impl CardOverlayMetrics {
    pub fn measure(
        preset: CardOverlayPreset,
        style: Option<MeasureStyleInput>,
        card_width: f64,
        wide: bool,
        reference_poster_width: f64,
        raster_scale: f64,
    ) -> Self {
        let source = match preset {
            CardOverlayPreset::Minimal => PresetDef {
                font: 9.0,
                inline: 4.0,
                block: 0.0,
                border: 0.0,
                radius: 8.0,
                gap: 2.0,
                icon: 10.0,
                icon_gap: 4.0,
                weight: 600,
                tracking: 100,
                box_shadow: false,
                text_shadow: true,
            },
            CardOverlayPreset::Vibrant => PresetDef {
                font: 10.0,
                inline: 8.0,
                block: 2.0,
                border: 0.0,
                radius: 10.0,
                gap: 4.0,
                icon: 12.0,
                icon_gap: 4.0,
                weight: 700,
                tracking: 25,
                box_shadow: true,
                text_shadow: false,
            },
            CardOverlayPreset::Pill => PresetDef {
                font: 10.0,
                inline: 10.0,
                block: 4.0,
                border: 1.0,
                radius: 0.0,
                gap: 4.0,
                icon: 12.0,
                icon_gap: 4.0,
                weight: 600,
                tracking: 25,
                box_shadow: false,
                text_shadow: false,
            },
            CardOverlayPreset::Square => PresetDef {
                font: 9.0,
                inline: 6.0,
                block: 2.0,
                border: 0.0,
                radius: 8.0,
                gap: 2.0,
                icon: 10.0,
                icon_gap: 4.0,
                weight: 700,
                tracking: 100,
                box_shadow: false,
                text_shadow: false,
            },
            CardOverlayPreset::Plate => PresetDef {
                font: 12.0,
                inline: 7.0,
                block: 4.0,
                border: 1.0,
                radius: 6.0,
                gap: 4.0,
                icon: 13.0,
                icon_gap: 5.0,
                weight: 800,
                tracking: 25,
                box_shadow: true,
                text_shadow: false,
            },
            CardOverlayPreset::Band => PresetDef {
                font: 12.5,
                inline: 0.0,
                block: 1.0,
                border: 0.0,
                radius: 0.0,
                gap: 7.0,
                icon: 13.0,
                icon_gap: 3.0,
                weight: 800,
                tracking: 0,
                box_shadow: false,
                text_shadow: true,
            },
            CardOverlayPreset::Classic => PresetDef {
                font: 10.0,
                inline: 8.0,
                block: 2.0,
                border: 1.0,
                radius: 0.0,
                gap: 4.0,
                icon: 11.0,
                icon_gap: 4.0,
                weight: 600,
                tracking: 25,
                box_shadow: false,
                text_shadow: false,
            },
        };

        let scale = if wide {
            reference_poster_width
        } else {
            card_width
        } / REFERENCE_WIDTH;
        let style_size = style.and_then(|s| s.size).unwrap_or(1.0);
        let content_scale = scale * style_size;
        let font = source.font * content_scale;
        let mut inline = source.inline * content_scale;
        let mut block = source.block * content_scale;
        let background = style.and_then(|s| s.background);
        let style_border = style.and_then(|s| s.border_width);
        let mut border = style_border.unwrap_or(source.border) * scale;

        if background.is_some_and(|bg| bg.a > 0) || style_border.is_some_and(|b| b > 0.0) {
            inline = dotnet_max(inline, 0.6 * font);
            block = dotnet_max(block, 0.2 * font);
        }
        if border > 0.0 {
            border = dotnet_max(1.0, (border * raster_scale).floor()) / raster_scale;
        }

        let style_shape = style.map_or(StyleShape::None, |s| s.shape);
        let base_radius = match style_shape {
            StyleShape::Pill => 0.0,
            StyleShape::Rounded => 6.0,
            StyleShape::Square => 2.0,
            StyleShape::None | StyleShape::Other => source.radius,
        };
        let mut radius = base_radius * scale;
        if radius == 0.0
            && (style_shape == StyleShape::Pill
                || (style_shape == StyleShape::None
                    && matches!(preset, CardOverlayPreset::Classic | CardOverlayPreset::Pill)))
        {
            radius = (font + 2.0 * (block + border)) / 2.0;
        }

        let style_shadow = style.and_then(|s| s.shadow);
        let text_shadow = !background.is_some_and(|bg| bg.a >= 128)
            && (source.text_shadow || (background.is_some() && style_shadow != Some(false)));

        Self {
            scale,
            font_size: font,
            padding_inline: inline,
            padding_block: block,
            border,
            radius,
            stack_gap: source.gap * content_scale,
            icon_size: source.icon * content_scale,
            icon_gap: source.icon_gap * content_scale,
            weight: style.and_then(|s| s.weight).unwrap_or(source.weight),
            tracking: source.tracking,
            uppercase: style.and_then(|s| s.uppercase).unwrap_or(true),
            box_shadow: style_shadow.unwrap_or(source.box_shadow),
            text_shadow,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn color_parse_and_tint_and_contrast() {
        let c = CardOverlayColor::parse_str("#ff8040").unwrap();
        assert_eq!(c, CardOverlayColor::new(0xff, 0x80, 0x40, 0xff));
        let c8 = CardOverlayColor::parse_str("#11223380").unwrap();
        assert_eq!(c8, CardOverlayColor::new(0x11, 0x22, 0x33, 0x80));
        assert!(CardOverlayColor::parse_str("#12345").is_none());

        let black = CardOverlayColor::new(0, 0, 0, 255);
        let white = CardOverlayColor::new(255, 255, 255, 255);
        assert!((black.contrast(white) - 21.0).abs() < 1e-9);
        assert_eq!(black.readable_text(), white);
        assert_eq!(white.readable_text(), black);

        let transparent = CardOverlayColor::new(10, 20, 30, 0);
        assert_eq!(
            transparent.tint(transparent, 0.5),
            CardOverlayColor::default()
        );
    }

    #[test]
    fn badges_are_authored_for_the_specs_reference_width() {
        let spec = crate::layout_tokens::test_spec::spec("xbox");
        let width = spec["tokens"]["badge_reference_width"].as_f64();
        assert_eq!(width, Some(REFERENCE_WIDTH));
    }

    #[test]
    fn classic_metrics_at_reference_width() {
        let m =
            CardOverlayMetrics::measure(CardOverlayPreset::Classic, None, 185.0, false, 92.5, 1.0);
        assert_eq!(m.scale, 1.0);
        assert_eq!(m.font_size, 10.0);
        assert_eq!(m.padding_inline, 8.0);
        assert_eq!(m.padding_block, 2.0);
        assert_eq!(m.border, 1.0);
        assert_eq!(m.radius, 8.0);
        assert_eq!(m.weight, 600);
        assert_eq!(m.tracking, 25);
        assert!(m.uppercase);
        assert!(!m.box_shadow);
        assert!(!m.text_shadow);
    }

    #[test]
    fn default_preferences_and_resolve() {
        let prefs = from_responses(&FromResponsesArgs {
            effective: None,
            config: None,
        });
        assert!(prefs.enabled);
        assert_eq!(prefs.source, "built-in");
        assert_eq!(prefs.preset, CardOverlayPreset::Classic);
        assert!(prefs.source_document.is_none());

        let mut values = BTreeMap::new();
        values.insert(
            "resolution".to_owned(),
            CardOverlayValue {
                label: "4K".to_owned(),
                key: Some("2160p".to_owned()),
                source_mark: None,
                score: None,
                accent: None,
            },
        );
        let badges = resolve(&ResolveArgs {
            enabled: prefs.enabled,
            preset: prefs.preset,
            items: prefs.items,
            order: prefs.order,
            values,
        });
        assert_eq!(badges.len(), 1);
        assert_eq!(badges[0].id, "resolution");
        assert_eq!(badges[0].position, CardOverlayPosition::TopLeft);
    }
}
