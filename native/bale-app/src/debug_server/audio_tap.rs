//! `audio-tap`: records what the FFmpegInteropX wrapper hands to Media Foundation (pre), or what an effect of bale_gpu's finds
//! before the renderer (post). scripts/audio-tap reads the answers.

use super::Around;
use super::answer::{Answer, OK};
use super::request::{Query, Request, whole};
use super::stage_probes::NoGpu;

const USAGE: &str = "usage: GET /audio-tap (both points and the POST effect) | GET /audio-tap?point=pre|post&action=arm&seconds=1..30 \
                     | GET /audio-tap?point=pre|post&action=state|stop|disarm | GET /audio-tap?point=pre|post&action=take&part=wav|log \
                     (take stops the capture; wav = WAVE_FORMAT_EXTENSIBLE float32 with the stream's channel mask, log = the JSON \
                     event log) | POST /audio-tap?effect=on|off (the POST effect, inserted by every following engine open until off)\n";
const TOO_SMALL: i32 = -6;

/// bale_gpu's functions for it, whose results [`result_name`] names.
pub trait Tap {
    fn version(&self) -> u32;
    fn arm(&self, point: Point, seconds: u32) -> i32;
    fn state(&self, point: Point) -> State;
    fn stop(&self, point: Point);
    fn disarm(&self, point: Point);
    /// The recording stops. The result, and how many bytes there are: without room for them, only that.
    fn take(&self, point: Point, part: Part, into: &mut [u8]) -> (i32, u64);
    /// None: it stays as it is.
    fn effect(&self, is_on: Option<bool>) -> EffectInfo;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Point {
    Pre = 1,
    Post = 2,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Wav,
    Log,
}

/// As native/bale-gpu/include/bale_audio_tap.h has it, and the next one too.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct State {
    pub armed: u32,
    pub status: u32,
    pub channels: u32,
    pub sample_rate: u32,
    pub channel_mask: u64,
    pub frames: u64,
    pub capacity_frames: u64,
    pub requested_seconds: u32,
    pub blocks: u32,
    pub gaps: u32,
    pub discontinuities: u32,
    pub switches: u32,
    pub errors: u32,
    pub events: u32,
    pub events_lost: u32,
    pub first_pts_100ns: i64,
    pub last_pts_100ns: i64,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct EffectInfo {
    pub requested: i32,
    pub insert_hr: i32,
    pub attempts: u32,
    pub input_format: u32,
    pub channels: u32,
    pub sample_rate: u32,
    pub samples: u64,
    pub frames: u64,
    pub last_error_hr: i32,
    pub type_refusals: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    Arm(u32),
    State,
    Stop,
    Take(Part),
    Disarm,
}

impl Point {
    fn name(self) -> &'static str {
        match self {
            Self::Pre => "pre",
            Self::Post => "post",
        }
    }
}

fn read(query: &Query) -> Option<(Point, Action)> {
    let point = match query.get("point")? {
        "pre" => Point::Pre,
        "post" => Point::Post,
        _ => return None,
    };
    let (action, keys) = match query.get("action")? {
        "arm" => {
            let seconds = whole(query.get("seconds")?)?;
            ((1..=30).contains(&seconds)).then_some((Action::Arm(seconds), 3))?
        }
        "take" => match query.get("part")? {
            "wav" => (Action::Take(Part::Wav), 3),
            "log" => (Action::Take(Part::Log), 3),
            _ => return None,
        },
        "state" => (Action::State, 2),
        "stop" => (Action::Stop, 2),
        "disarm" => (Action::Disarm, 2),
        _ => return None,
    };
    (query.len() == keys).then_some((point, action))
}

pub fn answer(request: &Request, around: &impl Around) -> Answer {
    let query = &request.query;
    let done = if request.method == "POST" {
        match query.get("effect").filter(|_| query.len() == 1) {
            Some("on") => switch_effect(true, around),
            Some("off") => switch_effect(false, around),
            _ => return Answer::bad(USAGE),
        }
    } else if query.is_empty() {
        around.media().sound().tap().map(describe)
    } else {
        let Some((point, action)) = read(query) else {
            return Answer::bad(USAGE);
        };
        around
            .media()
            .sound()
            .tap()
            .map(|tap| act(point, action, tap, around))
    };
    // A viewer's build of bale_gpu has no such functions.
    done.unwrap_or_else(|why| {
        let name = why.exception_name();
        Answer::conflict(format!(
            "audio tap unavailable in this bale_gpu.dll ({name})\n"
        ))
    })
}

fn switch_effect(is_on: bool, around: &impl Around) -> Result<Answer, NoGpu> {
    let info = around.media().sound().tap()?.effect(Some(is_on));
    let word = if is_on { "on" } else { "off" };
    around.log(&format!("Debug audio-tap: POST effect {word}"));
    let line = effect_line(&info);
    Ok(Answer::ok(format!(
        "{line}; applies to the next engine open\n"
    )))
}

fn describe(tap: &dyn Tap) -> Answer {
    let state = |point| state_json(point, &tap.state(point));
    Answer::ok(format!(
        "Audio tap (bale_gpu ABI {})\n{}\n{}\n{}\n",
        tap.version(),
        state(Point::Pre),
        state(Point::Post),
        effect_line(&tap.effect(None))
    ))
}

fn act(point: Point, action: Action, tap: &dyn Tap, around: &impl Around) -> Answer {
    let name = point.name();
    match action {
        Action::Arm(seconds) => {
            let armed = tap.arm(point, seconds);
            let result = result_name(armed);
            around.log(&format!(
                "Debug audio-tap: arm {name} {seconds} s: {result}"
            ));
            if armed != 0 {
                return Answer::conflict(format!("arm {name}: {result}\n"));
            }
        }
        Action::State => {}
        Action::Stop => tap.stop(point),
        Action::Disarm => {
            tap.disarm(point);
            around.log(&format!("Debug audio-tap: disarm {name}"));
        }
        Action::Take(Part::Log) => {
            let log = take(point, Part::Log, tap).map(|log| String::from_utf8_lossy(&log).into());
            return Answer::ok(
                log.unwrap_or_else(|failed| format!("{{\"error\":\"{}\"}}\n", result_name(failed))),
            );
        }
        Action::Take(Part::Wav) => {
            return match take(point, Part::Wav, tap) {
                Ok(wav) => {
                    let length = wav.len();
                    around.log(&format!("Debug audio-tap: take {name} wav {length} bytes"));
                    Answer {
                        status: OK.into(),
                        kind: "audio/wav".into(),
                        body: wav,
                    }
                }
                Err(failed) => Answer::conflict(format!("take {name}: {}\n", result_name(failed))),
            };
        }
    }
    Answer::ok(state_json(point, &tap.state(point)) + "\n")
}

/// Err: the result.
fn take(point: Point, part: Part, tap: &dyn Tap) -> Result<Vec<u8>, i32> {
    // The first call stops the recording, so it is as long at the second.
    let (result, size) = tap.take(point, part, &mut []);
    if result != TOO_SMALL || size == 0 {
        return Err(result);
    }
    let mut bytes = vec![0; usize::try_from(size).map_err(|_| result)?];
    let (result, size) = tap.take(point, part, &mut bytes);
    if result != 0 {
        return Err(result);
    }
    bytes.truncate(usize::try_from(size).unwrap_or(usize::MAX));
    Ok(bytes)
}

fn result_name(result: i32) -> String {
    let name = match result {
        0 => "ok",
        -1 => "not armed",
        -2 => "bad arguments",
        -3 => "format changed",
        -4 => "full",
        -5 => "nothing captured",
        TOO_SMALL => "buffer too small",
        -7 => "out of memory",
        _ => return result.to_string(),
    };
    name.to_owned()
}

/// On one line, which scripts/bale-debug.sh reads again and again.
fn state_json(point: Point, state: &State) -> String {
    let status = match state.status {
        1 => "armed",
        2 => "full",
        3 => "stopped",
        4 => "format_changed",
        _ => "idle",
    };
    let pts = |pts| match pts {
        i64::MIN => "null".to_owned(),
        _ => pts.to_string(),
    };
    format!(
        "{{\"point\":\"{}\",\"armed\":{},\"status\":\"{status}\",\"channels\":{},\"sample_rate\":{},\"channel_mask\":{},\
         \"frames\":{},\"capacity_frames\":{},\"requested_seconds\":{},\"blocks\":{},\"gaps\":{},\"discontinuities\":{},\
         \"switches\":{},\"errors\":{},\"events\":{},\"events_lost\":{},\"first_pts_100ns\":{},\"last_pts_100ns\":{}}}",
        point.name(),
        state.armed,
        state.channels,
        state.sample_rate,
        state.channel_mask,
        state.frames,
        state.capacity_frames,
        state.requested_seconds,
        state.blocks,
        state.gaps,
        state.discontinuities,
        state.switches,
        state.errors,
        state.events,
        state.events_lost,
        pts(state.first_pts_100ns),
        pts(state.last_pts_100ns)
    )
}

/// The switch, what became of the last try to put the effect in, and whether sound went through it.
fn effect_line(info: &EffectInfo) -> String {
    let insert = match info.insert_hr {
        1 => "not tried".to_owned(),
        0 => "inserted".to_owned(),
        code => format!("0x{code:08X} (playing without it)"),
    };
    let error = match info.last_error_hr {
        0 => "none".to_owned(),
        result @ -7..0 => result_name(result),
        code => format!("0x{code:08X}"),
    };
    let input = match info.input_format {
        1 => "float32",
        2 => "pcm16",
        3 => "pcm24",
        4 => "pcm32",
        _ => "none",
    };
    format!(
        "POST effect: {}; last insert {insert}; attempts {}; input {input} {} ch {} Hz; samples {}; frames {}; last error {error}; \
         types refused {}",
        if info.requested == 0 { "off" } else { "on" },
        info.attempts,
        info.channels,
        info.sample_rate,
        info.samples,
        info.frames,
        info.type_refusals
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(query: &str) -> Option<(Point, Action)> {
        let request = Request::read(&format!("GET /audio-tap?{query} HTTP/1.1"));
        super::read(&request.unwrap().query)
    }

    #[test]
    fn requests_are_read() {
        for (query, point, action) in [
            (
                "point=pre&action=arm&seconds=10",
                Point::Pre,
                Action::Arm(10),
            ),
            (
                "point=post&action=arm&seconds=30",
                Point::Post,
                Action::Arm(30),
            ),
            ("point=post&action=state", Point::Post, Action::State),
            ("point=pre&action=stop", Point::Pre, Action::Stop),
            (
                "point=pre&action=take&part=wav",
                Point::Pre,
                Action::Take(Part::Wav),
            ),
            (
                "point=post&action=take&part=log",
                Point::Post,
                Action::Take(Part::Log),
            ),
            ("point=pre&action=disarm", Point::Pre, Action::Disarm),
        ] {
            assert_eq!(read(query), Some((point, action)));
        }
        for query in [
            "point=both&action=state",
            "action=state",
            "point=pre",
            "point=pre&action=arm",
            "point=pre&action=arm&seconds=0",
            "point=pre&action=arm&seconds=31",
            "point=pre&action=arm&seconds=+5",
            "point=pre&action=arm&seconds=5&part=wav",
            "point=pre&action=take",
            "point=pre&action=take&part=mp3",
            "point=pre&action=state&seconds=5",
            "point=pre&action=play",
            "effect=on",
        ] {
            assert_eq!(read(query), None, "{query}");
        }
    }

    #[test]
    fn a_state_is_numbers_and_fixed_names() {
        let state = State {
            armed: 1,
            status: 1,
            channels: 8,
            sample_rate: 48_000,
            channel_mask: 0x63F,
            frames: 4096,
            capacity_frames: 480_000,
            requested_seconds: 10,
            blocks: 4,
            gaps: 1,
            discontinuities: 2,
            events: 7,
            last_pts_100ns: i64::MIN,
            ..State::default()
        };
        assert_eq!(
            state_json(Point::Post, &state),
            "{\"point\":\"post\",\"armed\":1,\"status\":\"armed\",\"channels\":8,\"sample_rate\":48000,\"channel_mask\":1599,\
             \"frames\":4096,\"capacity_frames\":480000,\"requested_seconds\":10,\"blocks\":4,\"gaps\":1,\"discontinuities\":2,\
             \"switches\":0,\"errors\":0,\"events\":7,\"events_lost\":0,\"first_pts_100ns\":0,\"last_pts_100ns\":null}"
        );
        let names = [0, 2, 3, 4, 9].map(|status| {
            let json = state_json(
                Point::Pre,
                &State {
                    status,
                    ..State::default()
                },
            );
            let rest = json.split("\"status\":\"").nth(1).unwrap();
            rest.split('"').next().unwrap().to_owned()
        });
        assert_eq!(names, ["idle", "full", "stopped", "format_changed", "idle"]);
    }

    #[test]
    fn the_effect_says_whether_it_is_in() {
        let mut info = EffectInfo {
            insert_hr: 1,
            ..EffectInfo::default()
        };
        assert_eq!(
            effect_line(&info),
            "POST effect: off; last insert not tried; attempts 0; input none 0 ch 0 Hz; samples 0; frames 0; last error none; \
             types refused 0"
        );
        info = EffectInfo {
            requested: 1,
            insert_hr: 0,
            attempts: 2,
            input_format: 1,
            channels: 8,
            sample_rate: 48_000,
            samples: 10,
            frames: 4800,
            last_error_hr: -4,
            type_refusals: 1,
        };
        assert_eq!(
            effect_line(&info),
            "POST effect: on; last insert inserted; attempts 2; input float32 8 ch 48000 Hz; samples 10; frames 4800; last error \
             full; types refused 1"
        );
        info.insert_hr = 0x8000_4005_u32 as i32;
        info.last_error_hr = 0x8007_000E_u32 as i32;
        let line = effect_line(&info);
        assert!(line.contains("last insert 0x80004005 (playing without it);"));
        assert!(line.contains("last error 0x8007000E;"));
    }

    #[test]
    fn a_result_has_its_name() {
        let names = [-1, -2, -3, -5, -6, -7, -8].map(result_name);
        let expected = [
            "not armed",
            "bad arguments",
            "format changed",
            "nothing captured",
            "buffer too small",
            "out of memory",
            "-8",
        ];
        assert_eq!(names, expected);
    }

    #[test]
    fn the_numbers_are_the_headers() {
        let header = include_str!("../../../bale-gpu/include/bale_audio_tap.h");
        for (point, name) in [(Point::Pre, "PRE"), (Point::Post, "POST")] {
            let line = format!("#define BALE_AUDIO_TAP_{name} {}u", point as u32);
            let words = |line: &str| line.split_whitespace().collect::<Vec<_>>().join(" ");
            assert!(
                header.lines().any(|found| words(found).starts_with(&line)),
                "{name}"
            );
        }
        assert_eq!([size_of::<State>(), size_of::<EffectInfo>()], [88, 48]);
    }
}
