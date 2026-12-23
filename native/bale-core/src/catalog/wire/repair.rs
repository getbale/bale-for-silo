//! Rare values serde_json refuses to read at all, although they are valid JSON to .NET: a string with half a surrogate
//! pair or invalid UTF-8, and a number too large for a double. Each becomes null, so that only its field is lost.

/// `json` with those values replaced by null (a field name by an empty one); `None` when it holds none of them.
pub(super) fn blank_unreadable(json: &[u8]) -> Option<Vec<u8>> {
    let mut output = Vec::with_capacity(json.len());
    let mut changed = false;
    let mut i = 0;
    while i < json.len() {
        let start = i;
        match json[i] {
            b'"' => {
                i = string_end(json, i);
                let token = &json[start..i];
                if serde_json::from_slice::<String>(token).is_ok() {
                    output.extend_from_slice(token);
                    continue;
                }
                changed = true;
                let next = json[i..].iter().find(|b| !b.is_ascii_whitespace());
                output.extend_from_slice(if next == Some(&b':') {
                    b"\"\""
                } else {
                    b"null"
                });
            }
            b'-' | b'0'..=b'9' => {
                while i < json.len()
                    && matches!(json[i], b'0'..=b'9' | b'+' | b'-' | b'.' | b'e' | b'E')
                {
                    i += 1;
                }
                let token = &json[start..i];
                let number = std::str::from_utf8(token).ok().and_then(|t| t.parse().ok());
                if number.is_some_and(f64::is_infinite) {
                    changed = true;
                    output.extend_from_slice(b"null");
                } else {
                    output.extend_from_slice(token);
                }
            }
            byte => {
                output.push(byte);
                i += 1;
            }
        }
    }
    changed.then_some(output)
}

/// The index after the string token that starts at `start`.
fn string_end(json: &[u8], start: usize) -> usize {
    let mut i = start + 1;
    while i < json.len() {
        match json[i] {
            b'"' => return i + 1,
            b'\\' => i += 2,
            _ => i += 1,
        }
    }
    json.len()
}
