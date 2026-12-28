//! The name this device gives itself to a server.

/// The most that Silo's official TV app sends too, well inside the server's limits. One cut keeps every place showing the same
/// name.
const MAX_UTF8_BYTES: usize = 63;

/// The name the owner gave the device, else the hardware's, else "Xbox", so that the sign-in's approval page, the account's
/// device list and the TV's own screen agree.
pub fn device_name(own: &str, hardware: Option<&str>) -> String {
    fitted(own)
        .or_else(|| fitted(hardware?))
        .unwrap_or("Xbox")
        .to_owned()
}

/// The name without the blanks around it, cut to [`MAX_UTF8_BYTES`] without splitting a character. None: nothing is left.
fn fitted(name: &str) -> Option<&str> {
    let name = name.trim();
    let end = name.floor_char_boundary(MAX_UTF8_BYTES);
    Some(name[..end].trim_end()).filter(|name| !name.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_trimmed_and_cut_without_splitting_a_character() {
        assert_eq!(fitted("  Living Room TV "), Some("Living Room TV"));
        assert_eq!(fitted("\u{3000}\u{1F600} a "), Some("\u{1F600} a"));
        // As silo-android's TvDeviceNameTest.kt has them.
        for (count, unit, left) in [(129, "a", 63), (84, "\u{96FB}", 21), (40, "\u{1F4FA}", 15)] {
            assert_eq!(fitted(&unit.repeat(count)), Some(&*unit.repeat(left)));
        }
        // 62 bytes, then a character of two; and 62 bytes, a space at the cut.
        let long = "a".repeat(62);
        assert_eq!(fitted(&format!("{long}\u{e9}b")), Some(&*long));
        assert_eq!(fitted(&format!("{long} b")), Some(&*long));
        assert_eq!(fitted(" "), None);
        assert_eq!(fitted(""), None);
    }

    #[test]
    fn the_hardware_names_a_device_without_a_name() {
        assert_eq!(device_name(" Den ", Some("Xbox Series X")), "Den");
        assert_eq!(device_name("  ", Some("Xbox Series X")), "Xbox Series X");
        assert_eq!(device_name("", Some("")), "Xbox");
        assert_eq!(device_name("", None), "Xbox");
    }

    /// What `string.Trim` takes away, which decided the name before: a server keeps the device under it.
    #[test]
    fn every_character_is_kept_or_trimmed_as_dotnet_did() {
        let blank = |c: char| {
            matches!(c, '\u{9}'..='\u{D}' | ' ' | '\u{85}' | '\u{A0}' | '\u{1680}' | '\u{2000}'..='\u{200A}'
                | '\u{2028}' | '\u{2029}' | '\u{202F}' | '\u{205F}' | '\u{3000}')
        };
        for c in '\0'..=char::MAX {
            let name = format!("{c}a{c}");
            let expected = if blank(c) { "a" } else { &name };
            assert_eq!(fitted(&name), Some(expected), "{:04X}", c as u32);
        }
    }
}
