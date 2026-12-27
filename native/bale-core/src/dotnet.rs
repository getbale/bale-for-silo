//! .NET semantics the C# originals relied on, so ports match exactly.

/// .NET `EqualityComparer<double>.Default.Equals` semantics: `NaN == NaN`, `-0.0 == +0.0`.
#[inline]
pub(crate) fn dotnet_double_equals(a: f64, b: f64) -> bool {
    a == b || (a.is_nan() && b.is_nan())
}

/// .NET `Math.Max(double, double)` semantics: NaN propagates, `+0.0` beats `-0.0`.
#[inline]
pub(crate) fn dotnet_max(a: f64, b: f64) -> f64 {
    if a.is_nan() {
        return a;
    }
    if b.is_nan() {
        return b;
    }
    if a > b {
        a
    } else if b > a {
        b
    } else if a == 0.0 {
        if a.is_sign_positive() { a } else { b }
    } else {
        a
    }
}

/// .NET `Math.Min(double, double)` semantics: NaN propagates, `-0.0` beats `+0.0`.
#[inline]
pub(crate) fn dotnet_min(a: f64, b: f64) -> f64 {
    if a.is_nan() {
        return a;
    }
    if b.is_nan() {
        return b;
    }
    if a < b {
        a
    } else if b < a {
        b
    } else if a == 0.0 {
        if a.is_sign_negative() { a } else { b }
    } else {
        a
    }
}

/// `ToLowerInvariant`: one character to one. A character whose lowercase expands (only U+0130 İ)
/// stays as is, and Σ never becomes final ς, as .NET does (checked by BaleCoreNativeTests).
pub fn lower(value: &str) -> String {
    value.chars().map(simple_lower).collect()
}

/// `?.Trim().ToLowerInvariant()`. Rust's and .NET's whitespace sets are both Unicode White_Space.
pub fn trim_lower(value: Option<&str>) -> Option<String> {
    value.map(|value| lower(value.trim()))
}

/// `ToUpperInvariant` of a whole string: one character to one, as the ordinal mapping, but ſ becomes S.
/// Unlike `char.ToUpperInvariant` it sees a character outside the BMP whole.
pub fn upper(value: &str) -> String {
    value.chars().map(invariant_upper).collect()
}

fn invariant_upper(c: char) -> char {
    match c {
        '\u{17f}' => 'S',
        // Pairs newer than .NET's ordinal table, which its casing data does have.
        '\u{16ebb}'..='\u{16ed3}' => c.to_uppercase().next().unwrap_or(c),
        _ => simple_upper(c),
    }
}

/// `CultureInfo.InvariantCulture.TextInfo.ToTitleCase`: each word starts with a capital and goes on in lower case, but one
/// without a lower-case letter stays as it is ("USA"). What follows an apostrophe always goes on in lower case.
pub fn title_case(value: &str) -> String {
    use unicode_general_category::GeneralCategory::*;
    use unicode_general_category::get_general_category as category;
    let is_letter = |c: char| {
        matches!(
            category(c),
            UppercaseLetter | LowercaseLetter | TitlecaseLetter | ModifierLetter | OtherLetter
        )
    };
    let goes_on = |c: char| {
        is_letter(c)
            || c == '\''
            || matches!(
                category(c),
                NonspacingMark
                    | SpacingMark
                    | EnclosingMark
                    | DecimalNumber
                    | LetterNumber
                    | OtherNumber
                    | PrivateUse
                    | Unassigned
            )
    };
    let mut text = String::with_capacity(value.len());
    let mut rest = value;
    while let Some(first) = rest.chars().next() {
        rest = &rest[first.len_utf8()..];
        if !is_letter(first) {
            text.push(first);
            continue;
        }
        text.push(match first {
            'Ǆ'..='ǆ' => 'ǅ',
            'Ǉ'..='ǉ' => 'ǈ',
            'Ǌ'..='ǌ' => 'ǋ',
            'Ǳ'..='ǳ' => 'ǲ',
            _ => invariant_upper(first),
        });
        let end = rest.find(|c| !goes_on(c)).unwrap_or(rest.len());
        let (word, after) = rest.split_at(end);
        let is_lower = |c: char| category(c) == LowercaseLetter;
        let mut has_lower_case = is_lower(first);
        for part in word.split_inclusive('\'') {
            has_lower_case |= part.chars().any(is_lower);
            text.push_str(&if has_lower_case {
                lower(part)
            } else {
                part.to_owned()
            });
            has_lower_case = true;
        }
        rest = after;
    }
    text
}

/// `value?.Contains(token, StringComparison.OrdinalIgnoreCase) == true`.
pub fn contains_ignore_case(value: Option<&str>, token: &str) -> bool {
    value.is_some_and(|value| ordinal_fold(value).contains(&ordinal_fold(token)))
}

fn ordinal_fold(value: &str) -> String {
    value.chars().map(simple_upper).collect()
}

/// `string.Equals(a, b, StringComparison.OrdinalIgnoreCase)`; a null `a` is never equal.
pub fn eq_ignore_case(a: Option<&str>, b: &str) -> bool {
    a.is_some_and(|a| a.chars().map(simple_upper).eq(b.chars().map(simple_upper)))
}

/// `a.StartsWith(prefix, StringComparison.OrdinalIgnoreCase)`.
pub fn starts_with_ignore_case(value: &str, prefix: &str) -> bool {
    let mut chars = value.chars();
    prefix.chars().all(|p| {
        chars
            .next()
            .is_some_and(|c| simple_upper(c) == simple_upper(p))
    })
}

/// `string.IsNullOrWhiteSpace`.
pub fn is_blank(value: Option<&str>) -> bool {
    value.is_none_or(|value| value.trim().is_empty())
}

/// `value?.Trim() is { Length: > 0 } trimmed ? trimmed : null`.
pub fn non_empty(value: Option<&str>) -> Option<&str> {
    value.map(str::trim).filter(|value| !value.is_empty())
}

/// A double as System.Text.Json writes it with `AllowNamedFloatingPointLiterals`: a number, or
/// "NaN", "Infinity" or "-Infinity".
pub fn double<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<f64, D::Error> {
    #[derive(serde::Deserialize)]
    #[serde(untagged)]
    enum Double<'a> {
        Number(f64),
        Named(&'a str),
    }
    match serde::Deserialize::deserialize(deserializer)? {
        Double::Number(value) => Ok(value),
        Double::Named("NaN") => Ok(f64::NAN),
        Double::Named("Infinity") => Ok(f64::INFINITY),
        Double::Named("-Infinity") => Ok(f64::NEG_INFINITY),
        Double::Named(_) => Err(serde::de::Error::custom("not a double")),
    }
}

/// `value.ToString("0.0")` (more generally `"0." + decimals zeros`) with the invariant culture, as
/// .NET Core 3.0+ formats a double for a custom format: 15 significant digits first, then the
/// digit string rounded half away from zero. Rust's `{:.1}` rounds the exact binary value instead,
/// so 0.15 would print "0.1" where .NET prints "0.2". Checked against .NET by BaleCoreNativeTests.
pub fn format_fixed(value: f64, decimals: usize) -> String {
    if value.is_nan() {
        return "NaN".to_owned();
    }
    if value.is_infinite() {
        // The invariant culture's symbols, not "∞".
        return if value > 0.0 { "Infinity" } else { "-Infinity" }.to_owned();
    }
    let negative = value.is_sign_negative();
    // 15 significant digits, correctly rounded, as d.dddddddddddddde±x.
    let (mut digits, point) = if value == 0.0 {
        (vec![0u8], 1i64)
    } else {
        let text = format!("{:.14e}", value.abs());
        let (mantissa, exponent) = text.split_once('e').unwrap_or((&text, "0"));
        let digits: Vec<u8> = mantissa
            .bytes()
            .filter(u8::is_ascii_digit)
            .map(|b| b - b'0')
            .collect();
        (digits, exponent.parse::<i64>().unwrap_or(0) + 1)
    };
    // Round the digit string to `decimals` places after the point, half up on the next digit.
    let keep = point + decimals as i64;
    let mut point = point;
    if keep < 0 {
        digits = vec![0];
        point = 1;
    } else if (keep as usize) < digits.len() {
        let round_up = digits[keep as usize] >= 5;
        digits.truncate(keep as usize);
        if round_up {
            let mut i = digits.len();
            loop {
                if i == 0 {
                    digits.insert(0, 1);
                    point += 1;
                    break;
                }
                i -= 1;
                if digits[i] == 9 {
                    digits[i] = 0;
                } else {
                    digits[i] += 1;
                    break;
                }
            }
        }
    }
    let digit = |i: i64| {
        if i >= 0 && (i as usize) < digits.len() {
            char::from(b'0' + digits[i as usize])
        } else {
            '0'
        }
    };
    let mut integer: String = (0..point.max(0))
        .map(digit)
        .collect::<String>()
        .trim_start_matches('0')
        .to_owned();
    if integer.is_empty() {
        integer.push('0');
    }
    let fraction: String = (point..point + decimals as i64).map(digit).collect();
    let mut text = String::new();
    if negative {
        text.push('-');
    }
    text.push_str(&integer);
    if decimals > 0 {
        text.push('.');
        text.push_str(&fraction);
    }
    text
}

/// `Math.Round(value, decimals, MidpointRounding.AwayFromZero)` for one or more decimals. .NET 11 rounds the double's
/// exact value (1.0005 is just below the half, so it gives 1), not `value * 1000`. Checked against .NET by
/// RustPortPlaybackStatsDifferentialTests.
pub fn round_half_away(value: f64, decimals: usize) -> f64 {
    if !value.is_finite() {
        return value;
    }
    let magnitude = value.abs();
    // Rust formats the exact value too, but an exact half goes to the even digit. A double is one only when it ends
    // with a 5 one decimal further on: then it is a multiple of 2^-(decimals + 1).
    let longer = format!("{:.*}", decimals + 1, magnitude);
    let ends_there = (magnitude * f64::from(1u32 << (decimals + 1))).fract() == 0.0;
    let text = if ends_there && longer.ends_with('5') {
        let digits = longer[..longer.len() - 1].replace('.', "");
        let up = digits.parse::<u128>().unwrap_or(0) + 1;
        let up = format!("{up:0width$}", width = decimals + 1);
        let (whole, fraction) = up.split_at(up.len() - decimals);
        format!("{whole}.{fraction}")
    } else {
        format!("{magnitude:.decimals$}")
    };
    text.parse().unwrap_or(magnitude).copysign(value)
}

/// [`double`] for a nullable double.
pub fn optional_double<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<f64>, D::Error> {
    #[derive(serde::Deserialize)]
    struct Wrapped(#[serde(deserialize_with = "double")] f64);
    Ok(
        <Option<Wrapped> as serde::Deserialize>::deserialize(deserializer)?
            .map(|Wrapped(value)| value),
    )
}

/// `double.TryParse(text, NumberStyles.Float, CultureInfo.InvariantCulture)`: optional white space
/// (tab to carriage return and space) around an optional sign, digits with an optional point, an
/// optional exponent; or the invariant culture's "Infinity" / "NaN", case-insensitively.
/// .NET Core 3.0+ parses correctly rounded and overflows to infinity, as Rust's parser does.
pub fn parse_float(text: &str) -> Option<f64> {
    let text = text.trim_matches(|c: char| matches!(c, '\t'..='\r' | ' '));
    let (sign, body) = match text.as_bytes().first() {
        Some(b'+') => (1.0, &text[1..]),
        Some(b'-') => (-1.0, &text[1..]),
        _ => (1.0, text),
    };
    if body.eq_ignore_ascii_case("infinity") {
        return Some(sign * f64::INFINITY);
    }
    if body.eq_ignore_ascii_case("nan") {
        return Some(f64::NAN);
    }
    let bytes = body.as_bytes();
    let mut i = 0;
    let digits = |i: &mut usize| {
        let start = *i;
        while *i < bytes.len() && bytes[*i].is_ascii_digit() {
            *i += 1;
        }
        *i - start
    };
    let mut mantissa = digits(&mut i);
    if i < bytes.len() && bytes[i] == b'.' {
        i += 1;
        mantissa += digits(&mut i);
    }
    if mantissa == 0 {
        return None;
    }
    if i < bytes.len() && matches!(bytes[i], b'e' | b'E') {
        i += 1;
        if i < bytes.len() && matches!(bytes[i], b'+' | b'-') {
            i += 1;
        }
        if digits(&mut i) == 0 {
            return None;
        }
    }
    if i != bytes.len() {
        return None;
    }
    body.parse::<f64>().ok().map(|value| sign * value)
}

/// `bool.TryParse`: "true" or "false" ignoring case, with white space and NULs around it.
pub fn parse_bool(text: &str) -> Option<bool> {
    let word = text.trim_matches(|c: char| c.is_whitespace() || c == '\0');
    [true, false]
        .into_iter()
        .find(|value| word.eq_ignore_ascii_case(if *value { "true" } else { "false" }))
}

/// `long.TryParse(text, NumberStyles.Integer, CultureInfo.InvariantCulture)`: optional ASCII white space around,
/// one leading '+' or '-', decimal digits, trailing NULs allowed; overflow fails.
pub fn parse_long(text: &str) -> Option<i64> {
    let ws = |c: char| matches!(c, '\u{9}'..='\u{d}' | ' ');
    let text = text.trim_end_matches('\0');
    let text = text.trim_start_matches(ws).trim_end_matches(ws);
    let (negative, digits) = match text.as_bytes().first() {
        Some(b'-') => (true, &text[1..]),
        Some(b'+') => (false, &text[1..]),
        _ => (false, text),
    };
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let mut total: i128 = 0;
    for b in digits.bytes() {
        total = total * 10 + i128::from(b - b'0');
        if total > i128::from(i64::MAX) + 1 {
            return None;
        }
    }
    i64::try_from(if negative { -total } else { total }).ok()
}

/// One UTF-16 code unit's general category, as .NET's char-based checks see it: characters outside
/// the BMP are two surrogates (category Cs), never letters or digits.
fn bmp_category(c: char) -> Option<unicode_general_category::GeneralCategory> {
    (u32::from(c) <= 0xFFFF).then(|| unicode_general_category::get_general_category(c))
}

/// `char.IsLetterOrDigit`: a letter (Lu, Ll, Lt, Lm, Lo) or a decimal digit (Nd).
pub fn is_letter_or_digit(c: char) -> bool {
    use unicode_general_category::GeneralCategory::*;
    matches!(
        bmp_category(c),
        Some(
            UppercaseLetter
                | LowercaseLetter
                | TitlecaseLetter
                | ModifierLetter
                | OtherLetter
                | DecimalNumber
        )
    )
}

/// Regex `[\p{L}\p{N}]`: any letter or number; a character outside the BMP is two surrogates, neither.
pub fn is_regex_letter_or_number(c: char) -> bool {
    use unicode_general_category::GeneralCategory::*;
    is_letter_or_digit(c) || matches!(bmp_category(c), Some(LetterNumber | OtherNumber))
}

/// Regex `\d`: a decimal digit (Nd).
pub fn is_regex_digit(c: char) -> bool {
    matches!(
        bmp_category(c),
        Some(unicode_general_category::GeneralCategory::DecimalNumber)
    )
}

/// What .NET's regex `\b` counts as a word character: `\w` (L, Mn, Nd, Pc) plus ZWNJ and ZWJ.
pub fn is_regex_boundary_word(c: char) -> bool {
    use unicode_general_category::GeneralCategory::*;
    matches!(c, '\u{200C}' | '\u{200D}')
        || matches!(
            bmp_category(c),
            Some(
                UppercaseLetter
                    | LowercaseLetter
                    | TitlecaseLetter
                    | ModifierLetter
                    | OtherLetter
                    | NonspacingMark
                    | DecimalNumber
                    | ConnectorPunctuation
            )
        )
}

fn simple_lower(c: char) -> char {
    let mut lower = c.to_lowercase();
    match (lower.next(), lower.next()) {
        (Some(single), None) => single,
        _ => c,
    }
}

/// One character's uppercase as `OrdinalIgnoreCase` compares it: a simple one-to-one mapping.
fn simple_upper(c: char) -> char {
    match c {
        // .NET leaves ı and ſ alone.
        '\u{131}' | '\u{17f}' => c,
        // Rust's Unicode tables are newer than .NET 11's, which has no pairs for these.
        '\u{277}'
        | '\u{27c}'
        | '\u{ab4b}'
        | '\u{ab4c}'
        | '\u{16ebb}'..='\u{16ed3}'
        | '\u{1df40}'..='\u{1df7f}' => c,
        // Greek with iota subscript: Rust expands these to two letters, the simple mapping is the titlecase one.
        '\u{1f80}'..='\u{1f87}' | '\u{1f90}'..='\u{1f97}' | '\u{1fa0}'..='\u{1fa7}' => {
            char::from_u32(u32::from(c) + 8).unwrap_or(c)
        }
        '\u{1fb3}' => '\u{1fbc}',
        '\u{1fc3}' => '\u{1fcc}',
        '\u{1ff3}' => '\u{1ffc}',
        _ => {
            let mut upper = c.to_uppercase();
            match (upper.next(), upper.next()) {
                (Some(single), None) => single,
                _ => c,
            }
        }
    }
}

/// `char.ToUpperInvariant`: as the ordinal mapping, but ſ becomes S. A character outside the BMP is two
/// surrogates to .NET and stays as it is.
pub fn char_to_upper_invariant(c: char) -> char {
    match c {
        '\u{17f}' => 'S',
        '\u{10000}'.. => c,
        _ => simple_upper(c),
    }
}

/// `StringComparer.Ordinal`: UTF-16 code units in order, null first.
pub fn ordinal_cmp(a: Option<&str>, b: Option<&str>) -> std::cmp::Ordering {
    match (a, b) {
        (Some(a), Some(b)) => a.encode_utf16().cmp(b.encode_utf16()),
        _ => a.is_some().cmp(&b.is_some()),
    }
}

/// `StringComparer.OrdinalIgnoreCase`: the upper-cased code points in order (not the UTF-16 units
/// `Ordinal` compares, so U+FFFF is before every surrogate pair), null first.
pub fn ordinal_ignore_case_cmp(a: Option<&str>, b: Option<&str>) -> std::cmp::Ordering {
    a.map(ordinal_fold).cmp(&b.map(ordinal_fold))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_dotnet() {
        assert_eq!(lower("ΣΑΣ İX"), "σασ İx");
        assert!(eq_ignore_case(Some("ORIGINAL_http"), "original_http"));
        assert!(!eq_ignore_case(None, ""));
        assert!(starts_with_ignore_case("xbox one x", "Xbox One"));
        assert!(!starts_with_ignore_case("Xbox", "Xbox One"));
        assert!(is_blank(Some(" \u{a0}")) && is_blank(None) && !is_blank(Some("a")));
        assert_eq!(non_empty(Some("  x ")), Some("x"));
    }

    #[test]
    fn long_parse_matches_dotnet() {
        assert_eq!(parse_long("+42"), Some(42));
        assert_eq!(parse_long("\t-9223372036854775808 "), Some(i64::MIN));
        assert_eq!(parse_long("9223372036854775808"), None);
        assert_eq!(parse_long("4 2"), None);
        assert_eq!(parse_long("42\0\0"), Some(42));
        assert_eq!(parse_long("\u{a0}42"), None);
        assert_eq!(parse_long("-"), None);
        assert_eq!(parse_long("1.0"), None);
    }

    #[test]
    fn bool_parse_matches_dotnet() {
        assert_eq!(parse_bool("\u{a0}TRUE\0"), Some(true));
        assert_eq!(parse_bool(" False\t"), Some(false));
        for text in ["", "1", "yes", "tr ue"] {
            assert_eq!(parse_bool(text), None, "{text}");
        }
    }

    #[test]
    fn ignore_case_order_is_by_code_point() {
        use std::cmp::Ordering::{Equal, Greater, Less};
        assert_eq!(ordinal_cmp(Some("\u{ffff}"), Some("😀")), Greater);
        assert_eq!(ordinal_ignore_case_cmp(Some("\u{ffff}"), Some("😀")), Less);
        assert_eq!(ordinal_ignore_case_cmp(Some("𐐨b"), Some("𐐀B")), Equal);
        assert_eq!(ordinal_ignore_case_cmp(None, Some("")), Less);
    }

    #[test]
    fn rounding_reads_the_exact_value() {
        assert_eq!(round_half_away(1.0005, 3), 1.0);
        assert_eq!(round_half_away(0.0625, 3), 0.063);
        assert_eq!(round_half_away(-2.25, 1), -2.3);
        assert_eq!(round_half_away(0.95, 1), 0.9);
        assert_eq!(round_half_away(9.75, 1), 9.8);
        assert_eq!(
            round_half_away(4_504_522_001_140.062_5, 3),
            4_504_522_001_140.063
        );
        assert_eq!(round_half_away(1e300, 3), 1e300);
        assert!(round_half_away(f64::NAN, 1).is_nan());
        assert!(round_half_away(-0.04, 1).is_sign_negative());
    }

    // The whole range is compared with .NET by RustPortProfilesDifferentialTests.
    #[test]
    fn upper_mappings_are_simple() {
        assert!(!eq_ignore_case(Some("ſ"), "s"));
        assert!(!eq_ignore_case(Some("ı"), "I"));
        assert!(!eq_ignore_case(Some("ß"), "SS"));
        assert!(eq_ignore_case(Some("ᾀᾳ𐐨"), "ᾈᾼ𐐀"));
        assert_eq!(char_to_upper_invariant('ſ'), 'S');
        assert_eq!(char_to_upper_invariant('ı'), 'ı');
        assert_eq!(char_to_upper_invariant('𐐨'), '𐐨');
    }

    #[derive(serde::Deserialize)]
    struct LetterCases {
        /// Characters in pairs: the same without case, and not the same although one is made from the other.
        same: String,
        different: String,
        /// How far apart the cases are in scripts beyond U+FFFF; there every such pair that isn't in `same` differs.
        distances: Vec<u32>,
        /// Characters newer than .NET's own table, where its answer depends on the machine.
        unassigned: Vec<(u32, u32)>,
    }

    /// Recorded from .NET for every character up to U+1FFFF.
    #[test]
    fn every_character_compares_without_case_as_recorded() {
        let cases = include_str!("../tests/fixtures/letter-cases.json");
        let cases: LetterCases = serde_json::from_str(cases).unwrap();
        let equal = |a: char, b: char| eq_ignore_case(Some(&a.to_string()), &b.to_string());
        let pairs = |text: &str| -> Vec<(char, char)> {
            let all: Vec<char> = text.chars().collect();
            all.chunks(2).map(|pair| (pair[0], pair[1])).collect()
        };
        let same = pairs(&cases.same);
        assert!(same.len() > 2700);
        for &(a, b) in &same {
            assert!(equal(a, b), "{a:?} {b:?}");
        }
        for (a, b) in pairs(&cases.different) {
            assert!(!equal(a, b), "{a:?} {b:?}");
        }
        let same: std::collections::HashSet<_> = same.into_iter().collect();
        let is_known = |code| !(cases.unassigned.iter()).any(|&(a, b)| (a..=b).contains(&code));
        for (code, distance) in
            (0x10000..0x20000).flat_map(|code| cases.distances.iter().map(move |by| (code, by)))
        {
            let [a, b] = [code, code + distance].map(|code| char::from_u32(code).unwrap());
            if is_known(code + distance) && !same.contains(&(a, b)) {
                assert!(!equal(a, b), "{a:?} {b:?}");
            }
        }
    }

    #[test]
    fn whole_strings_upper_case_and_compare_without_case() {
        assert_eq!(upper("ſ ı ß 𐐨é"), "S ı ß 𐐀É");
        assert!(contains_ignore_case(Some("xFÓRCEDx"), "fórced"));
        assert!(!contains_ignore_case(Some("ſdh"), "sdh"));
        assert!(!contains_ignore_case(None, ""));
        use std::cmp::Ordering::*;
        assert_eq!(ordinal_ignore_case_cmp(Some("b"), Some("A")), Greater);
        assert_eq!(ordinal_ignore_case_cmp(Some("a"), Some("A")), Equal);
        assert_eq!(ordinal_ignore_case_cmp(None, Some("")), Less);
    }

    // Compared with .NET for every character by TitleFeedTests.
    #[test]
    fn title_case_leaves_words_without_a_lower_case_letter() {
        for (value, expected) in [
            ("behind the SCENES", "Behind The SCENES"),
            ("tv-show o'BRIEN'S mCDONALD", "Tv-Show O'brien's Mcdonald"),
            ("USA'S 3d x2Y a_b", "USA's 3D X2y A_B"),
            ("ǆ ßa e\u{301}É", "ǅ ßa E\u{301}é"),
            ("", ""),
        ] {
            assert_eq!(title_case(value), expected, "{value}");
        }
    }

    #[test]
    fn ordinal_order_is_by_utf16_unit() {
        use std::cmp::Ordering::*;
        assert_eq!(ordinal_cmp(Some("😀"), Some("\u{ffff}")), Less);
        assert_eq!(ordinal_cmp(Some("a"), Some("B")), Greater);
        assert_eq!(ordinal_cmp(None, Some("")), Less);
        assert_eq!(ordinal_cmp(None, None), Equal);
    }
}
