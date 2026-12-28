//! `DeviceNaming`: the name this device gives itself to a server (slice 27 of `docs/rust-port.md`).

use serde::Serialize;

/// `TvDeviceName.MAX_UTF8_BYTES`, as `DeviceNaming.MaxUtf8Bytes`.
const MAX_UTF8_BYTES: usize = 63;

/// Which name was picked and the part of it to show, in UTF-16 units.
#[derive(Debug, PartialEq, Serialize)]
pub struct FittedName {
    pub index: usize,
    pub start: usize,
    pub length: usize,
}

/// The first name with anything left once trimmed and cut to [`MAX_UTF8_BYTES`] without splitting a character. A lone
/// surrogate arrives as U+FFFD, which has the length .NET counts for one: one UTF-16 unit, three UTF-8 bytes.
pub fn first_fitted(names: &[Option<String>]) -> Option<FittedName> {
    names.iter().enumerate().find_map(|(index, name)| {
        let name = name.as_deref()?;
        let trimmed = name.trim();
        let end = trimmed
            .char_indices()
            .map(|(at, c)| at + c.len_utf8())
            .take_while(|&end| end <= MAX_UTF8_BYTES)
            .last()
            .unwrap_or(0);
        let fitted = trimmed[..end].trim_end();
        let before = &name[..name.len() - name.trim_start().len()];
        (!fitted.is_empty()).then(|| FittedName {
            index,
            start: utf16_length(before),
            length: utf16_length(fitted),
        })
    })
}

/// The name the owner gave the device, else the hardware's, else "Xbox", so that the sign-in's approval page, the account's
/// device list and the TV's own screen agree.
pub fn device_name(own: &str, hardware: Option<&str>) -> String {
    let names = [Some(own.to_owned()), hardware.map(str::to_owned)];
    let Some(FittedName {
        index,
        start,
        length,
    }) = first_fitted(&names)
    else {
        return "Xbox".to_owned();
    };
    let name = names[index].as_deref().unwrap_or_default();
    let units: Vec<_> = name.encode_utf16().skip(start).take(length).collect();
    String::from_utf16_lossy(&units)
}

fn utf16_length(text: &str) -> usize {
    text.encode_utf16().count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cut_never_splits_a_character_and_blank_names_are_passed_over() {
        let fitted = |names: &[&str]| {
            let names: Vec<_> = names.iter().map(|name| Some((*name).to_owned())).collect();
            first_fitted(&names).map(|name| (name.index, name.start, name.length))
        };
        assert_eq!(fitted(&["\u{3000}😀 a "]), Some((0, 1, 4)));
        assert_eq!(fitted(&["  ", " Den "]), Some((1, 1, 3)));
        // 62 bytes, then a character of two; and 62 bytes, a space at the cut.
        assert_eq!(fitted(&[&("a".repeat(62) + "éb")]), Some((0, 0, 62)));
        assert_eq!(fitted(&[&("a".repeat(62) + " b")]), Some((0, 0, 62)));
        assert_eq!(fitted(&["", " "]), None);
        assert_eq!(first_fitted(&[None]), None);
    }
}
