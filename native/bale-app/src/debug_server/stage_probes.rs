//! How long the tone map's stage takes on the graphics processor: `gpu-timing` measures it in the next film, `tonemap-bench` on a
//! device of its own.

use super::Around;
use super::answer::{Answer, UNAVAILABLE};
use super::ffmpeg_tune::on_off;
use super::request::{Request, whole};

/// Why bale_gpu didn't do it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoGpu {
    /// There is no bale_gpu that fits.
    Library,
    /// This build of it can't.
    Function,
    /// An HRESULT.
    Refused(i32),
}

impl NoGpu {
    /// As .NET names it, which the scripts that read the answers know.
    pub fn exception_name(self) -> &'static str {
        match self {
            Self::Library => "DllNotFoundException",
            Self::Function => "EntryPointNotFoundException",
            Self::Refused(_) => "COMException",
        }
    }

    pub fn code(self) -> i32 {
        match self {
            Self::Library => 0x8013_1524_u32 as i32,
            Self::Function => 0x8013_1523_u32 as i32,
            Self::Refused(code) => code,
        }
    }

    pub fn exception(self) -> String {
        format!("{} 0x{:08X}", self.exception_name(), self.code())
    }
}

const WITHOUT_TIMING: &str = "requires a debug native build with stage-timing";
const DEFAULT_FRAMES: &str = "60";

pub fn timing(request: &Request, around: &impl Around) -> Answer {
    let films = around.media().film_switches();
    let word = || on_off(films.read(|set| set.times_stage));
    if request.method == "GET" {
        if !request.query.is_empty() {
            return Answer::bad("usage: GET /gpu-timing\n");
        }
        let mode = word();
        return Answer::ok(format!(
            "gpu-timing={mode} (next playback; Stage GPU row)\n"
        ));
    }
    let mode = request
        .query
        .get("mode")
        .filter(|_| request.query.len() == 1);
    let is_on = match mode {
        Some("on") => true,
        Some("off") => false,
        _ => return Answer::bad("usage: POST /gpu-timing?mode=on|off\n"),
    };
    if let Err(why) = around.media().time_stage(is_on) {
        let why = match why {
            NoGpu::Library => "native DLL missing".to_owned(),
            NoGpu::Function => WITHOUT_TIMING.to_owned(),
            NoGpu::Refused(code) => format!("0x{code:08X}"),
        };
        return Answer::text(UNAVAILABLE, format!("GPU timing unavailable ({why})\n"));
    }
    films.set(|set| set.times_stage = is_on);
    let mode = word();
    around.log(&format!("debug: stage GPU timing {mode} for next playback"));
    Answer::ok(format!(
        "gpu-timing={mode} (applies to the next playback; active stage unchanged)\n"
    ))
}

/// The stage with its two pixel passes against the one with its compute pass, at the sizes that films have. Takes seconds.
pub fn bench(request: &Request, around: &impl Around) -> Answer {
    let query = &request.query;
    let frames = whole::<u32>(query.get("frames").unwrap_or(DEFAULT_FRAMES));
    let frames = frames.filter(|frames| query.has_only(&["frames"]) && (1..=240).contains(frames));
    let Some(frames) = frames else {
        return Answer::bad("frames: 1-240 timed applies per arm (default 60)\n");
    };
    match around.screen(false) {
        Err(refused) => return refused,
        Ok(screen) if screen.player.is_some() => {
            return Answer::conflict("leave the player first\n");
        }
        Ok(_) => {}
    }
    // Its queries would time the bench too.
    if around.media().film_switches().read(|set| set.times_stage) {
        return Answer::conflict("turn gpu-timing off first\n");
    }
    let report = around.media().bench_stage(frames).unwrap_or_else(|why| {
        let why = match why {
            NoGpu::Function => WITHOUT_TIMING,
            _ => "native DLL missing",
        };
        format!("tonemap bench unavailable ({why})\n")
    });
    for line in report.split('\n').filter(|line| !line.is_empty()) {
        around.log(&format!("debug: {}", line.trim()));
    }
    Answer::ok(report)
}
