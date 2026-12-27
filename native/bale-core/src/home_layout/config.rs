//! A section's recipe `config` as canonical JSON (`SectionConfig.cs`): keys in UTF-16 order, the top-level
//! `filter_library_ids` sorted and unique, everything else as it was. The text must stay byte for byte what .NET's
//! `JsonDocument` and `Utf8JsonWriter` made of it, because configs are compared and cached as text.

use serde_json::value::RawValue;

/// `JsonDocumentOptions.MaxDepth`'s default.
const MAX_DEPTH: usize = 64;

/// The config can't be read: not JSON, nested too deep, or a string with half a surrogate pair. C# parses the same
/// text again to raise its own exception.
#[derive(Debug, PartialEq, Eq)]
pub struct InvalidConfig;

/// `SectionConfig.Canonical`: `None` for null, blank or anything but an object.
pub fn canonical(json: Option<&str>) -> Result<Option<String>, InvalidConfig> {
    let Some(json) = json.filter(|json| !crate::dotnet::is_blank(Some(json))) else {
        return Ok(None);
    };
    let Node::Object(members) = parse(json)? else {
        return Ok(None);
    };
    let mut out = String::with_capacity(json.len());
    write_object(&mut out, &members, true)?;
    Ok(Some(out))
}

/// `SectionConfig.String`: a non-empty string member, or `None`. Of repeated names the last one counts.
pub fn string_member(json: Option<&str>, key: &str) -> Result<Option<String>, InvalidConfig> {
    let Some(json) = json else { return Ok(None) };
    let Node::Object(members) = parse(json)? else {
        return Err(InvalidConfig);
    };
    for (name, value) in members.iter().rev() {
        if !names_member(name, key)? {
            continue;
        }
        return match value {
            Node::String(token) => Ok(Some(decode(token)?).filter(|text| !text.is_empty())),
            _ => Ok(None),
        };
    }
    Ok(None)
}

/// `JsonElement.TryGetProperty`'s comparison: it only decodes a name with escapes when the text before the first
/// one already matches and the name is long enough, so only then does a broken escape make the lookup fail.
fn names_member(token: &str, key: &str) -> Result<bool, InvalidConfig> {
    let raw = &token[1..token.len() - 1];
    let Some(escape) = raw.find('\\') else {
        return Ok(raw == key);
    };
    if raw.len() <= key.len()
        || key.len() <= escape
        || key.as_bytes()[..escape] != raw.as_bytes()[..escape]
    {
        return Ok(false);
    }
    Ok(decode(token)? == key)
}

/// `SectionConfig.Single`: a config holding one string member.
pub fn single(key: &str, value: &str) -> String {
    let mut out = String::from("{");
    write_string(&mut out, key);
    out.push(':');
    write_string(&mut out, value);
    out.push('}');
    out
}

/// JSON with its string and number tokens as written.
enum Node<'a> {
    Object(Vec<(&'a str, Node<'a>)>),
    Array(Vec<Node<'a>>),
    String(&'a str),
    /// A number, `true`, `false` or `null`.
    Literal(&'a str),
}

fn parse(json: &str) -> Result<Node<'_>, InvalidConfig> {
    // serde_json checks the syntax without building anything (and without a depth limit), so the reader below only
    // has to split valid text into tokens.
    let valid: &RawValue = serde_json::from_str(json).map_err(|_| InvalidConfig)?;
    let mut reader = Reader {
        text: valid.get(),
        at: 0,
    };
    reader.value(0)
}

struct Reader<'a> {
    text: &'a str,
    at: usize,
}

impl<'a> Reader<'a> {
    fn value(&mut self, depth: usize) -> Result<Node<'a>, InvalidConfig> {
        match self.peek() {
            b'{' => {
                let mut members = Vec::new();
                self.items(depth, b'}', |reader| {
                    reader.peek();
                    let name = reader.string();
                    reader.peek();
                    reader.at += 1; // ':'
                    members.push((name, reader.value(depth + 1)?));
                    Ok(())
                })?;
                Ok(Node::Object(members))
            }
            b'[' => {
                let mut items = Vec::new();
                self.items(depth, b']', |reader| {
                    items.push(reader.value(depth + 1)?);
                    Ok(())
                })?;
                Ok(Node::Array(items))
            }
            b'"' => Ok(Node::String(self.string())),
            _ => {
                let rest = &self.text[self.at..];
                let end = rest
                    .find([',', ']', '}', ' ', '\t', '\r', '\n'])
                    .unwrap_or(rest.len());
                self.at += end;
                Ok(Node::Literal(&rest[..end]))
            }
        }
    }

    /// Reads the comma-separated items of an object or array up to and including `close`.
    fn items(
        &mut self,
        depth: usize,
        close: u8,
        mut item: impl FnMut(&mut Self) -> Result<(), InvalidConfig>,
    ) -> Result<(), InvalidConfig> {
        if depth == MAX_DEPTH {
            return Err(InvalidConfig);
        }
        self.at += 1;
        while self.peek() != close {
            item(self)?;
            if self.peek() == b',' {
                self.at += 1;
            }
        }
        self.at += 1;
        Ok(())
    }

    /// The next byte that isn't white space.
    fn peek(&mut self) -> u8 {
        let bytes = self.text.as_bytes();
        while matches!(bytes[self.at], b' ' | b'\t' | b'\r' | b'\n') {
            self.at += 1;
        }
        bytes[self.at]
    }

    /// The string token at the current position, quotes included.
    fn string(&mut self) -> &'a str {
        let (bytes, start) = (self.text.as_bytes(), self.at);
        self.at += 1;
        while bytes[self.at] != b'"' {
            self.at += if bytes[self.at] == b'\\' { 2 } else { 1 };
        }
        self.at += 1;
        &self.text[start..self.at]
    }
}

/// A string token's text; half a surrogate pair is an error, as it is for `JsonElement.GetString`.
fn decode(token: &str) -> Result<String, InvalidConfig> {
    serde_json::from_str(token).map_err(|_| InvalidConfig)
}

fn write_object(
    out: &mut String,
    members: &[(&str, Node)],
    top_level: bool,
) -> Result<(), InvalidConfig> {
    let mut sorted = members
        .iter()
        .map(|(name, value)| Ok((decode(name)?, value)))
        .collect::<Result<Vec<_>, _>>()?;
    // StringComparer.Ordinal: UTF-16 units, so U+1F600 sorts before U+FF5E. Stable, repeated names keep their order.
    sorted.sort_by(|(a, _), (b, _)| a.encode_utf16().cmp(b.encode_utf16()));
    out.push('{');
    for (index, (name, value)) in sorted.into_iter().enumerate() {
        if index > 0 {
            out.push(',');
        }
        write_string(out, &name);
        out.push(':');
        match library_ids(value).filter(|_| top_level && name == "filter_library_ids") {
            Some(ids) => {
                let ids: Vec<String> = ids.iter().map(i64::to_string).collect();
                out.push('[');
                out.push_str(&ids.join(","));
                out.push(']');
            }
            None => write_value(out, value)?,
        }
    }
    out.push('}');
    Ok(())
}

fn write_value(out: &mut String, value: &Node) -> Result<(), InvalidConfig> {
    match value {
        Node::Object(members) => write_object(out, members, false)?,
        Node::Array(items) => {
            out.push('[');
            for (index, item) in items.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                write_value(out, item)?;
            }
            out.push(']');
        }
        Node::String(token) => write_string(out, &decode(token)?),
        Node::Literal(text) => out.push_str(text),
    }
    Ok(())
}

/// Only an all-integer list is a set (sorted, unique); anything else keeps its order.
fn library_ids(value: &Node) -> Option<Vec<i64>> {
    let Node::Array(items) = value else {
        return None;
    };
    let mut ids = items
        .iter()
        .map(|item| match item {
            Node::Literal(text) => text.parse().ok(),
            _ => None,
        })
        .collect::<Option<Vec<i64>>>()?;
    ids.sort_unstable();
    ids.dedup();
    Some(ids)
}

/// `Utf8JsonWriter` with `JavaScriptEncoder.Default`: only printable ASCII without HTML-sensitive characters stays
/// as it is; the rest is `\uXXXX` in upper case, per UTF-16 unit.
fn write_string(out: &mut String, text: &str) {
    use std::fmt::Write;
    out.push('"');
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\u{8}' => out.push_str("\\b"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\u{c}' => out.push_str("\\f"),
            '\r' => out.push_str("\\r"),
            '"' | '&' | '\'' | '+' | '<' | '>' | '`' => push_escape(out, c as u16),
            ' '..='~' => out.push(c),
            _ => {
                for unit in c.encode_utf16(&mut [0; 2]) {
                    push_escape(out, *unit);
                }
            }
        }
    }
    out.push('"');

    fn push_escape(out: &mut String, unit: u16) {
        // Writing to a String can't fail.
        let _ = write!(out, "\\u{unit:04X}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(json: &str) -> String {
        canonical(Some(json)).unwrap().unwrap()
    }

    #[test]
    fn sorts_keys_by_utf16_and_keeps_repeats() {
        assert_eq!(
            text("{\"\u{ff5e}\":1,\"\u{1f600}\":2,\"b\":3, \"a\" : 4,\"b\":0}"),
            r#"{"a":4,"b":3,"b":0,"\uD83D\uDE00":2,"\uFF5E":1}"#
        );
    }

    #[test]
    fn only_a_top_level_integer_list_is_a_set() {
        assert_eq!(
            text(r#"{"filter_library_ids":[3, 1,3,-0]}"#),
            r#"{"filter_library_ids":[0,1,3]}"#
        );
        for kept in [
            r#"{"filter_library_ids":[3,1.0,3]}"#,
            r#"{"filter_library_ids":[3,"1"]}"#,
            r#"{"filter_library_ids":[9223372036854775808,1]}"#,
            r#"{"a":{"filter_library_ids":[3,1]}}"#,
        ] {
            assert_eq!(text(kept), kept);
        }
    }

    #[test]
    fn numbers_and_escapes_follow_the_dotnet_writer() {
        assert_eq!(
            text(r#"{"n":[-0,1E+5,1.50,1e400],"s":"\/\u0041\"<'\u007f\t"}"#),
            r#"{"n":[-0,1E+5,1.50,1e400],"s":"/A\u0022\u003C\u0027\u007F\t"}"#
        );
        assert_eq!(
            single("k", "a+b`&\0"),
            r#"{"k":"a\u002Bb\u0060\u0026\u0000"}"#
        );
    }

    #[test]
    fn rejects_what_json_document_rejects() {
        let nested = |depth: usize| {
            format!(
                "{{\"a\":{}{}}}",
                "[".repeat(depth - 1),
                "]".repeat(depth - 1)
            )
        };
        assert!(canonical(Some(&nested(64))).is_ok());
        for bad in ["{", "{}x", "{\"a\":1,}", "{\"a\":\"\\ud800\"}", &nested(65)] {
            assert_eq!(canonical(Some(bad)), Err(InvalidConfig), "{bad}");
        }
        for empty in [
            None,
            Some(" \u{a0}"),
            Some("[1]"),
            Some("\"\\ud800\""),
            Some("null"),
        ] {
            assert_eq!(canonical(empty), Ok(None));
        }
    }

    #[test]
    fn looks_up_the_last_non_empty_string() {
        let json = r#"{"k":"a","k":"\u0062","e":"","n":1}"#;
        assert_eq!(string_member(Some(json), "k"), Ok(Some("b".into())));
        for none in ["e", "n", "x"] {
            assert_eq!(string_member(Some(json), none), Ok(None));
        }
        assert_eq!(string_member(None, "k"), Ok(None));
        let broken = r#"{"k":"a","x\ud800":1}"#;
        assert_eq!(string_member(Some(broken), "k"), Ok(Some("a".into())));
        assert_eq!(string_member(Some(broken), "xy"), Err(InvalidConfig));
        assert_eq!(string_member(Some("[]"), "k"), Err(InvalidConfig));
        assert_eq!(string_member(Some(""), "k"), Err(InvalidConfig));
    }

    /// What the app's first version (SectionConfig.cs) made of a text, or that it refused it.
    #[derive(serde::Deserialize)]
    struct Outcome {
        invalid: bool,
        text: Option<String>,
    }

    #[derive(serde::Deserialize)]
    struct Case {
        json: String,
        canonical: Outcome,
        key: String,
        member: Outcome,
    }

    /// Objects at random, some damaged, and texts that are no config.
    #[test]
    fn configs_read_as_the_first_version_read_them() {
        let cases = include_str!("../../tests/fixtures/home-layout-configs.json");
        let cases: Vec<Case> = serde_json::from_str(cases).unwrap();
        assert_eq!(cases.len(), 241);
        for case in cases {
            let json = Some(case.json.as_str());
            let said = |outcome: Outcome| match outcome.invalid {
                true => Err(InvalidConfig),
                false => Ok(outcome.text),
            };
            assert_eq!(canonical(json), said(case.canonical), "{}", case.json);
            let member = string_member(json, &case.key);
            assert_eq!(member, said(case.member), "{}: {}", case.key, case.json);
        }
    }

    /// Utf8JsonWriter leaves only ASCII as it is, without what HTML gives a meaning.
    #[test]
    fn every_character_is_written_as_the_dotnet_writer_does() {
        let short = "\u{8}\t\n\u{c}\r\\";
        for c in '\0'..='\u{ffff}' {
            let written = match short.find(c) {
                Some(at) => format!("\\{}", &"btnfr\\"[at..=at]),
                None if matches!(c, ' '..='~') && !"\"&'+<>`".contains(c) => c.to_string(),
                None => format!("\\u{:04X}", u32::from(c)),
            };
            let expected = format!("{{\"k\":\"{written}\"}}");
            assert_eq!(single("k", &c.to_string()), expected);
        }
        let expected = r#"{"k":"\uDBFF\uDFFF"}"#;
        assert_eq!(single("k", "\u{10ffff}"), expected);
    }
}
