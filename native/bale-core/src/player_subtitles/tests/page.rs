//! A player's page without a console: its layer writes down what it is told, and its workers do their jobs when the test
//! says so.

use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use crate::pgs_schedule::PgsRange;
use crate::player_subtitles::drawn::{Drawn, TextFile};
use crate::player_subtitles::layer::{
    CaptionStats, Captions, Cover, DecodeWindow, DrawingLayer, Overlay, OverlayStats, Style, Window,
};
use crate::player_subtitles::layout::{Layout, Panel};
use crate::player_subtitles::play::{Cancel, FetchError, PlanSubtitle, Play};
use crate::player_subtitles::{Host, Job, Moment, PlayerSubtitles, Start, Started};
use crate::subtitle_stage::{FetchOutcome, StageError, StageStatus, StagedFont, StagedSubtitle};

pub const PANEL: Panel = Panel {
    width: 960.0,
    height: 540.0,
    scale_x: 2.0,
    scale_y: 2.0,
    video_width: 0,
    video_height: 0,
};

/// What everything of the page's has done, in order.
#[derive(Clone, Default)]
pub struct Diary(Arc<Mutex<Written>>);

#[derive(Default)]
struct Written {
    lines: Vec<String>,
    /// What a call of the layer answers, by the first word of its line. Else 0.
    results: HashMap<&'static str, i32>,
    seen: u32,
    stats: Option<OverlayStats>,
    caption_stats: Option<CaptionStats>,
}

impl Diary {
    fn written(&self) -> MutexGuard<'_, Written> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn write(&self, line: impl Into<String>) -> i32 {
        let line = line.into();
        let mut written = self.written();
        let word = line.split(' ').next().unwrap_or_default();
        let result = written.results.get(word).copied().unwrap_or(0);
        written.lines.push(line);
        result
    }

    /// The lines since the last time.
    pub fn read(&self) -> Vec<String> {
        std::mem::take(&mut self.written().lines)
    }

    /// From now on every call whose line begins with `word` answers this.
    pub fn answer(&self, word: &'static str, result: i32) {
        self.written().results.insert(word, result);
    }

    pub fn see(&self, seen: u32) {
        self.written().seen = seen;
    }

    pub fn count(&self, stats: Option<OverlayStats>, captions: Option<CaptionStats>) {
        let mut written = self.written();
        (written.stats, written.caption_stats) = (stats, captions);
    }
}

pub struct PaperLayer(Diary);
pub struct PaperOverlay(Diary);
pub struct PaperCaptions(Diary);
pub struct PaperWindow(Diary, usize);

impl DrawingLayer for PaperLayer {
    type Overlay = PaperOverlay;
    type Captions = PaperCaptions;
    type Window = PaperWindow;

    fn overlay(&self, layout: &Layout) -> Option<PaperOverlay> {
        let line = format!("overlay {}x{}", layout.width, layout.height);
        (self.0.write(line) >= 0).then(|| PaperOverlay(self.0.clone()))
    }

    fn captions(&self) -> Option<PaperCaptions> {
        (self.0.write("decoder") >= 0).then(|| PaperCaptions(self.0.clone()))
    }

    fn window_decoder(&self) -> DecodeWindow<PaperWindow> {
        let diary = self.0.clone();
        Arc::new(move |data, end, (width, height)| {
            let line = format!("decode {} to {end} for {width}x{height}", data.len());
            (diary.write(line) >= 0).then(|| PaperWindow(diary.clone(), data.len()))
        })
    }
}

impl Overlay for PaperOverlay {
    fn set_layout(&self, layout: &Layout) -> i32 {
        let [x, y, width, height] = layout.video;
        self.0.write(format!("layout {x},{y} {width}x{height}"))
    }

    fn set_cover(&self, cover: Cover, milliseconds: u32) -> i32 {
        let Cover { reach, rise } = cover;
        let line = format!("cover {reach} by {rise} in {milliseconds}");
        self.0.write(line)
    }

    fn load_text(&self, format: u32, text: &[u8], style: &Style) -> i32 {
        let text = String::from_utf8_lossy(text);
        self.0
            .write(format!("load {format} {text} in {}", style.font))
    }

    fn add_font(&self, name: &str, data: &[u8]) -> i32 {
        self.0.write(format!("font {name} {}", data.len()))
    }

    fn clear(&self) -> i32 {
        self.0.write("clear")
    }

    fn bind_pictures(&self, token: u64) -> i32 {
        self.0.write(format!("bind {token}"))
    }

    fn set_clock(&self, position_ms: i64, rate: f64, is_playing: bool) -> i32 {
        let state = if is_playing { "plays" } else { "stands" };
        self.0.write(format!("clock {position_ms} x{rate} {state}"))
    }

    fn stats(&self) -> Option<OverlayStats> {
        self.0.written().stats
    }
}

impl Drop for PaperOverlay {
    fn drop(&mut self) {
        self.0.write("overlay gone");
    }
}

impl Captions<PaperOverlay> for PaperCaptions {
    /// The token is another one in every test.
    fn register(&self, _token: u64) -> i32 {
        self.0.write("register")
    }

    fn select(&self, channel: u32) -> i32 {
        self.0.write(format!("select {channel}"))
    }

    fn attach(&self, _overlay: &PaperOverlay, style: &Style) -> i32 {
        self.0.write(format!("attach in {}", style.font))
    }

    fn detach(&self) -> i32 {
        self.0.write("detach")
    }

    fn seen(&self) -> u32 {
        self.0.write("look");
        self.0.written().seen
    }

    fn stats(&self) -> Option<CaptionStats> {
        self.0.written().caption_stats
    }
}

impl Drop for PaperCaptions {
    fn drop(&mut self) {
        self.0.write("decoder gone");
    }
}

impl Window for PaperWindow {
    fn bind(&self, token: u64, position_ms: i64) -> i32 {
        let line = format!("show {} under {token} at {position_ms}", self.1);
        self.0.write(line)
    }
}

/// A play whose files the test gives. Without one a fetch lasts until it is cancelled, and says so.
pub struct PaperPlay {
    diary: Diary,
    pub plan: Mutex<Option<PlanSubtitle>>,
    pub texts: Mutex<VecDeque<Result<FetchOutcome, FetchError>>>,
    pub windows: Mutex<VecDeque<Result<StagedSubtitle, FetchError>>>,
}

impl PaperPlay {
    pub fn is_served(&self, subtitle: Drawn, is_servers: bool) {
        let is_embedded = matches!(subtitle, Drawn::InFile(_) | Drawn::Unplayable(_));
        *self.plan.lock().unwrap() = Some(PlanSubtitle {
            drawn: subtitle,
            is_embedded,
            is_servers,
            duration: Some(3600.0),
            video: (1920, 1080),
        });
    }

    fn end(&self, cancel: &Cancel) -> FetchError {
        assert!(cancel.is_cancelled(), "nothing was prepared for this fetch");
        self.diary.write("cancelled");
        FetchError::ENDED
    }
}

impl Play for PaperPlay {
    fn subtitle(&self) -> Option<PlanSubtitle> {
        self.plan.lock().unwrap().clone()
    }

    fn fetch_text(&self, file: &TextFile, cancel: &Cancel) -> Result<FetchOutcome, FetchError> {
        self.diary.write(format!("fetch {}", file.address));
        if cancel.is_cancelled() {
            return Err(self.end(cancel));
        }
        let given = self.texts.lock().unwrap().pop_front();
        given.unwrap_or_else(|| Err(self.end(cancel)))
    }

    fn fetch_window(
        &self,
        address: &str,
        range: PgsRange,
        cancel: &Cancel,
    ) -> Result<StagedSubtitle, FetchError> {
        let line = format!("fetch {address} {}-{}", range.start, range.end);
        self.diary.write(line);
        if cancel.is_cancelled() {
            return Err(self.end(cancel));
        }
        let given = self.windows.lock().unwrap().pop_front();
        given.unwrap_or_else(|| Err(self.end(cancel)))
    }
}

/// A file of this text with these fonts, each of a few bytes.
pub fn fetched(text: &str, fonts: &[&str]) -> Result<FetchOutcome, FetchError> {
    let font = |name: &&str| StagedFont {
        name: (*name).to_owned(),
        data: vec![0; name.len()],
    };
    Ok(FetchOutcome {
        staged: StagedSubtitle::new(text.into(), 0, fonts.iter().map(font).collect()),
        font_error: StageError::new(StageStatus::Ok),
    })
}

/// A window whose file has this many bytes, by which the test tells it from others.
pub fn window(length: usize) -> Result<StagedSubtitle, FetchError> {
    Ok(StagedSubtitle::new(vec![0; length], 0, Vec::new()))
}

pub fn style(font: &str) -> Style {
    Style {
        font: font.to_owned(),
        ..Style::default()
    }
}

pub fn text_file(name: &str) -> TextFile {
    TextFile {
        address: name.to_owned(),
        fonts: None,
        format: crate::subtitles::ASS,
        mode: "render",
        origin: 0.0,
    }
}

pub struct Page {
    pub subtitles: PlayerSubtitles<PaperLayer>,
    pub diary: Diary,
    pub play: Arc<PaperPlay>,
    pub moment: Moment,
    pub is_style_read: bool,
    pub has_recovered: bool,
    jobs: Rc<RefCell<VecDeque<Job>>>,
    wakes: Arc<AtomicUsize>,
}

impl Page {
    /// The film stands at 10 seconds, on its first mount.
    pub fn new() -> Self {
        let (diary, wakes) = (Diary::default(), Arc::new(AtomicUsize::new(0)));
        let jobs = Rc::new(RefCell::new(VecDeque::new()));
        let (log, woken, given) = (diary.clone(), wakes.clone(), jobs.clone());
        let host = Host {
            log: Arc::new(move |line| {
                log.write(format!("- {}", line.trim_start_matches("player: ")));
            }),
            work: Box::new(move |job| given.borrow_mut().push_back(job)),
            wake: Box::new(move || {
                woken.fetch_add(1, Ordering::Relaxed);
            }),
        };
        let play = PaperPlay {
            diary: diary.clone(),
            plan: Mutex::default(),
            texts: Mutex::default(),
            windows: Mutex::default(),
        };
        play.is_served(Drawn::Nothing, false);
        Page {
            subtitles: PlayerSubtitles::new(PaperLayer(diary.clone()), host),
            diary,
            play: Arc::new(play),
            moment: Moment {
                mount: 1,
                now_ms: 5000,
                position: 10.0,
                is_playing: false,
                rate: 1.0,
                is_seeking: false,
                timeline_offset: 0.0,
            },
            is_style_read: true,
            has_recovered: false,
            jobs,
            wakes,
        }
    }

    pub fn start_of(&self) -> Start {
        Start {
            mount: self.moment.mount,
            play: Some(self.play.clone()),
            stream: None,
            is_ffmpeg: true,
            has_recovered: self.has_recovered,
            panel: PANEL,
            style: style("Arial"),
            is_style_read: self.is_style_read,
        }
    }

    /// Mounts the film with this subtitle of the server's, or none.
    pub fn start(&mut self, subtitle: Drawn) -> Started {
        let is_servers = subtitle != Drawn::Nothing;
        self.play.is_served(subtitle, is_servers);
        self.subtitles.start(self.start_of(), &self.moment)
    }

    /// Mounts it once more, as after a seek that needs another source.
    pub fn remount(&mut self, subtitle: Drawn) -> Started {
        self.subtitles.clear();
        self.moment.mount += 1;
        self.start(subtitle)
    }

    /// The mount that plays gets this subtitle.
    pub fn change(&mut self, subtitle: Drawn, is_servers: bool) -> Started {
        self.play.is_served(subtitle, is_servers);
        self.subtitles.change_track(self.start_of(), &self.moment)
    }

    /// A worker does the oldest job, and says so once.
    pub fn work(&self) {
        let job = self.jobs.borrow_mut().pop_front().expect("a job");
        let wakes = self.wakes.load(Ordering::Relaxed);
        job();
        assert_eq!(self.wakes.load(Ordering::Relaxed), wakes + 1);
    }

    /// The machine has no thread for the oldest job.
    pub fn lose_job(&self) {
        drop(self.jobs.borrow_mut().pop_front().expect("a job"));
    }

    pub fn waiting_jobs(&self) -> usize {
        self.jobs.borrow().len()
    }

    pub fn step(&mut self) {
        self.subtitles.step(&self.moment);
    }

    /// Until no worker has anything to do.
    pub fn settle(&mut self) {
        while self.waiting_jobs() > 0 {
            self.work();
            self.step();
        }
    }

    /// The player's tick, `later` milliseconds after the last one.
    pub fn tick(&mut self, later: i64) -> bool {
        self.moment.now_ms += later;
        self.subtitles.clock(&self.moment, false)
    }

    /// The film was moved there.
    pub fn seek(&mut self, position: f64) {
        self.moment.position = position;
        self.subtitles.clock(&self.moment, true);
    }

    /// Everything so far is as expected or of no interest.
    pub fn forget(&mut self) {
        self.diary.read();
    }

    #[track_caller]
    pub fn expect(&self, expected: &[&str]) {
        assert_eq!(self.diary.read(), expected);
    }
}
