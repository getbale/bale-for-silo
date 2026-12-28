//! The colours of a picture's format in Media Foundation's terms: its number for each, and what that means.

use bale_core::dotnet::parse_long;

use super::media_type::{Format, Value};

const YUV_MATRIX: &str = "3e23d450-2c75-4d25-a00e-b91670d12327";
const TRANSFER_FUNCTION: &str = "5fb0fce9-be5c-4935-a811-ec838f8eed93";
const VIDEO_PRIMARIES: &str = "dbfbe4d7-0740-4ee0-8192-850ab0e21935";
const NOMINAL_RANGE: &str = "c21b8ee5-b956-4071-8daf-325edf5cab11";
const MAX_LUMINANCE: &str = "50253128-c110-4de4-98ae-46a324fae6da";
const MAX_FRAME_AVERAGE_LUMINANCE: &str = "58d4bf57-6f52-4733-a195-a9e29ecf9e27";
const MIN_MASTERING_LUMINANCE: &str = "839a4460-4e7e-4b4f-ae79-cc08905c7b27";
const MAX_MASTERING_LUMINANCE: &str = "d6c6b997-272f-4ca1-8d00-8042111a0ff6";
const CUSTOM_VIDEO_PRIMARIES: &str = "47537213-8cfb-4722-aa34-fbc9e24d77b8";

/// `MFVideoTransferMatrix`. A number without a name stands alone.
const MATRICES: &[(u32, &str)] = &[
    (0, "unknown"),
    (1, "BT709"),
    (2, "BT601"),
    (3, "SMPTE240M"),
    (4, "BT2020_10"),
    (5, "BT2020_12"),
];

/// `MFVideoTransferFunction`
const TRANSFERS: &[(u32, &str)] = &[
    (0, "unknown"),
    (1, "linear"),
    (4, "gamma2.2"),
    (5, "709"),
    (6, "240M"),
    (7, "sRGB"),
    (8, "gamma2.8"),
    (12, "2020_const"),
    (13, "2020"),
    (15, "2084/PQ"),
    (16, "HLG"),
];

/// `MFVideoPrimaries`
const PRIMARIES: &[(u32, &str)] = &[
    (0, "unknown"),
    (1, "reserved"),
    (2, "BT709"),
    (3, "BT470M"),
    (4, "BT470BG"),
    (5, "SMPTE170M"),
    (6, "SMPTE240M"),
    (7, "EBU3213"),
    (8, "SMPTE_C"),
    (9, "BT2020"),
    (10, "XYZ"),
    (11, "DCI_P3"),
];

/// `MFNominalRange`
const RANGES: &[(u32, &str)] = &[(0, "unknown"), (1, "full"), (2, "limited"), (3, "48-208")];

pub fn describe(format: &Format) -> String {
    let value = |key, names| number(format.property(key), names);
    let light = |key| number(format.property(key), &[]);
    format!(
        "matrix={} transfer={} primaries={} range={} maxCLL={} maxFALL={} minMasteringLuminance={} maxMasteringLuminance={} \
         customPrimaries={}",
        value(YUV_MATRIX, MATRICES),
        value(TRANSFER_FUNCTION, TRANSFERS),
        value(VIDEO_PRIMARIES, PRIMARIES),
        value(NOMINAL_RANGE, RANGES),
        light(MAX_LUMINANCE),
        light(MAX_FRAME_AVERAGE_LUMINANCE),
        light(MIN_MASTERING_LUMINANCE),
        light(MAX_MASTERING_LUMINANCE),
        custom_primaries(format.property(CUSTOM_VIDEO_PRIMARIES))
    )
}

/// What isn't a number is a question mark: a file's own words never go into the log.
fn number(value: Option<&Value>, names: &[(u32, &str)]) -> String {
    let Some(value) = value else {
        return "unset".to_owned();
    };
    let Some(number) = whole(value) else {
        return "?".to_owned();
    };
    match names.iter().find(|(known, _)| *known == number) {
        Some((_, name)) => format!("{number}({name})"),
        None => number.to_string(),
    }
}

fn whole(value: &Value) -> Option<u32> {
    match value {
        Value::Uint32(number) => Some(*number),
        Value::Uint64(number) => u32::try_from(*number).ok(),
        Value::Other(number) => u32::try_from(*number).ok(),
        Value::Double(number) => {
            let rounded = number.round_ties_even();
            let is_in_range = (0.0..=f64::from(u32::MAX)).contains(&rounded);
            is_in_range.then_some(rounded as u32)
        }
        Value::Text(text) => parse_long(text).and_then(|number| u32::try_from(number).ok()),
        Value::Guid(_) | Value::Blob(_) => None,
    }
}

/// Eight numbers: x and y of red, green, blue and white.
fn custom_primaries(value: Option<&Value>) -> String {
    let Some(value) = value else {
        return "unset".to_owned();
    };
    let Value::Blob(bytes) = value else {
        return "present".to_owned();
    };
    if bytes.len() != 32 {
        return "present".to_owned();
    }
    let (numbers, _) = bytes.as_chunks::<4>();
    let numbers: Vec<_> = (numbers.iter())
        .map(|bytes| f32::from_le_bytes(*bytes).to_string())
        .collect();
    format!("[{}]", numbers.join(","))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn format(properties: &[(&str, Value)]) -> Format {
        let own = |(key, value): &(&str, Value)| ((*key).to_owned(), value.clone());
        Format {
            properties: properties.iter().map(own).collect(),
            ..Format::default()
        }
    }

    #[test]
    fn what_is_not_there_is_unset() {
        assert_eq!(
            describe(&Format::default()),
            "matrix=unset transfer=unset primaries=unset range=unset maxCLL=unset maxFALL=unset minMasteringLuminance=unset \
             maxMasteringLuminance=unset customPrimaries=unset"
        );
    }

    #[test]
    fn a_hdr10_format_has_names_and_numbers() {
        let primaries = [0.68_f32, 0.32, 0.265, 0.69, 0.15, 0.06, 0.3127, 0.329];
        let primaries = primaries.iter().flat_map(|value| value.to_le_bytes());
        let format = format(&[
            (YUV_MATRIX, Value::Uint32(4)),
            (TRANSFER_FUNCTION, Value::Uint32(15)),
            (VIDEO_PRIMARIES, Value::Uint32(9)),
            (NOMINAL_RANGE, Value::Uint32(2)),
            (MAX_LUMINANCE, Value::Uint32(1000)),
            (MAX_FRAME_AVERAGE_LUMINANCE, Value::Uint32(400)),
            (MIN_MASTERING_LUMINANCE, Value::Uint32(50)),
            (MAX_MASTERING_LUMINANCE, Value::Uint32(1000)),
            (CUSTOM_VIDEO_PRIMARIES, Value::Blob(primaries.collect())),
        ]);
        assert_eq!(
            describe(&format),
            "matrix=4(BT2020_10) transfer=15(2084/PQ) primaries=9(BT2020) range=2(limited) maxCLL=1000 maxFALL=400 \
             minMasteringLuminance=50 maxMasteringLuminance=1000 \
             customPrimaries=[0.68,0.32,0.265,0.69,0.15,0.06,0.3127,0.329]"
        );
    }

    #[test]
    fn primaries_of_another_size_are_only_present() {
        for size in [0, 31, 33] {
            let format = format(&[(CUSTOM_VIDEO_PRIMARIES, Value::Blob(vec![0; size]))]);
            assert!(describe(&format).ends_with(" customPrimaries=present"));
        }
    }

    #[test]
    fn a_files_own_words_are_never_repeated() {
        let words = || Value::Text("private-metadata".to_owned());
        let format = format(&[
            (YUV_MATRIX, Value::Uint32(123)),
            (TRANSFER_FUNCTION, words()),
            (VIDEO_PRIMARIES, Value::Double(8.6)),
            (NOMINAL_RANGE, Value::Uint64(1 << 32)),
            (MAX_LUMINANCE, Value::Other(-1)),
            (MAX_FRAME_AVERAGE_LUMINANCE, Value::Uint32(0)),
            (MIN_MASTERING_LUMINANCE, Value::Text(" 7 ".to_owned())),
            (MAX_MASTERING_LUMINANCE, Value::Guid("0".to_owned())),
            (CUSTOM_VIDEO_PRIMARIES, words()),
        ]);
        assert_eq!(
            describe(&format),
            "matrix=123 transfer=? primaries=9(BT2020) range=? maxCLL=? maxFALL=0 minMasteringLuminance=7 \
             maxMasteringLuminance=? customPrimaries=present"
        );
    }
}
