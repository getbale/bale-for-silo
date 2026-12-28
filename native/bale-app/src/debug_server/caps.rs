//! `caps`: the display and its modes, the sound output, and which console this is with the memory it gives. With `only` one section,
//! and whatever that is, the sound that Bale decodes.

use std::fmt::Write as _;

use bale_core::display::DisplayHdr;
use bale_core::evidence;

use super::Around;
use super::answer::Answer;
use super::memory::XboxMemory;
use super::request::Query;

/// What Windows says of the console. Err: an HRESULT.
pub trait Abilities {
    /// Read on the window's thread.
    fn display(&self) -> Result<Display, Answer>;
    /// "Xbox Series X".
    fn device_form(&self) -> Option<String>;
    /// Whether films are decoded in software.
    fn decodes_in_software(&self) -> bool;
    fn model(&self) -> Result<Model, NoModel>;
    /// Windows' version, "10.0.26100.1".
    fn system_version(&self) -> Result<String, i32>;
    /// In bytes: what the app uses, what it may, and what it may expect to.
    fn app_memory(&self) -> [Result<u64, i32>; 3];
    fn xbox_memory(&self) -> Result<XboxMemory, i32>;
    /// The name of the default output. None: there is none.
    fn sound_output(&self) -> Result<Option<String>, i32>;
    /// The default format in which Windows mixes.
    fn sound_mix(&self) -> Result<Mix, i32>;
}

/// Each part can fail alone. None: this view has no such thing.
#[derive(Clone, Debug)]
pub struct Display {
    pub claims: DisplayHdr,
    pub hdmi: Result<Option<Hdmi>, i32>,
    pub colour: Result<Option<Colour>, i32>,
}

#[derive(Clone, Debug)]
pub struct Hdmi {
    pub current: Option<Mode>,
    pub supported: Vec<Mode>,
}

#[derive(Clone, Debug)]
pub struct Mode {
    pub size: (u32, u32),
    pub refresh_rate: f64,
    pub bits_per_pixel: u16,
    /// As Windows numbers `HdmiDisplayColorSpace` and `HdmiDisplayPixelEncoding`.
    pub colour_space: i32,
    pub pixel_encoding: i32,
    pub has_pq: bool,
    pub has_metadata: bool,
    /// None: this Windows doesn't say.
    pub has_dolby_vision: Option<bool>,
}

#[derive(Clone, Debug)]
pub struct Colour {
    /// As Windows numbers `AdvancedColorKind`.
    pub kind: i32,
    pub is_hdr_available: bool,
    pub is_wide_available: bool,
    pub sdr_white: f32,
    pub darkest: f32,
    pub brightest: f32,
    pub brightest_frame: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct Model {
    pub vendor: u32,
    pub device: u32,
}

/// Why the model isn't known.
#[derive(Clone, Copy, Debug)]
pub enum NoModel {
    Library,
    Function,
    Refused(i32),
}

#[derive(Clone, Debug)]
pub enum Mix {
    /// As Windows numbers `AudioGraphCreationStatus`.
    Refused(i32),
    Format {
        channels: u32,
        rate: u32,
        bits: u32,
        subtype: String,
    },
}

pub fn answer(query: &Query, around: &impl Around) -> Answer {
    let only = query.get("only").unwrap_or_default();
    // Each has its line in the log first: something of Windows' may end the program without an error.
    let has = |section: &str| {
        let is_asked = only.is_empty() || only.eq_ignore_ascii_case(section);
        if is_asked {
            around.log(&format!("Debug caps: {section}"));
        }
        is_asked
    };
    let console = around.media().abilities();
    let mut text = String::new();
    if has("display") {
        match console.display() {
            Ok(display) => text += &describe_display(&display),
            Err(refused) => return refused,
        }
    }
    if has("platform") {
        text += &describe_platform(console);
    }
    text += "Audio:\n";
    if has("device") {
        text += &match console.sound_output() {
            Ok(Some(name)) => format!("  Default render: {}\n", quoted(&name)),
            Ok(None) => "  Default render: none\n".to_owned(),
            Err(code) => format!("  Default render: error: 0x{code:08X}\n"),
        };
    }
    if has("graph") {
        text += &describe_mix(console.sound_mix());
    }
    // Auto's audio track and the player's claims go by it (native/bale-core/src/title_choice/auto_audio.rs).
    let decodes = evidence::baseline().audio_decode_codecs().join(", ");
    _ = writeln!(text, "  Bale decodes: {decodes}; passthrough=unclaimed");
    text += "  Graph mix does not prove encoded passthrough or output-channel limits.\n";
    around.log("Debug caps: done");
    Answer::ok(text)
}

fn describe_display(display: &Display) -> String {
    let (hdr, evidence) = (&display.claims.hdr, display.claims.evidence);
    let mut text = format!(
        "Display:\n  Bale HDR: Hdr10={} Hdr10Plus={} Hlg={} DolbyVisionProfiles={} hdr_evidence={evidence}\n",
        is(hdr.hdr10),
        is(hdr.hdr10_plus),
        is(hdr.hlg),
        hdr.dolby_vision_profiles.len()
    );
    match &display.hdmi {
        Ok(Some(hdmi)) => {
            let current = hdmi.current.as_ref();
            let current = current.map_or_else(|| "none".to_owned(), describe_mode);
            let mut modes = Vec::new();
            for mode in hdmi.supported.iter().map(describe_mode) {
                if !modes.contains(&mode) {
                    modes.push(mode);
                }
            }
            _ = writeln!(text, "  HDMI current: {current}");
            _ = writeln!(text, "  HDMI supported: {} distinct modes", modes.len());
            for mode in modes {
                _ = writeln!(text, "    {mode}");
            }
        }
        Ok(None) => text += "  HDMI: unavailable for this view\n",
        Err(code) => _ = writeln!(text, "  HDMI: error: 0x{code:08X}"),
    }
    match &display.colour {
        Ok(Some(colour)) => {
            let kinds = ["StandardDynamicRange", "WideColorGamut", "HighDynamicRange"];
            _ = writeln!(
                text,
                "  Advanced color: current={} HDR={} WideColorGamut={} SdrWhiteLevelInNits={} MinLuminanceInNits={} \
                 MaxLuminanceInNits={} MaxAverageFullFrameLuminanceInNits={}",
                named(&kinds, colour.kind),
                is(colour.is_hdr_available),
                is(colour.is_wide_available),
                nits(colour.sdr_white),
                nits(colour.darkest),
                nits(colour.brightest),
                nits(colour.brightest_frame)
            );
        }
        Ok(None) => text += "  Advanced color: unavailable for this view\n",
        Err(code) => _ = writeln!(text, "  Advanced color: error: 0x{code:08X}"),
    }
    text
}

fn describe_mode(mode: &Mode) -> String {
    let spaces = ["RgbLimited", "RgbFull", "BT2020", "BT709"];
    let encodings = ["Rgb444", "Ycc444", "Ycc422", "Ycc420"];
    format!(
        "{}x{} @{}Hz BitsPerPixel={} ColorSpace={} PixelEncoding={} IsSmpte2084Supported={} Is2086MetadataSupported={} \
         IsDolbyVisionLowLatencySupported={}",
        mode.size.0,
        mode.size.1,
        thousandths(mode.refresh_rate),
        mode.bits_per_pixel,
        named(&spaces, mode.colour_space),
        named(&encodings, mode.pixel_encoding),
        is(mode.has_pq),
        is(mode.has_metadata),
        mode.has_dolby_vision.map_or("unavailable", is)
    )
}

fn describe_platform(console: &dyn Abilities) -> String {
    let form = console.device_form();
    let mut text = format!(
        "Platform:\n  DeviceForm={} SoftwareVideo={}\n",
        form.as_deref().unwrap_or("unavailable"),
        if console.decodes_in_software() {
            "yes"
        } else {
            "no"
        }
    );
    _ = match console.model() {
        Ok(Model { vendor, device }) => {
            let name = match device {
                0x1D27_FABB => "Xbox Series S",
                0x2F7A_3DFF => "Xbox Series X",
                _ => "other",
            };
            writeln!(
                text,
                "  Console model: VendorId=0x{vendor:08X} DeviceId=0x{device:08X} ({name})"
            )
        }
        Err(NoModel::Library) => writeln!(
            text,
            "  GetGamingDeviceModelInformation: error (api-ms-win-gaming-deviceinformation-l1-1-0.dll missing)"
        ),
        Err(NoModel::Function) => {
            writeln!(
                text,
                "  GetGamingDeviceModelInformation: error (export missing)"
            )
        }
        Err(NoModel::Refused(code)) => writeln!(text, "  Console model: error: 0x{code:08X}"),
    };
    let version = console.system_version().unwrap_or_else(unavailable);
    let mib = |bytes: Result<u64, i32>| match bytes {
        Ok(bytes) => format!("{} MiB", bytes >> 20),
        Err(code) => unavailable(code),
    };
    let [usage, limit, expected] = console.app_memory().map(mib);
    _ = writeln!(text, "  System version: {version}");
    _ = writeln!(
        text,
        "  Memory: AppMemoryUsage={usage} AppMemoryUsageLimit={limit} ExpectedAppMemoryUsageLimit={expected}"
    );
    let extended = match console.xbox_memory() {
        Ok(XboxMemory { general, graphics }) => format!(
            "app={}/{} MiB graphics={}/{} MiB",
            general.0 >> 20,
            general.1 >> 20,
            graphics.0 >> 20,
            graphics.1 >> 20
        ),
        Err(code) => unavailable(code),
    };
    _ = writeln!(text, "  Extended memory: {extended}");
    text
}

fn describe_mix(mix: Result<Mix, i32>) -> String {
    let statuses = [
        "Success",
        "DeviceNotAvailable",
        "FormatNotSupported",
        "UnknownFailure",
    ];
    match mix {
        Ok(Mix::Format {
            channels,
            rate,
            bits,
            subtype,
        }) => format!(
            "  Graph mix (default settings): channels={channels} sampleRate={rate}Hz bitsPerSample={bits} subtype={subtype}\n"
        ),
        Ok(Mix::Refused(status)) => {
            format!("  Graph mix: unavailable ({})\n", named(&statuses, status))
        }
        Err(code) => format!("  Graph mix: error: 0x{code:08X}\n"),
    }
}

fn unavailable(code: i32) -> String {
    format!("unavailable (0x{code:08X})")
}

fn is(yes: bool) -> &'static str {
    if yes { "True" } else { "False" }
}

/// A value of Windows' by its name, and one that is newer than the names by its number.
fn named(names: &[&str], value: i32) -> String {
    let name = usize::try_from(value)
        .ok()
        .and_then(|value| names.get(value));
    name.map_or_else(|| value.to_string(), |name| (*name).to_owned())
}

/// With up to three decimals.
fn thousandths(value: f64) -> String {
    let text = bale_core::dotnet::format_fixed(value, 3);
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// Its own digits, and not those that a wider number has behind them.
fn nits(value: f32) -> String {
    thousandths(value.to_string().parse().unwrap_or(value.into()))
}

/// Another device's name, short and on one line.
fn quoted(name: &str) -> String {
    const LONGEST: usize = 240;
    let words: Vec<_> = name.split_whitespace().collect();
    let mut name = words.join(" ");
    if name.chars().count() > LONGEST {
        name = name
            .chars()
            .take(LONGEST - 3)
            .chain("...".chars())
            .collect();
    }
    name.replace('\\', "\\\\").replace('"', "\\\"")
}
