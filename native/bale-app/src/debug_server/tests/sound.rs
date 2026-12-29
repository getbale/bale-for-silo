//! The tools for sound: what the output takes, a tone on it, and what is recorded of a film's.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use super::*;
use crate::debug_server::answer::CONFLICT;
use crate::debug_server::audio_out::abi::{CLOSED, Format, OpenInfo, Stats};
use crate::debug_server::audio_probe::{Spatial, SpatialFormat};
use crate::debug_server::audio_tap::{EffectInfo, Part, Point, State, Tap};
use crate::debug_server::probe_gate::ProbeGate;
use crate::debug_server::sound::{Opened, Output, Sound};
use crate::debug_server::stage_probes::NoGpu;

const SECOND: i64 = 1_000;
const HANDLE: i32 = 0x8007_0006_u32 as i32;

pub struct FakeSound {
    pub questions: ProbeGate,
    pub no_gpu: Option<NoGpu>,
    /// None: the interface has no sounds.
    ui: RefCell<Option<String>>,
    spatial: Result<Option<Spatial>, i32>,
    device: FakeDevice,
    taps: FakeTap,
}

/// What an output does, and what was done to it.
#[derive(Clone, Default)]
struct FakeDevice {
    opens: i32,
    starts: i32,
    syncs: i32,
    /// It closes after so many counts of its clock.
    closes_at: Option<i64>,
    /// Goes on by one with each look.
    clock: Rc<Cell<i64>>,
    done: Rc<RefCell<Vec<String>>>,
}

#[derive(Default)]
struct FakeTap {
    armed: i32,
    wav: Vec<u8>,
    done: RefCell<Vec<String>>,
}

impl Default for FakeSound {
    fn default() -> Self {
        let format = |name, subtype: &str, is_supported| SpatialFormat {
            name,
            subtype: subtype.to_owned(),
            is_supported,
        };
        let spatial = Spatial {
            is_supported: true,
            active: "{AB}".to_owned(),
            default: String::new(),
            formats: vec![
                format("WindowsSonic", "{ab}", true),
                format("DTSXUltra", "{cd}", false),
            ],
        };
        Self {
            questions: ProbeGate::new(),
            no_gpu: None,
            ui: Some("Auto".to_owned()).into(),
            spatial: Ok(Some(spatial)),
            device: FakeDevice::default(),
            taps: FakeTap {
                wav: b"RIFF".to_vec(),
                ..FakeTap::default()
            },
        }
    }
}

impl Sound for FakeSound {
    fn questions(&self) -> &ProbeGate {
        &self.questions
    }

    fn output_formats(&self) -> Result<String, NoGpu> {
        let report = "Mix: 8 ch\nSummary: PCM only\n".to_owned();
        self.no_gpu.map_or(Ok(report), Err)
    }

    fn spatial(&self) -> Result<Option<Spatial>, i32> {
        self.spatial.clone()
    }

    fn open_output(&self, format: &Format, ring_ms: u32) -> Result<Opened, NoGpu> {
        if let Some(why) = self.no_gpu {
            return Err(why);
        }
        let device = self.device.clone();
        let channels = format.channels;
        device.did(&format!("open {channels} ch, {ring_ms} ms"));
        let hr = device.opens;
        Ok(Opened {
            hr,
            id: u32::from(hr >= 0),
            info: OpenInfo {
                step: if hr < 0 { 1 } else { 0 },
                ..OpenInfo::default()
            },
            output: (hr >= 0).then_some(Box::new(device)),
        })
    }

    fn output_variants(&self) -> Result<String, NoGpu> {
        let report = "a: S_OK\nSummary: 1 of 2\n".to_owned();
        self.no_gpu.map_or(Ok(report), Err)
    }

    fn ui_sounds(&self, set: Option<&str>) -> Result<Option<String>, Answer> {
        let before = self.ui.borrow().clone();
        if let (Some(state), Some(_)) = (set, &before) {
            self.device.did(&format!("UI sounds {state}"));
            *self.ui.borrow_mut() = Some(state.to_owned());
        }
        Ok(before)
    }

    fn tap(&self) -> Result<&dyn Tap, NoGpu> {
        self.no_gpu.map_or(Ok(&self.taps), Err)
    }
}

impl FakeDevice {
    fn did(&self, what: &str) {
        self.done.borrow_mut().push(what.to_owned());
    }
}

impl Output for FakeDevice {
    fn write(&self, bytes: &[u8], _: i64) -> u32 {
        let is_closed = self.closes_at.is_some_and(|at| self.clock.get() > at);
        // The first call fills it.
        match self.clock.get() {
            _ if is_closed => CLOSED,
            0 if bytes.len() == 480 * 32 => {
                self.clock.set(1);
                bytes.len() as u32
            }
            _ => 0,
        }
    }

    fn start(&self) -> i32 {
        self.did("start");
        self.starts
    }

    fn pause(&self) -> i32 {
        self.did("pause");
        0
    }

    fn sync(&self, position_100ns: i64, count: i64) -> i32 {
        let first = self.done.borrow().len() < 4;
        if first {
            self.did(&format!("sync {position_100ns} at {count}"));
        }
        self.syncs
    }

    fn stats(&self) -> Option<Stats> {
        let at = self.clock.get() * 10_000;
        Some(Stats {
            status: 1,
            device_position_100ns: at,
            device_qpc_100ns: at,
            ..Stats::default()
        })
    }

    fn close(self: Box<Self>) -> i32 {
        self.did("close");
        0
    }

    fn clock(&self) -> (i64, i64) {
        self.clock.set(self.clock.get() + 1);
        (self.clock.get(), SECOND)
    }
}

impl FakeTap {
    fn did(&self, what: &str) {
        self.done.borrow_mut().push(what.to_owned());
    }
}

impl Tap for FakeTap {
    fn version(&self) -> u32 {
        1
    }

    fn arm(&self, point: Point, seconds: u32) -> i32 {
        self.did(&format!("arm {point:?} {seconds}"));
        self.armed
    }

    fn state(&self, point: Point) -> State {
        State {
            frames: point as u64,
            ..State::default()
        }
    }

    fn stop(&self, point: Point) {
        self.did(&format!("stop {point:?}"));
    }

    fn disarm(&self, point: Point) {
        self.did(&format!("disarm {point:?}"));
    }

    fn take(&self, _: Point, part: Part, into: &mut [u8]) -> (i32, u64) {
        let bytes: &[u8] = match part {
            Part::Wav => &self.wav,
            Part::Log => b"{\"events\":[]}\n",
        };
        let size = bytes.len() as u64;
        match bytes.len() {
            0 => (-5, 0),
            length if into.len() < length => (-6, size),
            length => {
                into[..length].copy_from_slice(bytes);
                (0, size)
            }
        }
    }

    fn effect(&self, is_on: Option<bool>) -> EffectInfo {
        self.did(&format!("effect {is_on:?}"));
        EffectInfo {
            requested: is_on.unwrap_or_default().into(),
            insert_hr: 1,
            ..EffectInfo::default()
        }
    }
}

fn with(change: impl FnOnce(&mut FakeSound)) -> Fake {
    let mut around = Fake::default();
    change(&mut around.media.sound);
    around
}

fn log(around: &Fake) -> Vec<String> {
    around.log.borrow().clone()
}

fn in_a_player() -> Fake {
    let screen = Screen {
        player: Some(Default::default()),
        ..Screen::default()
    };
    Fake {
        screens: vec![(0, screen)].into(),
        ..Fake::default()
    }
}

// ---- What the output takes

#[test]
fn the_output_says_what_it_takes() {
    let around = Fake::default();
    let report = "Mix: 8 ch\nSummary: PCM only\nSpatial audio (SpatialAudioDeviceConfiguration): supported=yes \
                  active=WindowsSonic default=none\n  formats: WindowsSonic=yes DTSXUltra=no\n";
    assert_eq!(ask(&around, "GET /audio-probe"), said(OK, report));
    let lines = [
        "Debug audio-probe: before bale_gpu_audio_probe",
        "Debug audio-probe: before spatial audio",
        "Debug audio-probe: PCM only",
    ];
    assert_eq!(log(&around), lines);
    let usage = said(BAD_REQUEST, "usage: GET /audio-probe (no query keys)\n");
    assert_eq!(ask(&around, "GET /audio-probe?x=1"), usage);
}

#[test]
fn a_question_is_asked_once_at_a_time_and_beside_other_probes() {
    let around = Fake::default();
    let _probe = around.media.probes.begin();
    assert_eq!(ask(&around, "GET /audio-probe").0, OK);
    let _question = around.media.sound.questions.begin();
    let busy = said(CONFLICT, "an audio probe is already running\n");
    assert_eq!(ask(&around, "GET /audio-probe"), busy);
}

#[test]
fn what_is_missing_of_the_question_is_said() {
    let around = with(|sound| {
        sound.no_gpu = Some(NoGpu::Function);
        sound.spatial = Ok(None);
    });
    let text = "Audio passthrough probe: FAILS (EntryPointNotFoundException 0x80131523)\nSpatial audio: no default render \
                endpoint\n";
    assert_eq!(ask(&around, "GET /audio-probe"), said(OK, text));
    assert_eq!(log(&around)[2], "Debug audio-probe: no summary");
    let around = with(|sound| sound.spatial = Err(HANDLE));
    let (_, text) = ask(&around, "GET /audio-probe");
    assert!(text.ends_with("\nSpatial audio: FAILS (0x80070006)\n"));
    let around = with(|sound| {
        if let Ok(Some(spatial)) = &mut sound.spatial {
            spatial.default = "{new}".to_owned();
        }
    });
    let (_, text) = ask(&around, "GET /audio-probe");
    assert!(text.contains(" default={new}\n"));
}

// ---- A tone

#[test]
fn a_tone_is_played_and_measured() {
    let around = Fake::default();
    let (status, text) = ask(&around, "GET /audio-out-test?seconds=1&uisounds=off");
    assert_eq!(status, OK);
    let lines: Vec<_> = text.lines().collect();
    assert_eq!(
        lines[..5],
        [
            "App: XAML UI sounds (ElementSoundPlayer.State) Auto, switched Off for this run",
            "Audio output test: exclusive WASAPI (offload fallbacks), PCM 8 ch 48000 Hz 32-bit (24 valid) mask 0x63F, 440 Hz tone \
             on front L/R at -18 dBFS, 1 s, synced to a wall-clock video position",
            "Create: S_OK id=1; activation S_OK in 0 ms, Movie category S_OK, IsFormatSupported S_OK, Initialize S_OK; path \
             exclusive",
            "Prefill: 480 frames (10 ms) queued before start",
            "Start: S_OK",
        ]
    );
    assert_eq!(lines[5], "Pause: S_OK");
    assert!(lines[6].starts_with("Result: 480 frames fed (0 taken by the ring, "));
    assert!(
        lines[7].starts_with("Summary: played; status running, underruns 0, drift unavailable, ")
    );
    assert_eq!(lines[8..], ["Destroy: S_OK"]);
    let sound = &around.media.sound;
    let done = sound.device.done.borrow();
    assert_eq!(
        *done,
        [
            "UI sounds Off",
            "open 8 ch, 500 ms",
            "start",
            "sync 10000 at 3",
            "pause",
            "close",
            "UI sounds Auto"
        ]
    );
    let summary = lines[7].strip_prefix("Summary: ").unwrap();
    assert_eq!(
        log(&around),
        [
            "Debug audio-out-test: before bale_audio_out_create".to_owned(),
            "Debug audio-out-test: before bale_audio_out_destroy".to_owned(),
            format!("Debug audio-out-test: {summary}"),
        ]
    );
    // It is free again.
    assert!(around.media.probes.begin().is_some());
}

#[test]
fn each_second_has_its_line_and_gives_the_drift() {
    let around = with(|sound| sound.device.syncs = HANDLE);
    let (_, text) = ask(&around, "GET /audio-out-test?seconds=3");
    let seconds: Vec<_> = text
        .lines()
        .filter(|line| line.starts_with("  t="))
        .collect();
    assert_eq!(seconds.len(), 2);
    assert!(
        seconds[0]
            .starts_with("  t=1.0 s: running, device 1002.000 ms, queued 0 ms, underruns 0, ")
    );
    // Ten in a second.
    assert!(text.contains("\nSync: 30 calls failed, last E_HANDLE (0x80070006)\nPause: "));
    assert!(text.contains("\nSummary: played; status running, underruns 0, drift 0.0 ppm, "));
}

#[test]
fn a_tone_that_does_not_play_says_why() {
    let around = with(|sound| sound.device.opens = HANDLE);
    let (_, text) = ask(&around, "GET /audio-out-test");
    let end = "\nCreate: E_HANDLE (0x80070006) at arguments\nSummary: not played (E_HANDLE (0x80070006) at arguments)\n";
    assert!(text.ends_with(end), "{text}");

    let around = with(|sound| sound.device.starts = HANDLE);
    let (_, text) = ask(&around, "GET /audio-out-test");
    let end = "\nStart: E_HANDLE (0x80070006)\nSummary: not played (E_HANDLE (0x80070006) at start)\nDestroy: S_OK\n";
    assert!(text.ends_with(end), "{text}");

    let around = with(|sound| sound.device.closes_at = Some(500));
    let (_, text) = ask(&around, "GET /audio-out-test");
    assert!(
        text.contains("\nWrite: closed after 499 ms (device lost or failed)\nPause: "),
        "{text}"
    );

    let around = with(|sound| sound.no_gpu = Some(NoGpu::Library));
    let (_, text) = ask(&around, "GET /audio-out-test");
    let end = "\nAudio output test: FAILS (DllNotFoundException 0x80131524)\nSummary: not played (exception)\n";
    assert!(text.ends_with(end), "{text}");
    let last = log(&around).pop().unwrap();
    assert_eq!(last, "Debug audio-out-test: not played (exception)");
}

#[test]
fn the_ways_to_open_an_output_are_tried() {
    let around = Fake::default();
    let report = "App: XAML UI sounds (ElementSoundPlayer.State) Auto\na: S_OK\nSummary: 1 of 2\n";
    let answer = ask(&around, "GET /audio-out-test?variants=1");
    assert_eq!(answer, said(OK, report));
    let lines = [
        "Debug audio-out-test: before bale_audio_out_init_variants",
        "Debug audio-out-test variants: 1 of 2",
    ];
    assert_eq!(log(&around), lines);
    assert_eq!(*around.media.sound.device.done.borrow(), [""; 0]);

    let around = with(|sound| {
        sound.no_gpu = Some(NoGpu::Function);
        *sound.ui.borrow_mut() = None;
    });
    let report = "App: no XAML UI sounds\nAudio Initialize variants: FAILS (EntryPointNotFoundException 0x80131523)\nSummary: not \
                  run (exception)\n";
    let answer = ask(&around, "GET /audio-out-test?variants=1&uisounds=off");
    assert_eq!(answer, said(OK, report));
}

#[test]
fn a_tone_waits_for_the_film_and_for_other_probes() {
    let film = "leave the player first: playback holds the audio endpoint\n";
    let around = in_a_player();
    let answer = ask(&around, "GET /audio-out-test?uisounds=off");
    assert_eq!(answer, said(CONFLICT, film));
    assert_eq!(*around.media.sound.device.done.borrow(), [""; 0]);
    let around = Fake::default();
    let _probe = around.media.probes.begin();
    let busy = said(CONFLICT, "a probe is already running\n");
    assert_eq!(ask(&around, "GET /audio-out-test"), busy);
    let (status, usage) = ask(&around, "GET /audio-out-test?seconds=31");
    assert_eq!(status, BAD_REQUEST);
    assert!(usage.starts_with(
        "usage: GET /audio-out-test?seconds=1..30&tone=20..20000&channels=2|6|8 (defaults: "
    ));
    assert!(usage.ends_with("or GET /audio-out-test?variants=1; either with uisounds=off\n"));
    let busy = Fake {
        is_busy: true,
        ..Fake::default()
    };
    let answer = ask(&busy, "GET /audio-out-test");
    assert_eq!(answer, said(UNAVAILABLE, "busy\n"));
}

// ---- What is recorded

fn state(point: &str, frames: u32) -> String {
    format!(
        "{{\"point\":\"{point}\",\"armed\":0,\"status\":\"idle\",\"channels\":0,\"sample_rate\":0,\"channel_mask\":0,\"frames\":{frames},\
         \"capacity_frames\":0,\"requested_seconds\":0,\"blocks\":0,\"gaps\":0,\"discontinuities\":0,\"switches\":0,\"errors\":0,\
         \"events\":0,\"events_lost\":0,\"first_pts_100ns\":0,\"last_pts_100ns\":0}}\n"
    )
}

#[test]
fn both_points_and_the_effect_are_told() {
    let around = Fake::default();
    let effect = "last insert not tried; attempts 0; input none 0 ch 0 Hz; samples 0; frames 0; last error none; types refused 0";
    let (pre, post) = (state("pre", 1), state("post", 2));
    let text = format!("Audio tap (bale_gpu ABI 1)\n{pre}{post}POST effect: off; {effect}\n");
    assert_eq!(ask(&around, "GET /audio-tap"), said(OK, &text));
    let text = format!("POST effect: on; {effect}; applies to the next engine open\n");
    let answer = ask(&around, "POST /audio-tap?effect=on");
    assert_eq!(answer, said(OK, &text));
    assert_eq!(ask(&around, "POST /audio-tap?effect=off").0, OK);
    let done = around.media.sound.taps.done.borrow();
    let effects = ["effect None", "effect Some(true)", "effect Some(false)"];
    assert_eq!(*done, effects);
    let line = |word| format!("Debug audio-tap: POST effect {word}");
    assert_eq!(log(&around), [line("on"), line("off")]);
}

#[test]
fn a_point_is_recorded_and_taken() {
    let around = Fake::default();
    let tap = |rest: &str| ask(&around, &format!("GET /audio-tap?point=post&action={rest}"));
    let state = said(OK, &state("post", 2));
    assert_eq!(tap("arm&seconds=10"), state);
    assert_eq!(tap("state"), state);
    assert_eq!(tap("stop"), state);
    assert_eq!(tap("take&part=log"), said(OK, "{\"events\":[]}\n"));
    assert_eq!(tap("disarm"), state);
    let done = around.media.sound.taps.done.borrow();
    assert_eq!(*done, ["arm Post 10", "stop Post", "disarm Post"]);
    let line = "GET /audio-tap?point=pre&action=take&part=wav HTTP/1.1";
    let wav = answer(line, &around);
    assert_eq!((&*wav.status, &*wav.kind), (OK, "audio/wav"));
    assert_eq!(wav.body, b"RIFF");
    assert_eq!(
        log(&around),
        [
            "Debug audio-tap: arm post 10 s: ok",
            "Debug audio-tap: disarm post",
            "Debug audio-tap: take pre wav 4 bytes"
        ]
    );
}

#[test]
fn what_cannot_be_recorded_is_refused() {
    let around = with(|sound| {
        sound.taps.armed = -7;
        sound.taps.wav.clear();
    });
    let tap = |rest: &str| ask(&around, &format!("GET /audio-tap?point=pre&action={rest}"));
    let refused = said(CONFLICT, "arm pre: out of memory\n");
    assert_eq!(tap("arm&seconds=5"), refused);
    assert_eq!(
        log(&around),
        ["Debug audio-tap: arm pre 5 s: out of memory"]
    );
    let empty = said(CONFLICT, "take pre: nothing captured\n");
    assert_eq!(tap("take&part=wav"), empty);
    for line in [
        "GET /audio-tap?effect=on",
        "GET /audio-tap?point=pre&action=play",
        "POST /audio-tap",
        "POST /audio-tap?effect=default",
        "POST /audio-tap?effect=on&point=pre",
    ] {
        let (status, usage) = ask(&around, line);
        assert_eq!(status, BAD_REQUEST);
        assert!(
            usage.starts_with("usage: GET /audio-tap (both points and the POST effect) | GET ")
        );
        assert!(
            usage.ends_with(
                "(the POST effect, inserted by every following engine open until off)\n"
            )
        );
    }
    let around = with(|sound| sound.no_gpu = Some(NoGpu::Function));
    let text = "audio tap unavailable in this bale_gpu.dll (EntryPointNotFoundException)\n";
    let missing = said(CONFLICT, text);
    for line in [
        "GET /audio-tap",
        "GET /audio-tap?point=pre&action=take&part=wav",
        "POST /audio-tap?effect=on",
    ] {
        assert_eq!(ask(&around, line), missing);
    }
}
