//! `ProfileAvatarPresets` (TvProfileAvatarPresets.kt): the same five styles and deterministic 18-picture
//! batches, and where a profile's picture is loaded from.

use serde::{Deserialize, Serialize};

use crate::api::encoded;
use crate::catalog::address::{Address, Resolver};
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
pub const DEFAULT_STYLE_ID: &str = "fun-emoji";
/// Drawn from the profile's name instead of a seed.
pub const INITIALS: &str = "initials";
const BATCH_SIZE: i32 = 18;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Preset {
    pub style_id: String,
    pub seed: String,
}

impl Preset {
    /// What a profile is saved with.
    pub fn reference(&self) -> String {
        reference(&self.style_id, &self.seed)
    }

    pub fn picture(&self) -> Option<Address> {
        Address::web(&format!(
            "https://api.dicebear.com/9.x/{}/png?seed={}&size=256",
            encoded(&self.style_id),
            encoded(&self.seed)
        ))
    }
}

fn reference(style_id: &str, seed: &str) -> String {
    format!("preset:dicebear:{style_id}:{seed}")
}

/// A profile's `avatar_url`, in a form that can be drawn. The presets come from DiceBear as SVG; it serves the same picture
/// as PNG at the same path.
pub fn picture_of(avatar_url: Option<&str>, resolver: &Resolver) -> Option<Address> {
    let address = resolver.resolve(avatar_url)?;
    match as_png(address.url()) {
        Some(png) => Address::web(&png),
        None => Some(address),
    }
}

fn as_png(url: &str) -> Option<String> {
    let after_scheme = url.find("://")? + 3;
    let host_end = after_scheme + url[after_scheme..].find(['/', '?', '#'])?;
    let host = &url[after_scheme..host_end];
    let path_end = url[host_end..].find(['?', '#']);
    let path_end = path_end.map_or(url.len(), |end| host_end + end);
    let is_preset = host.to_ascii_lowercase().ends_with("dicebear.com");
    let path = url[..path_end].strip_suffix("/svg").filter(|_| is_preset)?;
    Some(format!("{path}/png{}", &url[path_end..]))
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

/// The warm tint behind a profile's picture (MarqueeProfileAvatar.kt, `ProfileTilePalette`): DJB2 over the id, so that a
/// new name keeps it. The app package has a drawn circle for each.
pub fn tile_tint(profile_id: &str) -> u32 {
    let hash = profile_id.bytes().fold(5381u64, |hash, byte| {
        hash.wrapping_mul(33).wrapping_add(u64::from(byte))
    });
    TILE_PALETTE[(hash % TILE_PALETTE.len() as u64) as usize]
}

/// Coral, slate blue, warm tan, sage, dusty rose, lavender, teal and amber.
const TILE_PALETTE: [u32; 8] = [
    0xFFD9_7561,
    0xFF66_8FB8,
    0xFFB0_8A66,
    0xFF75_9E85,
    0xFFC7_7A85,
    0xFF8F_7AB8,
    0xFF5C_949E,
    0xFFC7_A361,
];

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
    fn a_presets_picture_is_a_png() {
        let preset = Preset {
            style_id: "initials".to_owned(),
            seed: "Alice & Bob".to_owned(),
        };
        assert_eq!(
            preset.picture().unwrap().url(),
            "https://api.dicebear.com/9.x/initials/png?seed=Alice%20%26%20Bob&size=256"
        );
        for style in STYLES {
            let pictures = batch(style.id, 0);
            assert!(pictures.iter().all(|preset| preset.picture().is_some()));
        }
    }

    #[test]
    fn a_profiles_picture_can_be_drawn() {
        let resolver = Resolver::new("https://silo.example/base");
        let url = |url| Some(picture_of(url, &resolver)?.url().to_owned());
        let expected = |url: &str| Some(url.to_owned());
        assert_eq!(
            url(Some("https://api.dicebear.com/9.x/bottts/svg?seed=a%2Fsvg")),
            expected("https://api.dicebear.com/9.x/bottts/png?seed=a%2Fsvg")
        );
        assert_eq!(
            url(Some("https://API.DiceBear.com/9.x/bottts/svg")),
            expected("https://API.DiceBear.com/9.x/bottts/png")
        );
        // Another host's SVG, and what is no SVG, stay as they are.
        for same in [
            "https://pictures.example/a/svg",
            "https://api.dicebear.com/9.x/bottts/jpg?seed=a",
        ] {
            assert_eq!(url(Some(same)), expected(same));
        }
        assert_eq!(
            url(Some("/avatars/1.png")),
            expected("https://silo.example/base/avatars/1.png")
        );
        assert_eq!((url(None), url(Some(""))), (None, None));
    }

    #[test]
    fn a_tint_follows_the_profiles_id() {
        // MarqueeProfileAvatar.kt: every colour of the palette, then UTF-8 bytes and a hash past 64 bits.
        let known = [
            ("p1", 0xFF5C_949E),
            ("p2", 0xFFC7_A361),
            ("p3", 0xFFD9_7561),
            ("p4", 0xFF66_8FB8),
            ("p5", 0xFFB0_8A66),
            ("p6", 0xFF75_9E85),
            ("p7", 0xFFC7_7A85),
            ("p8", 0xFF8F_7AB8),
            ("", 0xFF8F_7AB8),
            ("niño", 0xFFC7_A361),
            ("\u{1F467}", 0xFFC7_7A85),
            ("4b921e0e-96ef-47df-914b-544394ff7c2e", 0xFF5C_949E),
        ];
        for (id, tint) in known {
            assert_eq!(tile_tint(id), tint, "{id}");
        }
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

    /// A style, a seed, a batch, a name and an avatar; then the picture they stand for, the name's tint, and the name read
    /// as a preset.
    type RecordedAvatar = (
        String,
        Option<String>,
        i32,
        String,
        Option<String>,
        String,
        u32,
        Option<(String, String)>,
    );

    #[derive(Deserialize)]
    struct Recorded {
        styles: Vec<(String, String, String)>,
        /// A style, a batch, its 18 seeds, and the style they are of.
        batches: Vec<(String, i32, String, String)>,
        avatars: Vec<RecordedAvatar>,
    }

    /// Random values and what the C# original answered.
    #[test]
    fn pictures_are_as_recorded() {
        let samples = include_str!("../tests/fixtures/profile-rules.json");
        let samples: Recorded = serde_json::from_str(samples).unwrap();
        assert!(samples.batches.len() >= 60 && samples.avatars.len() >= 500);
        let texts = |style: &Style| [style.id, style.label, style.summary].map(str::to_owned);
        let styles = samples.styles.into_iter().map(|(a, b, c)| [a, b, c]);
        assert!(styles.eq(STYLES.iter().map(texts)));
        for (style, number, seeds, shown) in samples.batches {
            let pictures = batch(&style, number);
            assert!(pictures.iter().all(|picture| picture.style_id == shown));
            let all: Vec<_> = pictures.iter().map(|picture| &*picture.seed).collect();
            assert_eq!(all.join(" "), seeds, "{style} {number}");
        }
        for (style_id, seed, batch, name, avatar, reference, tint, parsed) in samples.avatars {
            let about = format!("{style_id:?} {seed:?} {batch} {name:?} {avatar:?}");
            assert_eq!(preview_tint(&name, &style_id), tint, "{about}");
            let preset = parse(Some(&name)).map(|preset| (preset.style_id, preset.seed));
            assert_eq!(preset, parsed, "{about}");
            let effective = effective_reference(&EffectiveArgs {
                style_id,
                selected_seed: seed,
                batch,
                name: Some(name),
                fallback_avatar: avatar,
            });
            assert_eq!(effective, reference, "{about}");
        }
    }
}
