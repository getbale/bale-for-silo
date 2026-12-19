//! `ProfileAvatarPresets` (TvProfileAvatarPresets.kt): the same five styles and deterministic 18-picture
//! batches. C# keeps the picture's URL.

use serde::{Deserialize, Serialize};

use crate::dotnet::{eq_ignore_case, is_blank};

#[derive(Debug, Clone, Copy, Serialize)]
pub struct Style {
    pub id: &'static str,
    pub label: &'static str,
    pub summary: &'static str,
}

const fn style(id: &'static str, label: &'static str, summary: &'static str) -> Style {
    Style { id, label, summary }
}

pub const STYLES: [Style; 5] = [
    style("identicon", "Identicon", "Geometric patterns"),
    style(INITIALS, "Initials", "Letter-based with bold backgrounds"),
    style("bottts-neutral", "Bottts", "Modular robot faces"),
    style(DEFAULT_STYLE_ID, "Fun emoji", "Big, colorful faces"),
    style("pixel-art-neutral", "Pixel art", "Retro pixel characters"),
];

/// C#'s public `ProfileAvatarPresets.DefaultStyleId` constant repeats it.
const DEFAULT_STYLE_ID: &str = "fun-emoji";
/// Drawn from the profile's name instead of a seed.
const INITIALS: &str = "initials";
const BATCH_SIZE: i32 = 18;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Preset {
    pub style_id: String,
    pub seed: String,
}

impl Preset {
    fn reference(&self) -> String {
        reference(&self.style_id, &self.seed)
    }
}

fn reference(style_id: &str, seed: &str) -> String {
    format!("preset:dicebear:{style_id}:{seed}")
}

#[derive(Deserialize)]
pub struct BatchArgs {
    pub style_id: String,
    pub batch: i32,
}

#[derive(Deserialize)]
pub struct EffectiveArgs {
    pub style_id: String,
    pub selected_seed: Option<String>,
    pub batch: i32,
    pub name: Option<String>,
    pub fallback_avatar: Option<String>,
}

#[derive(Deserialize)]
pub struct TintArgs {
    pub name: String,
    pub avatar: String,
}

/// One batch's pictures; an unknown style gives the default one's.
pub fn batch(style_id: &str, batch: i32) -> Vec<Preset> {
    (0..BATCH_SIZE)
        .map(|index| preset_at(style_id, batch, index))
        .collect()
}

fn preset_at(style_id: &str, batch: i32, index: i32) -> Preset {
    let style = STYLES
        .iter()
        .map(|style| style.id)
        .find(|id| *id == style_id)
        .unwrap_or(DEFAULT_STYLE_ID);
    let length = style.len() as i32;
    // C#'s int arithmetic wraps.
    let word = |words: &[&'static str; 32], step: i32, offset: i32| {
        let at = batch.wrapping_mul(step).wrapping_add(offset);
        words[at.rem_euclid(words.len() as i32) as usize]
    };
    Preset {
        style_id: style.to_owned(),
        seed: format!(
            "{}-{}",
            word(&ADJECTIVES, 7, index * 3 + length),
            word(&NOUNS, 11, index * 5 + length * 2)
        ),
    }
}

/// "preset:dicebear:style:seed"; the seed may hold colons.
pub fn parse(value: Option<&str>) -> Option<Preset> {
    let mut parts = value?.trim().splitn(4, ':');
    let (scheme, provider, style, seed) =
        (parts.next()?, parts.next()?, parts.next()?, parts.next()?);
    (eq_ignore_case(Some(scheme), "preset")
        && eq_ignore_case(Some(provider), "dicebear")
        && !is_blank(Some(style))
        && !is_blank(Some(seed)))
    .then(|| Preset {
        style_id: style.trim().to_owned(),
        seed: seed.trim().to_owned(),
    })
}

/// The picture the form stands for: initials from the name, the picked seed, the profile's own avatar unless it
/// is another style's preset, or else the batch's first picture.
pub fn effective_reference(args: &EffectiveArgs) -> String {
    let style_id = args.style_id.as_str();
    if style_id == INITIALS {
        let name = args.name.as_deref().unwrap_or_default().trim();
        return reference(style_id, if name.is_empty() { "You" } else { name });
    }
    if let Some(seed) = args.selected_seed.as_deref()
        && !is_blank(Some(seed))
    {
        return reference(style_id, seed);
    }
    if let Some(avatar) = args.fallback_avatar.as_deref()
        && !is_blank(Some(avatar))
        && parse(Some(avatar)).is_none_or(|preset| preset.style_id == style_id)
    {
        return avatar.to_owned();
    }
    preset_at(style_id, args.batch, 0).reference()
}

/// TvProfileForm.kt profilePreviewTint: Kotlin's UTF-16 string hash picks the colour.
pub fn preview_tint(name: &str, avatar: &str) -> u32 {
    let hash = name
        .encode_utf16()
        .chain("-".encode_utf16())
        .chain(avatar.encode_utf16())
        .fold(0i32, |hash, unit| {
            hash.wrapping_mul(31).wrapping_add(i32::from(unit))
        });
    PREVIEW_PALETTE[hash.unsigned_abs() as usize % PREVIEW_PALETTE.len()]
}

const PREVIEW_PALETTE: [u32; 8] = [
    0xFFB5_6F5F,
    0xFF6B_7C93,
    0xFF8A_785E,
    0xFF60_7C6A,
    0xFF92_656E,
    0xFF6F_668B,
    0xFF57_7B83,
    0xFFA2_8453,
];

#[rustfmt::skip]
const ADJECTIVES: [&str; 32] = [
    "cosmic", "jelly", "starlight", "mango", "bubble", "neon", "marble", "comet", "snappy", "pepper", "glimmer",
    "ripple", "pocket", "candy", "ember", "mochi", "sprout", "twinkle", "whiz", "plasma", "mint", "velvet", "crunchy",
    "sunbeam", "toffee", "splash", "boomer", "lunar", "fizzy", "biscuit", "rocket", "cobalt",
];

#[rustfmt::skip]
const NOUNS: [&str; 32] = [
    "otter", "rocket", "fox", "cookie", "gecko", "bunny", "penguin", "puffin", "tiger", "panda", "saturn", "wizard",
    "skater", "nebula", "robot", "pirate", "meteor", "sprite", "pebble", "nova", "dragon", "donut", "parrot",
    "panther", "goblin", "muffin", "laser", "pickle", "falcon", "sunset", "toaster", "bandit",
];

#[cfg(test)]
mod tests {
    use super::*;

    fn effective(style: &str, seed: Option<&str>, name: &str, avatar: Option<&str>) -> String {
        effective_reference(&EffectiveArgs {
            style_id: style.to_owned(),
            selected_seed: seed.map(str::to_owned),
            batch: 0,
            name: Some(name.to_owned()),
            fallback_avatar: avatar.map(str::to_owned),
        })
    }

    #[test]
    fn batches_are_deterministic_and_wrap() {
        let pictures = batch("fun-emoji", 0);
        assert_eq!(pictures.len(), 18);
        assert_eq!(pictures[0].seed, "pepper-pebble");
        assert_eq!(batch("unknown", 0), pictures);
        // The word tables have 32 entries, so batches repeat every 32, also past an int's wrap-around.
        assert_eq!(batch("fun-emoji", i32::MIN), pictures);
        assert_eq!(batch("fun-emoji", i32::MAX), batch("fun-emoji", -1));
    }

    #[test]
    fn effective_reference_order() {
        assert_eq!(
            effective("initials", Some("x"), " Al ", None),
            "preset:dicebear:initials:Al"
        );
        assert_eq!(
            effective("initials", None, " ", None),
            "preset:dicebear:initials:You"
        );
        assert_eq!(
            effective("fun-emoji", Some(" s "), "", Some("/own.png")),
            "preset:dicebear:fun-emoji: s "
        );
        assert_eq!(
            effective("fun-emoji", Some(" "), "", Some("/own.png")),
            "/own.png"
        );
        assert_eq!(
            effective("fun-emoji", None, "", Some("preset:dicebear:identicon:a")),
            "preset:dicebear:fun-emoji:pepper-pebble"
        );
    }

    #[test]
    fn parse_keeps_colons_in_the_seed() {
        let preset = parse(Some(" PRESET:DiceBear: a : b:c ")).unwrap();
        assert_eq!(
            (preset.style_id.as_str(), preset.seed.as_str()),
            ("a", "b:c")
        );
        assert_eq!(parse(Some("preset:dicebear:a")), None);
        assert_eq!(parse(Some("preſet:dicebear:a:b")), None);
        assert_eq!(parse(None), None);
    }
}
