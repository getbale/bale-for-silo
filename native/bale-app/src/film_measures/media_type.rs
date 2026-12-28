//! The picture's format as the film's item names it (track) and as its source describes it with the first sample (mss), in words for
//! the statistics and the log.

use super::{media_attributes, video_colour};

/// A format with every property it has, by the GUIDs of Media Foundation's.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Format {
    pub subtype: String,
    pub width: u32,
    pub height: u32,
    pub properties: Vec<(String, Value)>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Uint32(u32),
    Uint64(u64),
    Double(f64),
    /// In small letters, without braces.
    Guid(String),
    Blob(Vec<u8>),
    Text(String),
    /// Of another type, by Windows' number for it.
    Other(i32),
}

impl Format {
    pub fn property(&self, key: &str) -> Option<&Value> {
        let found = self.properties.iter().find(|(name, _)| name == key);
        found.map(|(_, value)| value)
    }
}

/// Who decodes the picture.
#[derive(Clone, Copy, Debug, Default)]
pub struct Decoding<'a> {
    /// What FFmpegInteropX was set to.
    pub mode: Option<&'a str>,
    /// Its numbers for the decoder that runs, and for whether the console has one.
    pub engine: Option<i32>,
    pub hardware: Option<i32>,
    /// A decoder may have been given up since the film opened. Before, that isn't known.
    pub has_started: bool,
}

const SOFTWARE: i32 = 1;

impl Decoding<'_> {
    fn words(&self) -> String {
        // The system's decoder gets compressed samples, FFmpeg's give pictures. The one that runs counts, not the mode.
        let engine = match self.engine {
            Some(0) => " decoder=system compressed=yes",
            Some(SOFTWARE) => " decoder=ffmpeg-software compressed=no",
            Some(2) => " decoder=ffmpeg-d3d11 compressed=no",
            _ => " decoder=unknown compressed=unknown",
        };
        let hardware = match self.hardware {
            Some(0) => "Unknown".to_owned(),
            Some(1) => "Available".to_owned(),
            Some(2) => "NotAvailable".to_owned(),
            Some(other) => other.to_string(),
            None => "unknown".to_owned(),
        };
        let mode = self.mode.unwrap_or_default();
        let status = if self.has_started {
            "observed"
        } else {
            "pending"
        };
        // The hardware can stay available after its decoder was given up.
        let fell_back = self.has_started && mode == "Automatic" && self.engine == Some(SOFTWARE);
        let fallback = if fell_back { " fallback=software" } else { "" };
        format!(
            " decoderMode={mode}{engine} hardwareStatus={hardware} decoderStatus={status}{fallback}"
        )
    }
}

/// Of one film.
#[derive(Debug)]
pub struct MediaType {
    /// `ffmpeg`, or whose reader plays the film.
    route: &'static str,
    pub track: Option<String>,
    pub sample: Option<String>,
}

impl MediaType {
    pub fn new(route: &'static str) -> Self {
        Self {
            route,
            track: None,
            sample: None,
        }
    }

    /// The film has opened: its track is known, and doesn't change.
    pub fn opened(&mut self, track: Option<&Format>, log: &mut dyn FnMut(&str)) {
        let route = self.route;
        let track = track.map_or_else(
            || format!("route={route} source=track unavailable (no selected video track)"),
            |track| describe(route, "track", track),
        );
        log(&format!("player: video media type {track}"));
        self.track = Some(track);
    }

    /// The format of the film's samples, whenever the statistics are read.
    pub fn refresh(&mut self, format: &Format, decoding: &Decoding<'_>, log: &mut dyn FnMut(&str)) {
        let sample = describe("ffmpeg", "mss", format) + &decoding.words();
        if self.sample.as_ref() != Some(&sample) {
            log(&format!("player: video media type {sample}"));
        }
        if self.sample.is_none() {
            // Everything that the system's decoder is handed.
            log(&format!(
                "player: video media type attrs route=ffmpeg source=mss {}",
                media_attributes::describe(format)
            ));
        }
        self.sample = Some(sample);
    }
}

fn describe(route: &str, source: &str, format: &Format) -> String {
    format!(
        "route={route} source={source} subtype={} width={} height={} {}",
        subtype(&format.subtype),
        format.width,
        format.height,
        video_colour::describe(format)
    )
}

/// A short name or a GUID. Anything else may be a file's own words, which are never repeated.
fn subtype(text: &str) -> String {
    if text.is_empty() {
        return "unset".to_owned();
    }
    if let Some(guid) = guid(text) {
        return match guid.as_str() {
            "30313050-0000-0010-8000-00aa00389b71" => "P010".to_owned(),
            "3231564e-0000-0010-8000-00aa00389b71" => "NV12".to_owned(),
            _ => guid,
        };
    }
    let is_name = |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '-');
    if text.len() <= 80 && text.chars().all(is_name) {
        text.to_owned()
    } else {
        "unknown".to_owned()
    }
}

/// In small letters and without braces, if it is one: with braces, or without, or only its 32 digits.
fn guid(text: &str) -> Option<String> {
    let text = text.trim();
    let between = |open, close| text.strip_prefix(open)?.strip_suffix(close);
    let wrapped = between('{', '}').or_else(|| between('(', ')'));
    let is_wrapped = wrapped.is_some();
    let inner = wrapped.unwrap_or(text).to_ascii_lowercase();
    let is_hex = |part: &str| part.bytes().all(|byte| byte.is_ascii_hexdigit());
    if inner.len() == 32 && !is_wrapped && is_hex(&inner) {
        let parts = [
            &inner[..8],
            &inner[8..12],
            &inner[12..16],
            &inner[16..20],
            &inner[20..],
        ];
        return Some(parts.join("-"));
    }
    let parts: Vec<&str> = inner.split('-').collect();
    let lengths: Vec<usize> = parts.iter().map(|part| part.len()).collect();
    (lengths == [8, 4, 4, 4, 12] && parts.iter().all(|part| is_hex(part))).then_some(inner)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn format(subtype: &str) -> Format {
        Format {
            subtype: subtype.to_owned(),
            width: 3840,
            height: 2160,
            properties: Vec::new(),
        }
    }

    fn by(engine: i32, mode: &str, has_started: bool) -> Decoding<'_> {
        Decoding {
            mode: Some(mode),
            engine: Some(engine),
            hardware: Some(1),
            has_started,
        }
    }

    /// The row, and what the log got with it.
    fn refresh(media: &mut MediaType, subtype: &str, by: &Decoding<'_>) -> (String, Vec<String>) {
        let mut lines = Vec::new();
        media.refresh(&format(subtype), by, &mut |line| {
            lines.push(line.to_owned());
        });
        (media.sample.clone().unwrap(), lines)
    }

    #[test]
    fn the_row_follows_the_decoder_that_runs() {
        const P010: &str = "{30313050-0000-0010-8000-00aa00389b71}";
        let mut media = MediaType::new("ffmpeg");
        let (sample, lines) = refresh(&mut media, "NV12", &by(2, "Automatic", false));
        let colour = video_colour::describe(&Format::default());
        assert_eq!(
            sample,
            format!(
                "route=ffmpeg source=mss subtype=NV12 width=3840 height=2160 {colour} decoderMode=Automatic \
                 decoder=ffmpeg-d3d11 compressed=no hardwareStatus=Available decoderStatus=pending"
            )
        );
        let attributes = "player: video media type attrs route=ffmpeg source=mss attrs(0) ";
        assert_eq!(
            lines,
            [
                format!("player: video media type {sample}"),
                attributes.to_owned()
            ]
        );
        // The first picture with 10 bits changes the format.
        let (sample, lines) = refresh(&mut media, P010, &by(2, "Automatic", true));
        assert!(sample.contains("subtype=P010 width=3840 height=2160"));
        assert!(sample.ends_with(" decoderStatus=observed"), "{sample}");
        assert_eq!(lines, [format!("player: video media type {sample}")]);
        let (_, lines) = refresh(&mut media, P010, &by(2, "Automatic", true));
        assert_eq!(lines, [""; 0]);
        let (sample, _) = refresh(&mut media, P010, &by(1, "Automatic", true));
        let ends = " decoder=ffmpeg-software compressed=no hardwareStatus=Available decoderStatus=observed fallback=software";
        assert!(sample.ends_with(ends), "{sample}");
        // Chosen, not fallen back to.
        let chosen = by(1, "ForceFFmpegSoftwareDecoder", true);
        assert!(!refresh(&mut media, P010, &chosen).0.contains("fallback"));
    }

    #[test]
    fn the_systems_decoder_takes_compressed_samples() {
        let mut media = MediaType::new("ffmpeg");
        let (sample, _) = refresh(&mut media, "HEVC", &by(0, "ForceSystemDecoder", true));
        assert!(sample.contains("subtype=HEVC "));
        assert!(sample.contains(" decoder=system compressed=yes "));
        assert!(!sample.contains("fallback=software"));
        let nobody = Decoding::default().words();
        assert_eq!(
            nobody,
            " decoderMode= decoder=unknown compressed=unknown hardwareStatus=unknown decoderStatus=pending"
        );
    }

    #[test]
    fn the_track_is_named_once_the_film_has_opened() {
        let (mut media, mut lines) = (MediaType::new("hls"), Vec::new());
        media.opened(None, &mut |line| lines.push(line.to_owned()));
        let none = "route=hls source=track unavailable (no selected video track)";
        assert_eq!(media.track.as_deref(), Some(none));
        assert_eq!(lines, [format!("player: video media type {none}")]);
        media.opened(Some(&format("H264")), &mut |_| {});
        let track = media.track.unwrap();
        let begins = "route=hls source=track subtype=H264 width=3840 height=2160 matrix=unset";
        assert!(track.starts_with(begins), "{track}");
    }

    #[test]
    fn a_subtype_is_a_name_or_a_guid() {
        for (text, expected) in [
            ("P010", "P010"),
            ("{30313050-0000-0010-8000-00aa00389b71}", "P010"),
            ("NV12", "NV12"),
            ("3231564e-0000-0010-8000-00aa00389b71", "NV12"),
            ("(3231564E-0000-0010-8000-00AA00389B71)", "NV12"),
            (
                "{43564548-0000-0010-8000-00AA00389B71}",
                "43564548-0000-0010-8000-00aa00389b71",
            ),
            (
                "4356454800000010800000aa00389b71",
                "43564548-0000-0010-8000-00aa00389b71",
            ),
            ("", "unset"),
            ("private diagnostic: suppressed", "unknown"),
        ] {
            assert_eq!(subtype(text), expected, "{text}");
        }
        assert_eq!(subtype(&"a".repeat(81)), "unknown");
    }
}
