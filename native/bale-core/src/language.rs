//! The languages of tracks and cards: the key by which two tags are the same language, and their English names, which are
//! .NET's (`language_names_table.rs`), as they were when C# made the labels.

use crate::dotnet::{char_to_upper_invariant, lower, non_empty, upper};
use crate::language_names_table::{LANGUAGES, REGIONS, SCRIPTS};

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

/// Whether two tags name the same regional or written variant of a language, whatever their spelling: `pt-BR`, `pt_br` and
/// `por-BR`. A Chinese region counts as the script it writes, since the settings offer `zh-Hans` and `zh-Hant` while files
/// often say `zh-CN` or `zh-TW` (SubtitleLanguage.kt `isSameLanguageVariant`).
pub fn is_same_language_variant(first: Option<&str>, second: Option<&str>) -> bool {
    let variant = language_variant_key(first);
    variant.is_some() && variant == language_variant_key(second)
}

fn language_variant_key(value: Option<&str>) -> Option<String> {
    let primary = subtitle_language_key(value)?;
    let tag = lower(non_empty(value)?).replace('_', "-");
    let subtags = tag.split_once('-').map_or("", |(_, subtags)| subtags);
    let script = subtags.split('-').find_map(|subtag| match subtag {
        "hans" | "cn" | "sg" => Some("hans"),
        "hant" | "tw" | "hk" | "mo" => Some("hant"),
        _ => None,
    });
    let subtags = script.filter(|_| primary == "zh").unwrap_or(subtags);
    Some(format!("{primary}-{subtags}"))
}

/// A track language as the labels show it ("English", "Portuguese"), without its region; `None` for a missing or
/// undetermined one.
pub fn display_name(value: Option<&str>) -> Option<String> {
    let trimmed = non_empty(value)?;
    let tag = lower(trimmed).replace('_', "-");
    let primary = tag.split('-').next().unwrap_or_default();
    // Longer than a language code: a name in words, shown as it is.
    if primary.encode_utf16().count() > 3 {
        return Some(capitalize_words(trimmed));
    }
    let code = LABEL_ALIASES
        .iter()
        .find(|(alias, _)| *alias == primary)
        .map_or(primary, |(_, code)| *code);
    // "und" is ISO 639's "undetermined". .NET's invariant culture is "iv", and that of a tag without a language.
    if matches!(code, "" | "und" | "iv") {
        return None;
    }
    // A language that is called like its code ("ewe") shows as a code does.
    let name = name_of(LANGUAGES, code).filter(|name| !name.eq_ignore_ascii_case(code));
    Some(name.map_or_else(|| upper(trimmed), capitalize_words))
}

/// A title's original language as its badge shows it, which is .NET's `DisplayName` of the whole tag: "Portuguese (Brazil)",
/// "Chinese (Simplified, Taiwan)". Most titles have a bare code; the tag of a book is its file's own, may be a word, which
/// .NET takes for a code ("english"), and may have parts without a name ("en-draft" is "English (DRAFT)"). `None` for what
/// isn't a tag: it shows itself.
pub fn tag_name(tag: &str) -> Option<String> {
    // .NET takes one underscore, not two. A part of a single letter starts an extension of the tag, which has no name.
    let is_part =
        |part: &str| part.len() > 1 && part.bytes().all(|byte| byte.is_ascii_alphanumeric());
    if !tag.split(['-', '_']).all(is_part) || tag.matches('_').count() > 1 {
        return None;
    }
    let mut parts = tag.split(['-', '_']).peekable();
    let language = parts.next()?.to_ascii_lowercase();
    if language.len() > 11 {
        return None;
    }
    let script = parts
        .next_if(|part| part.len() == 4 && part.bytes().all(|byte| byte.is_ascii_alphabetic()));
    let script = script.map(|script| capitalize_words(&script.to_ascii_lowercase()));
    let region = parts
        .next_if(|part| part.len() < 4)
        .map(str::to_ascii_uppercase);
    let others = parts
        .map(str::to_ascii_uppercase)
        .collect::<Vec<_>>()
        .join("_");

    let script = script.as_deref().map(|code| named(SCRIPTS, code));
    let region = region.as_deref().map(|code| named(REGIONS, code));
    let others = Some(others.as_str()).filter(|others| !others.is_empty());
    let variety: Vec<&str> = script.into_iter().chain(region).chain(others).collect();
    let language = match (language.as_str(), variety.is_empty()) {
        ("und", false) => "Unknown language",
        (code, _) => named(LANGUAGES, code),
    };
    Some(if variety.is_empty() {
        language.to_owned()
    } else {
        format!("{language} ({})", variety.join(", "))
    })
}

fn name_of(table: &'static [(&str, &str)], code: &str) -> Option<&'static str> {
    let at = table.binary_search_by_key(&code, |(code, _)| code).ok()?;
    Some(table[at].1)
}

/// The code itself when the table lacks it.
fn named<'a>(table: &'static [(&str, &str)], code: &'a str) -> &'a str {
    name_of(table, code).unwrap_or(code)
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
    use super::subtitle_language_key as key;
    use super::*;

    #[test]
    fn labels_name_the_language_of_a_tag() {
        let display = |tag: &str| display_name(Some(tag));
        assert_eq!(display(" eng-US").as_deref(), Some("English"));
        assert_eq!(display("pt_BR").as_deref(), Some("Portuguese"));
        assert_eq!(display("nob").as_deref(), Some("Norwegian Bokmål"));
        assert_eq!(display("ces").as_deref(), Some("Czech"));
        assert_eq!(
            display("brazilian  portuguese").as_deref(),
            Some("Brazilian  Portuguese")
        );
        assert_eq!(display("qq-a").as_deref(), Some("QQ-A"));
        // Its name is its code.
        assert_eq!(display("ewe").as_deref(), Some("EWE"));
        for undetermined in ["und", "iv", "-x", " "] {
            assert_eq!(display(undetermined), None, "{undetermined}");
        }
        assert_eq!(display_name(None), None);
    }

    #[test]
    fn a_languages_key_is_its_two_letter_code() {
        for (tag, code) in [
            ("ENG", "en"),
            ("eng-US", "en"),
            ("  ENG_us ", "en"),
            ("fre", "fr"),
            ("ger", "de"),
            ("chi", "zh"),
            ("zho", "zh"),
            ("zh-Hant", "zh"),
            ("baq-ES", "eu"),
            ("English", "english"),
            ("x", "x"),
            ("İng", "İng"),
            ("-x", ""),
            ("_", ""),
        ] {
            assert_eq!(key(Some(tag)).as_deref(), Some(code), "{tag}");
        }
        for none in [None, Some(""), Some(" "), Some("und")] {
            assert_eq!(key(none), None, "{none:?}");
        }
    }

    #[test]
    fn a_variant_is_the_same_in_every_spelling() {
        let same = |a: &str, b: &str| {
            assert_eq!(
                is_same_language_variant(Some(a), Some(b)),
                is_same_language_variant(Some(b), Some(a))
            );
            is_same_language_variant(Some(a), Some(b))
        };
        for (a, b) in [
            ("pt-BR", " pt_br "),
            ("pt-BR", "por-BR"),
            ("en", "eng"),
            ("zh-Hans", "zh-CN"),
            ("zh-Hans", "chi-SG"),
            ("zh-Hant", "zh-TW"),
            ("zh-Hant", "zh_Hant_HK"),
            ("zh-MO", "zh-TW"),
            ("es-419", "spa-419"),
        ] {
            assert!(same(a, b), "{a} {b}");
        }
        for (a, b) in [
            ("pt", "pt-BR"),
            ("pt-PT", "pt-BR"),
            ("zh", "zh-Hans"),
            ("zh-CN", "zh-TW"),
            // Only Chinese is written by region.
            ("en-SG", "en-CN"),
            ("und", "und"),
            ("", ""),
        ] {
            assert!(!same(a, b), "{a} {b}");
        }
        assert!(!is_same_language_variant(None, None));
    }

    #[test]
    fn a_badge_names_the_whole_tag() {
        let names = [
            ("en", "English"),
            ("ENG", "English"),
            ("ewe", "Ewe"),
            // What TMDB calls Cantonese, and no language.
            ("cn", "cn"),
            ("xx", "xx"),
            ("en-GB", "English (United Kingdom)"),
            ("pt_br", "Portuguese (Brazil)"),
            ("es-419", "Spanish (Latin America)"),
            ("zh-Hans", "Chinese (Simplified)"),
            ("ZH-hant-tw", "Chinese (Traditional, Taiwan)"),
            ("xx-abcd-qx", "xx (Abcd, QX)"),
            ("und-US", "Unknown language (United States)"),
            ("English", "english"),
            ("en-GB-oed", "English (United Kingdom, OED)"),
            ("xx-invalid-code", "xx (INVALID_CODE)"),
        ];
        for (tag, name) in names {
            assert_eq!(tag_name(tag).as_deref(), Some(name), "{tag}");
        }
        for itself in [
            "",
            "e",
            "English (US)",
            "日本語",
            "en-",
            "zh_Hans_CN",
            "en-x-own",
            "SimplifiedChinese",
        ] {
            assert_eq!(tag_name(itself), None, "{itself}");
        }
    }

    /// Of languages and tags as films, books and servers have them: .NET said the same.
    #[test]
    fn labels_and_badges_say_the_recorded_names() {
        type Names = (String, Option<String>, Option<String>);
        let recorded = include_str!("../tests/fixtures/language-names.json");
        let recorded: Vec<Names> = serde_json::from_str(recorded).unwrap();
        assert!(recorded.len() > 100);
        for (tag, label, badge) in recorded {
            assert_eq!(display_name(Some(&tag)), label, "{tag}");
            assert_eq!(tag_name(&tag), badge, "{tag}");
        }
    }

    #[test]
    fn the_tables_are_sorted() {
        for table in [LANGUAGES, SCRIPTS, REGIONS] {
            assert!(table.is_sorted_by(|(a, _), (b, _)| a < b));
        }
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
