//! What an audio track's own title adds to its row (AudioTrackTitle.kt `meaningfulAudioTitle`, after Apple's
//! `TrackLabels.audioTitle`).

use std::ops::Range;

use super::track_labels::display_title;
use crate::dotnet::{contains_ignore_case, eq_ignore_case, lower, non_empty};
use crate::language::{LanguageNames, subtitle_language_key};
use crate::models::AudioTrack;

/// Codecs with their qualifiers and channel words, and ffprobe's codec descriptions, which the server uses as the title
/// of an untitled stream. A space stands where a separator may be or letters and digits meet: "eac 3" is "EAC3" and
/// "EAC-3". A longer name comes before the one it starts with.
const TECHNICAL_NAMES: &[&str] = &[
    "atsc",
    "a 52 a",
    "a 52 b",
    "a 52",
    "e ac 3",
    "eac 3",
    "ac 3",
    "ec 3",
    "dolby",
    "digital plus",
    "digital",
    "ddp",
    "dd",
    "true hd",
    "truehd",
    "mlp",
    "meridian lossless packing",
    "dts hd master audio",
    "dts hd high resolution audio",
    "dts hd high resolution",
    "dts hd hra",
    "dts hd hr",
    "dts hd ma",
    "dts hd",
    "dts hdma",
    "dts master audio",
    "dts ma",
    "dts es",
    "dts x",
    "dts",
    "dtshd master audio",
    "dtshd ma",
    "dtshd",
    "dtsx",
    "dca",
    "coherent acoustics",
    "he aac v 2",
    "he aac",
    "heaac v 2",
    "heaac",
    "aac lc",
    "aac latm",
    "aac",
    "advanced audio coding latm syntax",
    "advanced audio coding",
    "flac",
    "free lossless audio codec",
    "alac",
    "apple lossless audio codec",
    "opus",
    "interactive audio codec",
    "vorbis",
    "mp 2",
    "mp 3",
    "mpeg audio layer 1",
    "mpeg audio layer 2",
    "mpeg audio layer 3",
    "pcm signed",
    "pcm unsigned",
    "pcm s 16 le",
    "pcm s 24 le",
    "pcm s 32 le",
    "pcm bluray",
    "pcm dvd",
    "pcm",
    "lpcm",
    "little endian",
    "big endian",
    "for blu ray media",
    "stereo",
    "mono",
    "surround",
];

/// What makes a number a bit rate, a sample rate or a bit depth.
const RATE_UNITS: &[&str] = &[
    "kbps", "mbps", "bps", "kb s", "mb s", "kbit s", "mbit s", "bit s", "khz", "hz", "bits", "bit",
];

/// A track's title without the codec, channel layout, bit rate and language its row already shows: "Commentary (AC-3)"
/// reads "Commentary" and "TrueHD Atmos 7.1" reads "Atmos". `None` when nothing else is left ("DTS-HD MA 5.1") and for
/// a release name. Only whole words go, so "Commentary by Isaac" keeps its "aac".
pub(super) fn useful_audio_title(track: &AudioTrack, names: &LanguageNames) -> Option<String> {
    let title = non_empty(track.title.as_deref())?;
    let pieces = pieces(title);
    if is_release_name(title, &pieces) {
        return None;
    }
    let language = track.language.as_deref();
    let (language_name, language_key) = (names.display(language), subtitle_language_key(language));
    // A code counts only when written as one ("ENG"), so "por" in a title stays.
    let names_language = |word: &str| {
        let is_code = matches!(word.len(), 2 | 3) && word.bytes().all(|b| b.is_ascii_uppercase());
        eq_ignore_case(language_name.as_deref(), word)
            || is_code
                && language_key.is_some()
                && subtitle_language_key(Some(word)) == language_key
    };
    // E-AC-3 titles say Atmos as "JOC".
    let says_atmos = contains_ignore_case(Some(title), "atmos");
    let joint_object_coding = if says_atmos { " " } else { "Atmos" };

    let mut left = String::new();
    let mut copied = 0;
    let mut rest = pieces.as_slice();
    while let Some(first) = rest.first() {
        let word = &title[first.clone()];
        let mut goes_with_plus = false;
        let (count, instead) = if let Some(count) = technical_name(title, rest) {
            goes_with_plus = true;
            (count, Some(" "))
        } else if is_number(word) {
            let (count, technical) = number(title, rest);
            (count, technical.then_some(" "))
        } else if word.eq_ignore_ascii_case("joc") {
            (1, Some(joint_object_coding))
        } else {
            (1, names_language(word).then_some(" "))
        };
        if let Some(instead) = instead {
            left.push_str(&title[copied..first.start]);
            left.push_str(instead);
            copied = rest[count - 1].end;
            // "DD+", "AAC+"
            if goes_with_plus && title[copied..].starts_with('+') {
                copied += 1;
            }
        }
        rest = &rest[count..];
    }
    left.push_str(&title[copied..]);
    let left = tidy(&left);
    // A lone letter ("X") says nothing, nor does a name the demuxer made up.
    let says_something = left.chars().filter(|c| c.is_alphabetic()).count() > 1;
    (says_something && !is_demuxer_name(&left)).then(|| display_title(&left))
}

/// The runs of letters and the runs of digits: "AAC2.0" is "AAC", "2" and "0".
fn pieces(title: &str) -> Vec<Range<usize>> {
    let mut pieces: Vec<Range<usize>> = Vec::new();
    let mut last = None;
    for (at, c) in title.char_indices() {
        let is_digit = c.is_ascii_digit();
        let kind = (is_digit || c.is_alphabetic()).then_some(is_digit);
        match pieces.last_mut() {
            Some(piece) if kind.is_some() && kind == last => piece.end = at + c.len_utf8(),
            _ if kind.is_some() => pieces.push(at..at + c.len_utf8()),
            _ => {}
        }
        last = kind;
    }
    pieces
}

fn is_number(piece: &str) -> bool {
    piece.starts_with(|c: char| c.is_ascii_digit())
}

/// How many pieces the technical name takes that starts here.
fn technical_name(title: &str, pieces: &[Range<usize>]) -> Option<usize> {
    TECHNICAL_NAMES
        .iter()
        .find_map(|name| phrase(title, pieces, name))
}

/// The pieces of `phrase` when they start here, with nothing but separators between them.
fn phrase(title: &str, pieces: &[Range<usize>], phrase: &str) -> Option<usize> {
    let words = phrase.split(' ');
    let count = words.clone().count();
    let pieces = pieces.get(..count)?;
    let same = words
        .zip(pieces)
        .all(|(word, piece)| title[piece.clone()].eq_ignore_ascii_case(word));
    let joined = pieces.windows(2).all(|pair| {
        let gap = &title[pair[0].end..pair[1].start];
        gap.chars()
            .all(|c| c.is_whitespace() || ":._-/".contains(c))
    });
    (same && joined).then_some(count)
}

/// How many pieces the number that starts here takes, and whether it is technical: a channel layout ("5.1", "7.1.4",
/// "6ch") or a rate ("640 kbps", "48 kHz", "24-bit").
fn number(title: &str, pieces: &[Range<usize>]) -> (usize, bool) {
    let gap = |before: usize| {
        pieces
            .get(before)
            .map(|piece| &title[pieces[before - 1].end..piece.start])
    };
    let mut count = 1;
    while matches!(gap(count), Some("." | ",")) && is_number(&title[pieces[count].clone()]) {
        count += 1;
    }
    let is_layout = (2..=3).contains(&count)
        && pieces[..count].iter().all(|piece| piece.len() == 1)
        && (1..count).all(|before| gap(before) == Some("."));
    let joined = matches!(gap(count), Some("" | " " | "-"));
    let unit = |units: &[&str]| {
        let mut units = units.iter().filter(|_| joined);
        units.find_map(|unit| phrase(title, &pieces[count..], unit))
    };
    if let Some(unit) = unit(RATE_UNITS) {
        return (count + unit, true);
    }
    if (is_layout || count == 1)
        && let Some(unit) = unit(&["ch", "channels", "channel"])
    {
        return (count + unit, true);
    }
    (count, is_layout && gap(count) != Some(""))
}

/// What stands between the parts of a title.
fn is_separator(c: char) -> bool {
    "-–—:/|,·•".contains(c)
}

/// `text` without what the words that went leave behind: empty brackets, separators at its ends or next to each other
/// ("Latino / / BD"), and brackets that a part now starts with ("(US) (Original)" reads "US (Original)").
fn tidy(text: &str) -> String {
    let mut tidied = String::new();
    for c in text.chars() {
        tidied.push(c);
        let open = match c {
            ')' => '(',
            ']' => '[',
            _ => continue,
        };
        if let Some(start) = tidied.rfind(open)
            && !tidied[start..].contains(char::is_alphanumeric)
        {
            tidied.truncate(start);
            tidied.push(' ');
        }
    }
    let ends = |c: char| c.is_whitespace() || is_separator(c) || "_.+@".contains(c);
    let mut words: Vec<&str> = Vec::new();
    for word in tidied.trim_matches(ends).split_whitespace() {
        let follows_one = words
            .last()
            .is_some_and(|last| last.ends_with(is_separator));
        if !(follows_one && word.chars().all(is_separator)) {
            words.push(word);
        }
    }
    let mut starts_part = true;
    for at in 0..words.len() {
        if starts_part && let Some(count) = bracketed(&words[at..]) {
            words[at] = &words[at][1..];
            let last = &mut words[at + count - 1];
            *last = &last[..last.len() - 1];
        }
        starts_part = words[at].chars().all(is_separator);
    }
    // "( Commentary )"
    words.retain(|word| !word.is_empty());
    words.join(" ")
}

/// How many words the brackets take that the first one opens; None without any or with others inside.
fn bracketed(words: &[&str]) -> Option<usize> {
    let close = match words.first()?.chars().next()? {
        '(' => ')',
        '[' => ']',
        _ => return None,
    };
    let count = words.iter().position(|word| word.ends_with(close))? + 1;
    let brackets = words[..count].iter().flat_map(|word| word.chars());
    (brackets.filter(|c| "()[]".contains(*c)).count() == 2).then_some(count)
}

/// "Track 2", "Audio Track 2".
fn is_demuxer_name(title: &str) -> bool {
    let words: Vec<String> = pieces(title)
        .into_iter()
        .map(|piece| lower(&title[piece]))
        .collect();
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    matches!(words.as_slice(), ["track", number] | ["audio", "track", number] if is_number(number))
}

/// Release groups often stamp every track with the release name: it names the video or runs together with a year. A
/// source on its own is no sign of one, so "Director's Commentary (Blu-ray)" keeps its title.
fn is_release_name(title: &str, pieces: &[Range<usize>]) -> bool {
    const VIDEO: [&str; 13] = [
        "2160p", "1080p", "720p", "480p", "x264", "x265", "h.264", "h.265", "hevc", "10-bit",
        "hdr10", ".mkv", ".mp4",
    ];
    let is_year = |piece: &Range<usize>| {
        let word = &title[piece.clone()];
        word.len() == 4 && (word.starts_with("19") || word.starts_with("20"))
    };
    VIDEO
        .iter()
        .any(|marker| contains_ignore_case(Some(title), marker))
        || !title.contains(char::is_whitespace) && pieces.iter().any(is_year)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn title(title: &str, language: Option<&str>) -> Option<String> {
        let names =
            json!({ "en": "English", "de": "German", "ja": "Japanese", "pt": "Portuguese" });
        let track = json!({ "title": title, "language": language });
        useful_audio_title(
            &serde_json::from_value(track).unwrap(),
            &serde_json::from_value(names).unwrap(),
        )
    }

    /// Android's AudioTrackTitleTest and Apple's TrackLabelsTests.
    #[test]
    fn a_title_keeps_what_it_adds_to_its_row() {
        for (own, expected) in [
            ("TrueHD Atmos 7.1", "Atmos"),
            ("TrueHD.Atmos.7.1", "Atmos"),
            ("DDP 5.1 JOC", "Atmos"),
            ("DD+ 5.1 Atmos (JOC)", "Atmos"),
            ("Dolby Digital Plus + Dolby Atmos", "Atmos"),
            ("Commentary (AC-3)", "Commentary"),
            ("Commentary (DTS-HD MA 5.1)", "Commentary"),
            ("Commentary [DD+ 5.1]", "Commentary"),
            ("Commentary by Isaac", "Commentary by Isaac"),
            ("Midtsommar Director's Cut", "Midtsommar Director's Cut"),
            ("Flack Interview", "Flack Interview"),
            (
                "Director Commentary AAC 2.0 192 kbps",
                "Director Commentary",
            ),
            (
                "Descriptive Audio - Dolby Digital Plus 5.1",
                "Descriptive Audio",
            ),
            ("AAC2.0 Isolated Score", "Isolated Score"),
            ("Main AAC", "Main"),
            ("English (Commentary)", "Commentary"),
            ("ENG Isolated Score", "Isolated Score"),
            ("Commentary (ENG)", "Commentary"),
            ("Commentary, 48 kHz, 24-bit", "Commentary"),
            ("Commentary por Ana", "Commentary por Ana"),
            ("Japanese Dub", "Japanese Dub"),
            (
                "Director's Commentary (Blu-ray)",
                "Director's Commentary (Blu-ray)",
            ),
            ("Mix 10.5.1", "Mix 10.5.1"),
            ("5.1th Anniversary", "5.1th Anniversary"),
        ] {
            assert_eq!(title(own, Some("eng")).as_deref(), Some(expected), "{own}");
        }
    }

    /// Titles as files have them.
    #[test]
    fn what_goes_leaves_no_separators_or_brackets_behind() {
        for (own, expected) in [
            ("Latino / DD 5.1 / BD (FHD)", "Latino / BD (FHD)"),
            ("Dub / DTS-HD MA 5.1 / Original / BD", "Dub / Original / BD"),
            ("Dub, AC-3, 5.1, Original", "Dub, Original"),
            ("English (United States)", "United States"),
            (
                "English (United States) (Original)",
                "United States (Original)",
            ),
            (
                "English (United States) - DDP 5.1 Atmos",
                "United States - Atmos",
            ),
            (
                "Original | English (United States)",
                "Original | United States",
            ),
            ("English [US] (AAC 2.0)", "US"),
            (
                "Español (Latinoamérica) - DDP 5.1",
                "Español (Latinoamérica)",
            ),
            ("( Commentary )", "Commentary"),
            // Its own brackets and separators stay.
            ("Dub (Mix (2003))", "Dub (Mix (2003))"),
            ("(Mix (2003)) Dub", "(Mix (2003)) Dub"),
            ("(Dub", "(Dub"),
            ("Dub - Part 1: Original", "Dub - Part 1: Original"),
            ("feat. - Original", "feat. - Original"),
        ] {
            assert_eq!(title(own, Some("eng")).as_deref(), Some(expected), "{own}");
        }
    }

    #[test]
    fn a_title_that_only_repeats_its_row_is_none() {
        for own in [
            "DTS-HD MA 5.1",
            "DTS-HD Master Audio 7.1",
            "DTS-HD HRA",
            "DTS-ES 6.1",
            "DTS:X",
            "DTSX",
            "DTSHD",
            "ATSC A/52B (AC-3, E-AC-3)",
            "atsc a/52a (ac-3)",
            "AAC (Advanced Audio Coding)",
            "DCA (DTS Coherent Acoustics)",
            "TrueHD",
            "True HD 7.1.4",
            "FLAC (Free Lossless Audio Codec)",
            "PCM signed 24-bit little-endian",
            "PCM signed 20|24-bit big-endian for Blu-ray media",
            "pcm_s24le",
            "E-AC-3 640 kb/s 48kHz",
            "HE-AAC v2 Stereo",
            "6ch",
            "8 channels",
            "English 5.1",
            "ENG (eac3)",
            "Track 2",
            "Audio track 2 (aac)",
            "Film (2021) [Remux-2160p HEVC DV]",
            "Film.2021.1080p.BluRay.x264",
            "Film.2021.BluRay.DTS",
            "( )",
            " ",
        ] {
            assert_eq!(title(own, Some("eng")), None, "{own}");
        }
    }

    #[test]
    fn only_the_tracks_own_language_goes() {
        assert_eq!(
            title("German Commentary", Some("ger")).as_deref(),
            Some("Commentary")
        );
        assert_eq!(
            title("DEU Commentary", Some("ger")).as_deref(),
            Some("Commentary")
        );
        assert_eq!(
            title("English Dub", Some("jpn")).as_deref(),
            Some("English Dub")
        );
        assert_eq!(title("English", None).as_deref(), Some("English"));
        assert_eq!(title("English", Some("und")).as_deref(), Some("English"));
    }
}
