//! The languages to choose from, and their names (silo-android LanguageOptions.kt): the manifest's, then those the server
//! has seen in its library, then the one that is set, each once.

use bale_core::language::{subtitle_language_key, tag_name};

/// The manifest's `playback_subtitle_languages`, which its audio languages are too. A regional variant comes after its
/// language.
const KNOWN: [&str; 46] = [
    "ar", "bn", "bg", "zh", "zh-Hans", "zh-Hant", "hr", "cs", "da", "nl", "en", "en-US", "en-GB",
    "fi", "fr", "fr-CA", "de", "el", "he", "hi", "hu", "id", "it", "ja", "ko", "ms", "no", "fa",
    "pl", "pt", "pt-BR", "pt-PT", "ro", "ru", "sk", "sl", "es", "es-419", "es-ES", "sv", "ta",
    "te", "th", "tr", "uk", "vi",
];

/// The tags to choose from. The set one is there in its own spelling, so that it can have the check.
pub fn choices(current: &str, suggested: &[String]) -> Vec<String> {
    let mut choices: Vec<(String, String)> = Vec::new();
    let others = KNOWN.iter().copied();
    for tag in others.chain(suggested.iter().map(String::as_str)) {
        let tag = tag.trim();
        let identity = identity(tag);
        if is_language(tag) && !choices.iter().any(|(known, _)| *known == identity) {
            choices.push((identity, tag.to_owned()));
        }
    }
    let current = current.trim();
    if is_language(current) {
        let own = identity(current);
        match choices.iter_mut().find(|(known, _)| *known == own) {
            Some((_, tag)) => current.clone_into(tag),
            None => choices.push((own, current.to_owned())),
        }
    }
    choices.into_iter().map(|(_, tag)| tag).collect()
}

/// A language tag, not what clients stored for none.
pub fn is_language(tag: &str) -> bool {
    let mut parts = tag.split(['-', '_']);
    let primary = parts.next().unwrap_or_default();
    matches!(primary.len(), 2..=3)
        && primary.bytes().all(|byte| byte.is_ascii_alphabetic())
        && parts.all(|part| {
            matches!(part.len(), 1..=8) && part.bytes().all(|byte| byte.is_ascii_alphanumeric())
        })
        && !tag.eq_ignore_ascii_case("off")
        && subtitle_language_key(Some(tag)).is_some()
}

/// "eng" and "en" are one language, "pt" and "pt-BR" two.
fn identity(tag: &str) -> String {
    let tag = tag.trim().to_ascii_lowercase().replace('_', "-");
    let (primary, rest) = match tag.split_once('-') {
        Some((primary, rest)) => (primary, Some(rest)),
        None => (tag.as_str(), None),
    };
    let primary = subtitle_language_key(Some(primary)).unwrap_or_else(|| primary.to_owned());
    match rest {
        Some(rest) => format!("{primary}-{rest}"),
        None => primary,
    }
}

/// "Portuguese (Brazil)" for pt-BR; a tag without a name shows itself.
pub fn name(tag: &str) -> String {
    let tag = tag.replace('_', "-");
    let named = [tag.clone(), identity(&tag)].into_iter().find_map(|tag| {
        let name = tag_name(&tag)?;
        let is_code = name.eq_ignore_ascii_case(&tag) || name.starts_with("Unknown");
        (!is_code).then_some(name)
    });
    named.unwrap_or_else(|| tag.to_uppercase())
}
