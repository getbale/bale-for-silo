//! What the tests compare the drawing with: the UI spec (docs/ui) and the bundled fonts; and the source of the Windows
//! drawing, whose constants a test on Linux can only read. No value of the spec is written down here.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::layout::color::with_alpha;

fn crate_path(path: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(path)
}

pub fn repository_file(path: &str) -> Vec<u8> {
    let path = crate_path("../..").join(path);
    std::fs::read(&path).unwrap_or_else(|error| {
        panic!("{error}: docs/ui is a submodule (git submodule update --init)")
    })
}

/// A text of the spec by its path under docs/ui.
pub fn spec_file(path: &str) -> String {
    String::from_utf8(repository_file(&format!("docs/ui/{path}"))).unwrap()
}

/// The Xbox's tokens as the spec's generator resolved them: each value by its path, "tokens/gap/S". The crate has no
/// JSON among its dependencies, and this file needs little of it.
pub struct Tokens(BTreeMap<String, String>);

impl Tokens {
    pub fn xbox() -> Self {
        let text = spec_file("tokens/ui-tokens.xbox.json");
        let mut values = BTreeMap::new();
        let rest = read_value(text.trim(), "", &mut values);
        assert_eq!(rest, "", "text after the tokens");
        Self(values)
    }

    fn text(&self, path: &str) -> &str {
        let value = self.0.get(path);
        value.unwrap_or_else(|| panic!("the spec has no {path}"))
    }

    pub fn number(&self, path: &str) -> f32 {
        self.text(path).parse().unwrap()
    }

    /// `#RRGGBB` as an opaque ARGB value.
    pub fn argb(&self, path: &str) -> u32 {
        let hex = self.text(path).strip_prefix('#').unwrap();
        assert_eq!(hex.len(), 6, "{path}");
        0xFF00_0000 | u32::from_str_radix(hex, 16).unwrap()
    }

    /// A colour with its `color` and `alpha` under one name.
    pub fn see_through(&self, path: &str) -> u32 {
        let alpha = self.number(&format!("{path}/alpha"));
        with_alpha(self.argb(&format!("{path}/color")), alpha)
    }

    pub fn word(&self, path: &str) -> &str {
        self.text(path)
    }
}

/// Reads one JSON value into `values` under `path`; the text after it is left.
fn read_value<'a>(text: &'a str, path: &str, values: &mut BTreeMap<String, String>) -> &'a str {
    let below = |name: &str| match path {
        "" => name.to_owned(),
        _ => format!("{path}/{name}"),
    };
    if let Some(mut rest) = text.strip_prefix('{') {
        while !rest.trim_start().starts_with('}') {
            let (name, after) = read_string(rest.trim_start_matches([',', ' ', '\n']));
            let after = after.trim_start().strip_prefix(':').unwrap();
            rest = read_value(after.trim_start(), &below(name), values);
        }
        return &rest.trim_start()[1..];
    }
    if let Some(mut rest) = text.strip_prefix('[') {
        let mut index = 0;
        while !rest.trim_start().starts_with(']') {
            let item = rest.trim_start_matches([',', ' ', '\n']);
            rest = read_value(item, &below(&index.to_string()), values);
            index += 1;
        }
        return &rest.trim_start()[1..];
    }
    let (value, rest) = if text.starts_with('"') {
        read_string(text)
    } else {
        text.split_at(text.find([',', '}', ']', '\n']).unwrap())
    };
    values.insert(path.to_owned(), value.to_owned());
    rest
}

fn read_string(text: &str) -> (&str, &str) {
    let (string, rest) = text.strip_prefix('"').unwrap().split_once('"').unwrap();
    assert!(!string.contains('\\'), "an escape: {string}");
    (string, rest)
}

/// The number that follows `marker` in a text of the spec. Where the marker stands more than once, each place has to say
/// the same number.
pub fn number_after(text: &str, marker: &str) -> f32 {
    let number = |(start, _): (usize, &str)| {
        let digits = text[start + marker.len()..]
            .chars()
            .take_while(|&letter| letter.is_ascii_digit() || letter == '.')
            .collect::<String>();
        digits.parse::<f32>().ok()
    };
    let found: Vec<f32> = text.match_indices(marker).filter_map(number).collect();
    let [first, others @ ..] = &found[..] else {
        panic!("the spec no longer has a number after {marker:?}");
    };
    assert!(
        others.iter().all(|other| other == first),
        "{marker:?}: {found:?}"
    );
    *first
}

/// One function of a render script, so that a marker is looked for in the page it draws.
pub fn script_function<'a>(script: &'a str, name: &str) -> &'a str {
    let start = script.find(&format!("\ndef {name}(")).unwrap();
    let body = &script[start + 1..];
    &body[..body.find("\n\n\n").unwrap_or(body.len())]
}

/// A source file of this crate, its white space as single blanks: where a line breaks says nothing.
pub struct Source {
    pub name: String,
    text: String,
}

impl Source {
    pub fn new(path: &str) -> Self {
        let text = std::fs::read_to_string(crate_path("src").join(path)).unwrap();
        let words: Vec<&str> = text.split_whitespace().collect();
        Self {
            name: path.to_owned(),
            text: words.join(" "),
        }
    }

    pub fn says(&self, code: &str) {
        assert!(self.text.contains(code), "{} has no `{code}`", self.name);
    }

    /// Of every constant of this name: a number, a colour, or one number divided by another.
    pub fn constants(&self, name: &str) -> Vec<f64> {
        let marker = format!("const {name}: ");
        let after = self.text.split(&marker).skip(1);
        let values = after.map(|rest| {
            let (_, value) = rest.split_once("= ").unwrap();
            let (value, _) = value.split_once(';').unwrap();
            value.split(" / ").map(literal).reduce(|a, b| a / b)
        });
        values.map(Option::unwrap).collect()
    }

    pub fn constant(&self, name: &str) -> f64 {
        match self.constants(name)[..] {
            [value] => value,
            _ => panic!("{} has not one {name}", self.name),
        }
    }
}

fn literal(text: &str) -> f64 {
    let plain = text.replace('_', "");
    let value = match plain.strip_prefix("0x") {
        Some(hex) => u32::from_str_radix(hex, 16).ok().map(f64::from),
        None => plain.parse().ok(),
    };
    value.unwrap_or_else(|| panic!("not a number: {text}"))
}

/// Every file of the Windows drawing.
pub fn windows_sources() -> Vec<Source> {
    let mut folders = vec!["win".to_owned()];
    let mut sources = Vec::new();
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(crate_path("src").join(&folder)).unwrap() {
            let entry = entry.unwrap();
            let path = format!("{folder}/{}", entry.file_name().to_str().unwrap());
            if entry.file_type().unwrap().is_dir() {
                folders.push(path);
            } else if path.ends_with(".rs") {
                sources.push(Source::new(&path));
            }
        }
    }
    sources
}
