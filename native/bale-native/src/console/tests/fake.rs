//! A console that says what a test wants, and remembers what it was asked to do.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use bale_core::client_identity::DeviceFacts;
use bale_core::connection_speed::Link;
use bale_core::evidence::VersionMatch;
use bale_core::hardware::{Profile, Report};
use bale_core::models::DisplayMode;
use bale_core::system_captions::CaptionProperties;
use serde_json::{Value, json};

use super::super::system::{Av1Switches, CurrentMode, Missing, Rav1gLibrary, Region, System};
use super::super::{Console, lock};
use super::region::Austria;

type Later = Box<dyn FnOnce() + Send>;
type Changed = Box<dyn Fn() + Send + Sync>;

/// What the console is, which a test may change while it runs.
pub struct Facts {
    pub avx2: [bool; 2],
    pub form: Option<String>,
    pub device: Result<DeviceFacts, i32>,
    pub device_id: Result<String, i32>,
    pub decoders: Report,
    pub stage_formats: Option<u32>,
    /// What `bale_tonemap_prepare` answers, in this order; then 1.
    pub shaders: VecDeque<i32>,
    pub sound: i32,
    pub watched: Result<(), i32>,
    pub has_rav1g: bool,
    pub rav1g: Result<Rav1gLibrary, u32>,
    pub warmed: Result<i32, Missing>,
    pub modes: Option<Vec<DisplayMode>>,
    pub mode: Result<Option<CurrentMode>, i32>,
    pub is_hdr: Option<bool>,
    pub film_runs: bool,
    /// A film starts once this many programs are made.
    pub film_starts_after: Option<u32>,
    pub av1: Av1Switches,
    pub is_only_4k: bool,
    pub high_contrast_text: Option<u32>,
    pub connectivity: Result<Vec<i32>, i32>,
    pub link: Result<Option<Link>, i32>,
    pub captions: Result<CaptionProperties, i32>,
    /// What an app says to a link.
    pub opens: Result<bool, i32>,
    pub picture_folder: Result<PathBuf, i32>,
}

pub const SDR: DisplayMode = DisplayMode {
    smpte2084: false,
    metadata2086: false,
    stereo: false,
    width: 1920,
    height: 1080,
    refresh_rate: 60.0,
};

pub const HDR: DisplayMode = DisplayMode {
    smpte2084: true,
    metadata2086: true,
    stereo: false,
    width: 3840,
    height: 2160,
    refresh_rate: 59.94,
};

pub const REFUSED: i32 = 0x8000_4005_u32 as i32;

/// A Series X on a 1080p TV without HDR.
pub fn series_x() -> Facts {
    let profile = |id: &str, nv12, p010| Profile {
        id: id.to_owned(),
        nv12,
        p010,
    };
    Facts {
        avx2: [true; 2],
        form: Some("Xbox Series X".to_owned()),
        device: Ok(DeviceFacts {
            is_xbox: true,
            friendly_name: "Den".to_owned(),
            product_name: "Xbox Series X".to_owned(),
            version: [0, 2, 9058],
        }),
        device_id: Ok("0123456789abcdef0123456789abcdef".to_owned()),
        decoders: Report {
            feature_level: Some(0xB000),
            profile_count: Some(2),
            profiles: vec![
                profile("1b81be68-a0c7-11d3-b984-00c04f2e73c5", Some(3), None),
                profile("107af0e0-ef1a-4d19-aba8-67a163073d13", None, Some(3)),
            ],
            ..Report::default()
        },
        stage_formats: Some(191),
        shaders: VecDeque::from([0, 0, 0]),
        sound: 0,
        watched: Ok(()),
        has_rav1g: true,
        rav1g: Ok(Rav1gLibrary {
            missing_export: None,
            abi_version: Some(4),
        }),
        warmed: Ok(0),
        modes: Some(vec![SDR]),
        mode: Ok(Some(CurrentMode {
            width: 1920,
            height: 1080,
            refresh_rate: 59.940_06,
            bits_per_pixel: Some(24),
        })),
        is_hdr: Some(false),
        film_runs: false,
        film_starts_after: None,
        av1: Av1Switches {
            uses_rav1g: true,
            claims_rav1g: true,
        },
        is_only_4k: false,
        high_contrast_text: None,
        connectivity: Ok(vec![0, 3]),
        link: Ok(None),
        captions: Ok(CaptionProperties {
            font_color: 6,
            computed_font_color: [0xFF, 0xFF, 0],
            font_opacity: 2,
            font_size: 3,
            font_style: 4,
            font_effect: 4,
            background_color: 0,
            computed_background_color: [0; 3],
            background_opacity: 4,
        }),
        opens: Ok(true),
        picture_folder: Err(REFUSED),
    }
}

pub struct Fake {
    pub facts: Mutex<Facts>,
    lines: Mutex<Vec<String>>,
    has_line: Condvar,
    /// Every `prepare` that FFmpegInteropX was asked with.
    pub warmed: Mutex<Vec<Option<u32>>>,
    /// Width, SDR and number of each program.
    pub compiled: Mutex<Vec<(u32, bool, u32)>>,
    /// The last match that the C# side got.
    pub matched: Mutex<Vec<Value>>,
    changed: Mutex<Option<Changed>>,
    /// Those of the network and of high contrast.
    other_network: Mutex<Vec<Changed>>,
    other_contrast: Mutex<Vec<Changed>>,
    /// While a test holds this, the decoders don't answer.
    pub decoders_wait: Mutex<()>,
    clock: AtomicU64,
    pub region: Austria,
    later: Mutex<Sender<Later>>,
}

/// What the UI thread is to do. The test is that thread.
pub struct UiThread(Receiver<Later>);

impl UiThread {
    pub fn run_one(&self) {
        self.0.recv_timeout(LONG).expect("nothing to do")();
    }

    pub fn is_idle(&self) -> bool {
        self.0.try_recv().is_err()
    }
}

/// More than any thread here needs.
const LONG: Duration = Duration::from_secs(20);

pub fn console(facts: Facts) -> (&'static Console, Arc<Fake>, UiThread) {
    of_wrapper(facts, "2.1.0-bale.148")
}

pub fn of_wrapper(facts: Facts, wrapper: &str) -> (&'static Console, Arc<Fake>, UiThread) {
    let (later, work) = channel();
    let fake = Arc::new(Fake {
        facts: Mutex::new(facts),
        lines: Mutex::default(),
        has_line: Condvar::new(),
        warmed: Mutex::default(),
        compiled: Mutex::default(),
        matched: Mutex::default(),
        changed: Mutex::default(),
        other_network: Mutex::default(),
        other_contrast: Mutex::default(),
        decoders_wait: Mutex::default(),
        clock: AtomicU64::new(0),
        region: Austria::default(),
        later: Mutex::new(later),
    });
    let console = Console::new(Box::new(Shared(Arc::clone(&fake))), wrapper.to_owned());
    // As the app's: it lasts until the process ends.
    (Box::leak(Box::new(console)), fake, UiThread(work))
}

impl Fake {
    pub fn lines(&self) -> Vec<String> {
        lock(&self.lines).clone()
    }

    pub fn has(&self, start: &str) -> bool {
        lock(&self.lines).iter().any(|line| line.starts_with(start))
    }

    /// Waits until the log has `count` lines that start like this, and gives the last of them.
    pub fn line(&self, start: &str, count: usize) -> String {
        let found = |lines: &Vec<String>| {
            let found: Vec<_> = lines
                .iter()
                .filter(|line| line.starts_with(start))
                .collect();
            (found.len() >= count).then(|| found[count - 1].clone())
        };
        let lines = lock(&self.lines);
        let waited = self
            .has_line
            .wait_timeout_while(lines, LONG, |lines| found(lines).is_none());
        let (lines, _) = waited.unwrap();
        found(&lines).unwrap_or_else(|| panic!("no {start:?} in {lines:?}"))
    }

    pub fn sound_changes(&self) {
        lock(&self.changed).as_ref().expect("nobody listens")();
    }

    /// Tells everybody who listens, and gives how many that are.
    pub fn network_changes(&self) -> usize {
        tell_all(&self.other_network)
    }

    pub fn contrast_changes(&self) -> usize {
        tell_all(&self.other_contrast)
    }
}

fn tell_all(listeners: &Mutex<Vec<Changed>>) -> usize {
    let listeners = lock(listeners);
    listeners.iter().for_each(|changed| changed());
    listeners.len()
}

struct Shared(Arc<Fake>);

impl Shared {
    fn facts<T>(&self, read: impl FnOnce(&mut Facts) -> T) -> T {
        read(&mut lock(&self.0.facts))
    }
}

impl System for Shared {
    fn log(&self, line: &str) {
        lock(&self.0.lines).push(line.to_owned());
        self.0.has_line.notify_all();
    }

    fn now_ms(&self) -> u64 {
        self.0.clock.fetch_add(250, Ordering::Relaxed)
    }

    fn on_ui_thread(&self, work: Later) {
        _ = lock(&self.0.later).send(work);
    }

    fn yield_to_others(&self) {}

    fn film_runs(&self) -> bool {
        self.facts(|facts| facts.film_runs)
    }

    fn av1(&self) -> Av1Switches {
        self.facts(|facts| facts.av1)
    }

    fn decodes_only_4k_in_hardware(&self) -> bool {
        self.facts(|facts| facts.is_only_4k)
    }

    fn show_match(&self, found: Option<&VersionMatch>) {
        lock(&self.0.matched).push(json!(found));
    }

    fn device_id(&self) -> Result<String, i32> {
        self.facts(|facts| facts.device_id.clone())
    }

    fn avx2(&self) -> [bool; 2] {
        self.facts(|facts| facts.avx2)
    }

    fn device_form(&self) -> Option<String> {
        self.facts(|facts| facts.form.clone())
    }

    fn device(&self) -> Result<DeviceFacts, i32> {
        self.facts(|facts| facts.device.clone())
    }

    fn decoders(&self, trace: Option<&dyn Fn(u32, u32)>) -> Report {
        drop(lock(&self.0.decoders_wait));
        if let Some(trace) = trace {
            trace(1, 0);
            trace(2, 2);
            trace(3, 0);
        }
        self.facts(|facts| facts.decoders.clone())
    }

    fn stage_formats(&self) -> Option<u32> {
        self.facts(|facts| facts.stage_formats)
    }

    fn compile_shader(&self, display_width: u32, is_sdr: bool, step: u32) -> i32 {
        lock(&self.0.compiled).push((display_width, is_sdr, step));
        self.facts(|facts| {
            facts.film_runs |= facts.film_starts_after == Some(step + 1);
            facts.shaders.pop_front().unwrap_or(1)
        })
    }

    fn sound_output(&self) -> i32 {
        self.facts(|facts| facts.sound)
    }

    fn watch_sound_output(&self, changed: Changed) -> Result<(), i32> {
        *lock(&self.0.changed) = Some(changed);
        self.facts(|facts| facts.watched)
    }

    fn has_rav1g(&self) -> bool {
        self.facts(|facts| facts.has_rav1g)
    }

    fn look_at_rav1g(&self) -> Result<Rav1gLibrary, u32> {
        self.facts(|facts| facts.rav1g)
    }

    fn warm_rav1g(&self, prepare: Option<u32>) -> Result<i32, Missing> {
        lock(&self.0.warmed).push(prepare);
        self.facts(|facts| facts.warmed)
    }

    fn display_modes(&self) -> Option<Vec<DisplayMode>> {
        self.facts(|facts| facts.modes.clone())
    }

    fn display_mode(&self) -> Result<Option<CurrentMode>, i32> {
        self.facts(|facts| facts.mode)
    }

    fn is_display_hdr(&self) -> Option<bool> {
        self.facts(|facts| facts.is_hdr)
    }

    fn high_contrast_text(&self) -> Option<u32> {
        self.facts(|facts| facts.high_contrast_text)
    }

    fn watch_high_contrast(&self, changed: Changed) -> Result<(), i32> {
        lock(&self.0.other_contrast).push(changed);
        self.facts(|facts| facts.watched)
    }

    fn connectivity(&self) -> Result<Vec<i32>, i32> {
        self.facts(|facts| facts.connectivity.clone())
    }

    fn link(&self) -> Result<Option<Link>, i32> {
        self.facts(|facts| facts.link)
    }

    fn watch_network(&self, changed: Changed) -> Result<(), i32> {
        lock(&self.0.other_network).push(changed);
        self.facts(|facts| facts.watched)
    }

    fn captions(&self) -> Result<CaptionProperties, i32> {
        self.facts(|facts| facts.captions)
    }

    fn open_link(&self, _: &str, done: Box<dyn FnOnce(Result<bool, i32>) + Send>) {
        let opened = self.facts(|facts| facts.opens);
        self.on_ui_thread(Box::new(move || done(opened)));
    }

    fn picture_folder(&self) -> Result<PathBuf, i32> {
        self.facts(|facts| facts.picture_folder.clone())
    }

    fn region(&self) -> &dyn Region {
        &self.0.region
    }
}
