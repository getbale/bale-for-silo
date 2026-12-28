//! What the console can do, in the words of `caps`.

use std::cell::RefCell;

use bale_core::display::{DisplayHdr, hdr_of};

use super::*;
use crate::debug_server::caps::{Abilities, Colour, Display, Hdmi, Mix, Mode, Model, NoModel};
use crate::debug_server::memory::XboxMemory;

const MIB: u64 = 1 << 20;

pub struct FakeAbilities {
    display: Display,
    is_busy: bool,
    form: Option<String>,
    model: Result<Model, NoModel>,
    version: Result<String, i32>,
    app: [Result<u64, i32>; 3],
    xbox: Result<XboxMemory, i32>,
    output: Result<Option<String>, i32>,
    mix: Result<Mix, i32>,
    asked: RefCell<Vec<&'static str>>,
}

fn mode(refresh_rate: f64) -> Mode {
    Mode {
        size: (3840, 2160),
        refresh_rate,
        bits_per_pixel: 30,
        colour_space: 2,
        pixel_encoding: 3,
        has_pq: true,
        has_metadata: true,
        has_dolby_vision: Some(false),
    }
}

impl Default for FakeAbilities {
    fn default() -> Self {
        let claims = DisplayHdr {
            evidence: "exact",
            ..hdr_of(None).0
        };
        let hd = Mode {
            size: (1920, 1080),
            bits_per_pixel: 24,
            colour_space: 0,
            pixel_encoding: 0,
            has_pq: false,
            has_metadata: false,
            ..mode(60.0)
        };
        Self {
            display: Display {
                claims,
                hdmi: Ok(Some(Hdmi {
                    current: Some(hd.clone()),
                    supported: vec![hd.clone(), mode(23.976_043), hd],
                })),
                colour: Ok(Some(Colour {
                    kind: 2,
                    is_hdr_available: true,
                    is_wide_available: false,
                    sdr_white: 203.0,
                    darkest: 0.05,
                    brightest: 1499.3,
                    brightest_frame: 799.0,
                })),
            },
            is_busy: false,
            form: Some("Xbox Series X".to_owned()),
            model: Ok(Model {
                vendor: 0xC2EC_5032,
                device: 0x2F7A_3DFF,
            }),
            version: Ok("10.0.26100.1".to_owned()),
            app: [Ok(300 * MIB), Ok(3328 * MIB), Ok(3329 * MIB - 1)],
            xbox: Ok(XboxMemory {
                general: (300 * MIB, 3328 * MIB),
                graphics: (0, 0),
            }),
            output: Ok(Some("A \"new\"\r\n  TV\\2".to_owned())),
            mix: Ok(Mix::Format {
                channels: 2,
                rate: 48_000,
                bits: 32,
                subtype: "Float".to_owned(),
            }),
            asked: RefCell::default(),
        }
    }
}

impl Abilities for FakeAbilities {
    fn display(&self) -> Result<Display, Answer> {
        self.asked.borrow_mut().push("display");
        if self.is_busy {
            return Err(Answer::text(UNAVAILABLE, "busy\n"));
        }
        Ok(self.display.clone())
    }

    fn device_form(&self) -> Option<String> {
        self.asked.borrow_mut().push("platform");
        self.form.clone()
    }

    fn decodes_in_software(&self) -> bool {
        self.form.is_some()
    }

    fn model(&self) -> Result<Model, NoModel> {
        self.model
    }

    fn system_version(&self) -> Result<String, i32> {
        self.version.clone()
    }

    fn app_memory(&self) -> [Result<u64, i32>; 3] {
        self.app
    }

    fn xbox_memory(&self) -> Result<XboxMemory, i32> {
        self.xbox
    }

    fn sound_output(&self) -> Result<Option<String>, i32> {
        self.asked.borrow_mut().push("device");
        self.output.clone()
    }

    fn sound_mix(&self) -> Result<Mix, i32> {
        self.asked.borrow_mut().push("graph");
        self.mix.clone()
    }
}

const HD: &str = "1920x1080 @60Hz BitsPerPixel=24 ColorSpace=RgbLimited PixelEncoding=Rgb444 IsSmpte2084Supported=False \
                  Is2086MetadataSupported=False IsDolbyVisionLowLatencySupported=False\n";
const DECODES: &str = "; passthrough=unclaimed\n  Graph mix does not prove encoded passthrough or output-channel limits.\n";

fn text(around: &Fake, only: &str) -> String {
    let (status, text) = ask(around, &format!("GET /caps{only}"));
    assert_eq!(status, OK);
    text
}

fn fails(change: impl FnOnce(&mut FakeAbilities)) -> Fake {
    let mut around = Fake::default();
    change(&mut around.media.abilities);
    around
}

#[test]
fn everything_is_told_with_a_line_in_the_log_before_each_part() {
    let around = Fake::default();
    let text = text(&around, "");
    let parts = [
        "Display:\n  Bale HDR: Hdr10=False Hdr10Plus=False Hlg=False DolbyVisionProfiles=0 hdr_evidence=exact\n".to_owned(),
        format!("  HDMI current: {HD}  HDMI supported: 2 distinct modes\n    {HD}"),
        "    3840x2160 @23.976Hz BitsPerPixel=30 ColorSpace=BT2020 PixelEncoding=Ycc420 IsSmpte2084Supported=True \
         Is2086MetadataSupported=True IsDolbyVisionLowLatencySupported=False\n"
            .to_owned(),
        "  Advanced color: current=HighDynamicRange HDR=True WideColorGamut=False SdrWhiteLevelInNits=203 \
         MinLuminanceInNits=0.05 MaxLuminanceInNits=1499.3 MaxAverageFullFrameLuminanceInNits=799\n"
            .to_owned(),
        "Platform:\n  DeviceForm=Xbox Series X SoftwareVideo=yes\n".to_owned(),
        "  Console model: VendorId=0xC2EC5032 DeviceId=0x2F7A3DFF (Xbox Series X)\n".to_owned(),
        "  System version: 10.0.26100.1\n".to_owned(),
        "  Memory: AppMemoryUsage=300 MiB AppMemoryUsageLimit=3328 MiB ExpectedAppMemoryUsageLimit=3328 MiB\n".to_owned(),
        "  Extended memory: app=300/3328 MiB graphics=0/0 MiB\n".to_owned(),
        "Audio:\n  Default render: A \\\"new\\\" TV\\\\2\n".to_owned(),
        "  Graph mix (default settings): channels=2 sampleRate=48000Hz bitsPerSample=32 subtype=Float\n".to_owned(),
        "  Bale decodes: aac, ".to_owned(),
    ];
    assert!(text.starts_with(&parts.concat()), "{text}");
    assert!(text.ends_with(DECODES), "{text}");
    let sections = ["display", "platform", "device", "graph", "done"];
    let lines = sections.map(|section| format!("Debug caps: {section}"));
    assert_eq!(*around.log.borrow(), lines);
}

#[test]
fn one_part_is_asked_alone() {
    for (only, begins) in [
        ("display", "Display:\n"),
        ("Platform", "Platform:\n"),
        ("device", "Audio:\n  Default render: "),
        ("graph", "Audio:\n  Graph mix "),
        // The decoders' lists, which are gone.
        ("gpu", "Audio:\n  Bale decodes: "),
    ] {
        let around = Fake::default();
        let text = text(&around, &format!("?only={only}"));
        assert!(text.starts_with(begins), "{text}");
        assert!(text.ends_with(DECODES), "{text}");
        let asked = around.media.abilities.asked.borrow();
        let expected: Vec<_> = [only.to_lowercase()]
            .into_iter()
            .filter(|only| only != "gpu")
            .collect();
        assert_eq!(*asked, expected);
    }
}

#[test]
fn what_windows_refuses_is_said_in_its_place() {
    let code = 0x8000_4005_u32 as i32;
    let around = fails(|console| {
        console.display.hdmi = Err(code);
        console.display.colour = Err(code);
    });
    let text = text(&around, "?only=display");
    assert!(text.contains("\n  HDMI: error: 0x80004005\n  Advanced color: error: 0x80004005\n"));

    let around = fails(|console| {
        (console.form, console.model) = (None, Err(NoModel::Refused(code)));
        console.version = Err(code);
        (console.app[1], console.xbox) = (Err(code), Err(code));
    });
    let platform = "Platform:\n  DeviceForm=unavailable SoftwareVideo=no\n  Console model: error: 0x80004005\n  \
                    System version: unavailable (0x80004005)\n  Memory: AppMemoryUsage=300 MiB \
                    AppMemoryUsageLimit=unavailable (0x80004005) ExpectedAppMemoryUsageLimit=3328 MiB\n  \
                    Extended memory: unavailable (0x80004005)\nAudio:\n";
    assert!(super::caps::text(&around, "?only=platform").starts_with(platform));

    for (output, expected) in [(Err(code), "error: 0x80004005"), (Ok(None), "none")] {
        let around = fails(|console| console.output = output);
        let begins = format!("Audio:\n  Default render: {expected}\n");
        assert!(super::caps::text(&around, "?only=device").starts_with(&begins));
    }
    for (mix, expected) in [
        (Err(code), "error: 0x80004005"),
        (Ok(Mix::Refused(1)), "unavailable (DeviceNotAvailable)"),
        (Ok(Mix::Refused(9)), "unavailable (9)"),
    ] {
        let around = fails(|console| console.mix = mix);
        let begins = format!("Audio:\n  Graph mix: {expected}\n");
        assert!(super::caps::text(&around, "?only=graph").starts_with(&begins));
    }
}

#[test]
fn a_display_or_a_library_may_be_missing() {
    let around = fails(|console| {
        (console.display.hdmi, console.display.colour) = (Ok(None), Ok(None));
    });
    let text = text(&around, "?only=display");
    let missing =
        "\n  HDMI: unavailable for this view\n  Advanced color: unavailable for this view\n";
    assert!(text.contains(missing), "{text}");
    let around = fails(|console| {
        console.display.hdmi = Ok(Some(Hdmi {
            current: None,
            supported: vec![Mode {
                has_dolby_vision: None,
                colour_space: 7,
                ..mode(50.0)
            }],
        }));
    });
    let text = super::caps::text(&around, "?only=display");
    assert!(text.contains("  HDMI current: none\n  HDMI supported: 1 distinct modes\n"));
    assert!(text.contains(" ColorSpace=7 ") && text.contains("LatencySupported=unavailable\n"));

    for (why, text) in [
        (
            NoModel::Library,
            "api-ms-win-gaming-deviceinformation-l1-1-0.dll missing",
        ),
        (NoModel::Function, "export missing"),
    ] {
        let around = fails(|console| console.model = Err(why));
        let line = format!("\n  GetGamingDeviceModelInformation: error ({text})\n");
        assert!(super::caps::text(&around, "?only=platform").contains(&line));
    }
    let around = fails(|console| {
        console.model = Ok(Model {
            vendor: 1,
            device: 0x1D27_FABB,
        });
    });
    let line = "VendorId=0x00000001 DeviceId=0x1D27FABB (Xbox Series S)\n";
    assert!(super::caps::text(&around, "?only=platform").contains(line));
}

#[test]
fn a_busy_window_is_said_to_be_busy() {
    let around = fails(|console| console.is_busy = true);
    assert_eq!(ask(&around, "GET /caps"), said(UNAVAILABLE, "busy\n"));
}
