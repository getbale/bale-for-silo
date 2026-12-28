//! `audio-probe`: which formats the sound output takes in exclusive mode now, encoded ones among them, and its spatial sound
//! (docs/audio-passthrough.md, "Capability probe"). It only asks, so a film keeps its sound.

use super::Around;
use super::answer::Answer;
use super::request::Request;

const USAGE: &str = "usage: GET /audio-probe (no query keys)\n";
const SUMMARY: &str = "Summary: ";

/// What Windows is set to on the default output. A console set to Dolby Atmos for home theater or DTS:X encodes its own mix: that
/// is no evidence that an app's encoded sound is taken.
#[derive(Clone, Debug, Default)]
pub struct Spatial {
    pub is_supported: bool,
    /// Subtypes, or nothing.
    pub active: String,
    pub default: String,
    pub formats: Vec<SpatialFormat>,
}

/// One that this Windows knows.
#[derive(Clone, Debug)]
pub struct SpatialFormat {
    pub name: &'static str,
    pub subtype: String,
    pub is_supported: bool,
}

pub fn answer(request: &Request, around: &impl Around) -> Answer {
    if !request.query.is_empty() {
        return Answer::bad(USAGE);
    }
    let sound = around.media().sound();
    let Some(_asking) = sound.questions().begin() else {
        return Answer::conflict("an audio probe is already running\n");
    };
    // Something of Windows' may end the program without an error, so the log says first what is called.
    around.log("Debug audio-probe: before bale_gpu_audio_probe");
    let mut report = sound.output_formats().unwrap_or_else(|why| {
        let why = why.exception();
        format!("Audio passthrough probe: FAILS ({why})\n")
    });
    around.log("Debug audio-probe: before spatial audio");
    report += &match sound.spatial() {
        Ok(Some(spatial)) => describe(&spatial),
        Ok(None) => "Spatial audio: no default render endpoint\n".to_owned(),
        Err(code) => format!("Spatial audio: FAILS (0x{code:08X})\n"),
    };
    let mut lines = report.split('\n');
    let summary = lines.find_map(|line| line.strip_prefix(SUMMARY));
    let summary = summary.unwrap_or("no summary");
    around.log(&format!("Debug audio-probe: {summary}"));
    Answer::ok(report)
}

fn describe(spatial: &Spatial) -> String {
    let yes = |is: bool| if is { "yes" } else { "no" };
    let name = |subtype: &str| {
        let mut formats = spatial.formats.iter();
        let known = formats.find(|format| format.subtype.eq_ignore_ascii_case(subtype));
        match known {
            _ if subtype.is_empty() => "none".to_owned(),
            Some(format) => format.name.to_owned(),
            None => subtype.to_owned(),
        }
    };
    let formats = spatial.formats.iter();
    let formats = formats.map(|format| format!(" {}={}", format.name, yes(format.is_supported)));
    format!(
        "Spatial audio (SpatialAudioDeviceConfiguration): supported={} active={} default={}\n  formats:{}\n",
        yes(spatial.is_supported),
        name(&spatial.active),
        name(&spatial.default),
        formats.collect::<String>()
    )
}
