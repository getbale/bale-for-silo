//! Ported from `PlaybackFormatting.SubtitleLanguageKey` and `LanguageDisplayName` (src/Bale.Core/Detail).

use std::collections::HashMap;

use serde::Deserialize;

use crate::dotnet::{char_to_upper_invariant, eq_ignore_case, lower, non_empty, upper};

/// The comparable primary language of a tag: lower-cased, region dropped, ISO 639-2 folded to
/// 639-1. `None` for missing, blank or "und".
pub fn subtitle_language_key(value: Option<&str>) -> Option<String> {
    let normalized = lower(non_empty(value)?);
    if normalized == "und" {
        return None;
    }
    let primary = normalized.replace('_', "-");
    let primary = primary.split('-').next().unwrap_or_default();
    Some(
        ALIASES
            .iter()
            .find(|(alias, _)| *alias == primary)
            .map_or(primary, |(_, code)| *code)
            .to_owned(),
    )
}

/// The English names C# read from its culture data, by the codes [`culture_codes`] asked for: a null
/// name is an unknown culture, "" the invariant one.
#[derive(Debug, Default, Deserialize)]
pub struct LanguageNames(HashMap<String, Option<String>>);

impl LanguageNames {
    /// A track language as the labels show it ("English", "Portuguese"); `None` for a missing or
    /// undetermined one.
    pub fn display(&self, value: Option<&str>) -> Option<String> {
        let trimmed = non_empty(value)?;
        let code = match label_code(trimmed) {
            LabelCode::Words => return Some(capitalize_words(trimmed)),
            LabelCode::Undetermined => return None,
            LabelCode::Culture(code) => code,
        };
        match self.0.get(&code).and_then(Option::as_deref) {
            Some("") => None,
            Some(name) if !eq_ignore_case(Some(name), &code) => Some(capitalize_words(name)),
            _ => Some(upper(trimmed)),
        }
    }
}

/// The culture codes whose English names the labels need for a track language: the tag's own, and
/// that of its [`subtitle_language_key`], which the Subtitles menu sorts by.
pub fn culture_codes(tag: &str) -> Vec<String> {
    let mut codes = Vec::new();
    for value in [Some(tag.to_owned()), subtitle_language_key(Some(tag))] {
        if let Some(LabelCode::Culture(code)) = non_empty(value.as_deref()).map(label_code)
            && !codes.contains(&code)
        {
            codes.push(code);
        }
    }
    codes
}

enum LabelCode {
    /// Longer than a language code: a name in words, shown as it is.
    Words,
    Undetermined,
    Culture(String),
}

fn label_code(trimmed: &str) -> LabelCode {
    let tag = lower(trimmed).replace('_', "-");
    let primary = tag.split('-').next().unwrap_or_default();
    if primary.encode_utf16().count() > 3 {
        return LabelCode::Words;
    }
    let code = LABEL_ALIASES
        .iter()
        .find(|(alias, _)| *alias == primary)
        .map_or(primary, |(_, code)| *code);
    // "und" is ISO 639's "undetermined"; "iv" names .NET's invariant culture ("Invariant Language" on Windows).
    if matches!(code, "und" | "iv") {
        LabelCode::Undetermined
    } else {
        LabelCode::Culture(code.to_owned())
    }
}

fn capitalize_words(value: &str) -> String {
    let words: Vec<String> = value
        .split(' ')
        .map(|word| {
            let mut chars = word.chars();
            chars.next().map_or_else(String::new, |first| {
                char_to_upper_invariant(first).to_string() + chars.as_str()
            })
        })
        .collect();
    words.join(" ")
}

// The labels' own alias list (TvPlaybackFormatting.kt), shorter than ALIASES: a code left out here keeps the name
// the culture data has for it.
const LABEL_ALIASES: &[(&str, &str)] = &[
    ("ara", "ar"),
    ("chi", "zh"),
    ("cze", "cs"),
    ("dan", "da"),
    ("deu", "de"),
    ("dut", "nl"),
    ("eng", "en"),
    ("fin", "fi"),
    ("fra", "fr"),
    ("fre", "fr"),
    ("ger", "de"),
    ("hin", "hi"),
    ("ita", "it"),
    ("jpn", "ja"),
    ("kor", "ko"),
    ("nld", "nl"),
    ("nor", "no"),
    ("pol", "pl"),
    ("por", "pt"),
    ("rus", "ru"),
    ("spa", "es"),
    ("swe", "sv"),
    ("zho", "zh"),
];

// SubtitleLanguage.kt: both ISO 639-2 spellings must compare equal to their 639-1 language.
const ALIASES: &[(&str, &str)] = &[
    ("aar", "aa"),
    ("abk", "ab"),
    ("afr", "af"),
    ("aka", "ak"),
    ("alb", "sq"),
    ("sqi", "sq"),
    ("amh", "am"),
    ("ara", "ar"),
    ("arg", "an"),
    ("arm", "hy"),
    ("hye", "hy"),
    ("asm", "as"),
    ("ava", "av"),
    ("ave", "ae"),
    ("aym", "ay"),
    ("aze", "az"),
    ("bak", "ba"),
    ("bam", "bm"),
    ("baq", "eu"),
    ("eus", "eu"),
    ("bel", "be"),
    ("ben", "bn"),
    ("bih", "bh"),
    ("bis", "bi"),
    ("bos", "bs"),
    ("bre", "br"),
    ("bul", "bg"),
    ("bur", "my"),
    ("mya", "my"),
    ("cat", "ca"),
    ("cha", "ch"),
    ("che", "ce"),
    ("chi", "zh"),
    ("zho", "zh"),
    ("chu", "cu"),
    ("chv", "cv"),
    ("cor", "kw"),
    ("cos", "co"),
    ("cre", "cr"),
    ("cze", "cs"),
    ("ces", "cs"),
    ("dan", "da"),
    ("div", "dv"),
    ("dut", "nl"),
    ("nld", "nl"),
    ("dzo", "dz"),
    ("eng", "en"),
    ("epo", "eo"),
    ("est", "et"),
    ("ewe", "ee"),
    ("fao", "fo"),
    ("fij", "fj"),
    ("fin", "fi"),
    ("fre", "fr"),
    ("fra", "fr"),
    ("fry", "fy"),
    ("ful", "ff"),
    ("geo", "ka"),
    ("kat", "ka"),
    ("ger", "de"),
    ("deu", "de"),
    ("gla", "gd"),
    ("gle", "ga"),
    ("glg", "gl"),
    ("glv", "gv"),
    ("gre", "el"),
    ("ell", "el"),
    ("grn", "gn"),
    ("guj", "gu"),
    ("hat", "ht"),
    ("hau", "ha"),
    ("heb", "he"),
    ("her", "hz"),
    ("hin", "hi"),
    ("hmo", "ho"),
    ("hrv", "hr"),
    ("hun", "hu"),
    ("ibo", "ig"),
    ("ice", "is"),
    ("isl", "is"),
    ("ido", "io"),
    ("iii", "ii"),
    ("iku", "iu"),
    ("ile", "ie"),
    ("ina", "ia"),
    ("ind", "id"),
    ("ipk", "ik"),
    ("ita", "it"),
    ("jav", "jv"),
    ("jpn", "ja"),
    ("kal", "kl"),
    ("kan", "kn"),
    ("kas", "ks"),
    ("kau", "kr"),
    ("kaz", "kk"),
    ("khm", "km"),
    ("kik", "ki"),
    ("kin", "rw"),
    ("kir", "ky"),
    ("kom", "kv"),
    ("kon", "kg"),
    ("kor", "ko"),
    ("kua", "kj"),
    ("kur", "ku"),
    ("lao", "lo"),
    ("lat", "la"),
    ("lav", "lv"),
    ("lim", "li"),
    ("lin", "ln"),
    ("lit", "lt"),
    ("ltz", "lb"),
    ("lub", "lu"),
    ("lug", "lg"),
    ("mac", "mk"),
    ("mkd", "mk"),
    ("mah", "mh"),
    ("mal", "ml"),
    ("mao", "mi"),
    ("mri", "mi"),
    ("mar", "mr"),
    ("may", "ms"),
    ("msa", "ms"),
    ("mlg", "mg"),
    ("mlt", "mt"),
    ("mon", "mn"),
    ("nau", "na"),
    ("nav", "nv"),
    ("nbl", "nr"),
    ("nde", "nd"),
    ("ndo", "ng"),
    ("nep", "ne"),
    ("nno", "nn"),
    ("nob", "nb"),
    ("nor", "no"),
    ("nya", "ny"),
    ("oci", "oc"),
    ("oji", "oj"),
    ("ori", "or"),
    ("orm", "om"),
    ("oss", "os"),
    ("pan", "pa"),
    ("per", "fa"),
    ("fas", "fa"),
    ("pli", "pi"),
    ("pol", "pl"),
    ("por", "pt"),
    ("pus", "ps"),
    ("que", "qu"),
    ("roh", "rm"),
    ("rum", "ro"),
    ("ron", "ro"),
    ("run", "rn"),
    ("rus", "ru"),
    ("sag", "sg"),
    ("san", "sa"),
    ("sin", "si"),
    ("slo", "sk"),
    ("slk", "sk"),
    ("slv", "sl"),
    ("sme", "se"),
    ("smo", "sm"),
    ("sna", "sn"),
    ("snd", "sd"),
    ("som", "so"),
    ("sot", "st"),
    ("spa", "es"),
    ("srd", "sc"),
    ("srp", "sr"),
    ("ssw", "ss"),
    ("sun", "su"),
    ("swa", "sw"),
    ("swe", "sv"),
    ("tah", "ty"),
    ("tam", "ta"),
    ("tat", "tt"),
    ("tel", "te"),
    ("tgk", "tg"),
    ("tgl", "tl"),
    ("tha", "th"),
    ("tib", "bo"),
    ("bod", "bo"),
    ("tir", "ti"),
    ("ton", "to"),
    ("tsn", "tn"),
    ("tso", "ts"),
    ("tuk", "tk"),
    ("tur", "tr"),
    ("twi", "tw"),
    ("uig", "ug"),
    ("ukr", "uk"),
    ("urd", "ur"),
    ("uzb", "uz"),
    ("ven", "ve"),
    ("vie", "vi"),
    ("vol", "vo"),
    ("wel", "cy"),
    ("cym", "cy"),
    ("wln", "wa"),
    ("wol", "wo"),
    ("xho", "xh"),
    ("yid", "yi"),
    ("yor", "yo"),
    ("zha", "za"),
    ("zul", "zu"),
];

#[cfg(test)]
mod tests {
    use super::{LanguageNames, culture_codes, subtitle_language_key as key};

    #[test]
    fn asks_for_the_label_and_the_sort_code() {
        assert_eq!(culture_codes(" ENG_us "), ["en"]);
        // "ces" has no label alias, but sorts as "cs".
        assert_eq!(culture_codes("ces"), ["ces", "cs"]);
        assert!(culture_codes("und").is_empty() && culture_codes("iv").is_empty());
        assert!(culture_codes("Portuguese").is_empty() && culture_codes(" ").is_empty());
        assert_eq!(culture_codes("-x"), [""]);
    }

    #[test]
    fn names_languages_from_the_callers_culture_data() {
        let names: LanguageNames = serde_json::from_str(
            r#"{"en":"English","qq":null,"xx":"XX","nb":"norwegian bokmål","":""}"#,
        )
        .unwrap();
        let display = |tag: &str| names.display(Some(tag));
        assert_eq!(display(" eng-US").as_deref(), Some("English"));
        assert_eq!(display("nb").as_deref(), Some("Norwegian Bokmål"));
        assert_eq!(
            display("brazilian  portuguese").as_deref(),
            Some("Brazilian  Portuguese")
        );
        assert_eq!(display("qq-a").as_deref(), Some("QQ-A"));
        assert_eq!(display("xx").as_deref(), Some("XX"));
        assert_eq!(display("-x"), None);
        assert_eq!(display("und"), None);
        assert_eq!(names.display(None), None);
    }

    #[test]
    fn folds_tags() {
        assert_eq!(key(Some(" ENG_us ")).as_deref(), Some("en"));
        assert_eq!(key(Some("fre")).as_deref(), Some("fr"));
        assert_eq!(key(Some("pt-BR")).as_deref(), Some("pt"));
        assert_eq!(key(Some("und")), None);
        assert_eq!(key(Some("  ")), None);
        assert_eq!(key(Some("-x")).as_deref(), Some(""));
    }
}
