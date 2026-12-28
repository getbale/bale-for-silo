//! A track as the media engine names it.

use crate::dotnet::is_blank;

/// In the engine's own order, which isn't the catalog's.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EngineTrack {
    /// Its number for the engine.
    pub index: u32,
    pub is_selected: bool,
    pub language: Option<String>,
    pub codec: Option<String>,
    pub channels: Option<i64>,
    pub name: Option<String>,
}

/// `MFMediaType_Audio`'s family: a wave format's tag is the first four bytes.
const WAVE_FORMATS: [u8; 12] = [0, 0, 0x10, 0, 0x80, 0, 0, 0xAA, 0, 0x38, 0x9B, 0x71];
const DOLBY_AC3: &str = "e06d802c-db46-11cf-b4d1-00805f6cbbea";
const DOLBY_DIGITAL_PLUS: &str = "a7fb87af-2d02-42fb-a4d4-05cd93843bdd";
const DTS_HD: &str = "a2e58eb7-0fa9-48bb-a40c-fa0e156d0645";

impl EngineTrack {
    /// The language's tag. The wrapper has a name for people there.
    pub(super) fn language_tag(&self) -> Option<&String> {
        self.language
            .as_ref()
            .filter(|tag| !is_blank(Some(tag.as_str())))
    }

    /// The codec's name of a media subtype, as catalogs write it, or else the subtype itself.
    pub fn codec_of(subtype: [u8; 16]) -> Option<String> {
        if subtype == [0; 16] {
            return None;
        }
        let (head, tail) = subtype.split_at(4);
        if tail == WAVE_FORMATS {
            let tag = head
                .iter()
                .rev()
                .fold(0_u32, |tag, byte| tag << 8 | u32::from(*byte));
            return Some(wave_format(tag));
        }
        let written = written(subtype);
        Some(match written.as_str() {
            DOLBY_AC3 => "ac3".to_owned(),
            DOLBY_DIGITAL_PLUS => "eac3".to_owned(),
            DTS_HD => "dts".to_owned(),
            _ => format!("{{{written}}}"),
        })
    }
}

fn wave_format(tag: u32) -> String {
    let name = match tag {
        0x1610 | 0x1600 | 0xFF => "aac",
        0x55 | 0x50 => "mp3",
        0x92 | 0x2000 => "ac3",
        0x8 | 0x2001 => "dts",
        0x1 | 0x3 => "pcm",
        0xF1AC => "flac",
        0x704F => "opus",
        0x6C61 => "alac",
        _ => return format!("0x{tag:04X}"),
    };
    name.to_owned()
}

/// The first three groups of a GUID are numbers with their lowest byte first.
fn written(guid: [u8; 16]) -> String {
    const ORDER: [usize; 16] = [3, 2, 1, 0, 5, 4, 7, 6, 8, 9, 10, 11, 12, 13, 14, 15];
    let mut text = String::with_capacity(36);
    for (place, byte) in ORDER.iter().enumerate() {
        if matches!(place, 4 | 6 | 8 | 10) {
            text.push('-');
        }
        text.push_str(&format!("{:02x}", guid[*byte]));
    }
    text
}
