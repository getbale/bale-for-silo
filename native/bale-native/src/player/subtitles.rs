//! The visit's subtitles, which bale-core reads and bale_gpu.dll draws on the page's own panel.

use std::cell::{Cell, RefCell};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;

use bale_app::player_flow::world::{SubtitleAnswer, SubtitleCall, SubtitleStart};
use bale_app::settings_page::subtitle_look::with_xbox_captions;
use bale_core::app_storage;
use bale_core::app_storage::profile::Remembered;
use bale_core::player_subtitles::layer::Style;
use bale_core::player_subtitles::layout::Panel;
use bale_core::player_subtitles::play::Play;
use bale_core::player_subtitles::{Host, Job, Moment, PlayerSubtitles, Start};
use bale_core::windows_threads;
use ui::win::UiThread;
use windows_core::{IInspectable, Interface};

use super::host;
use super::visit::Visit;
use super::{system_captions, with};
use crate::gpu_layer::GpuLayer;
use crate::gpu_library::BALE_GPU;

pub struct Subtitles {
    /// None once the visit has ended. It goes before the panel on which it draws.
    core: RefCell<Option<PlayerSubtitles<GpuLayer>>>,
    _panel: Option<IInspectable>,
    /// The page's, as it was told last, without the film's size.
    size: Cell<Panel>,
}

/// A job that finds no thread is dropped, which counts as failed.
fn work(job: Job) {
    let run = move || {
        // Without it the job can still do all but call Windows' own objects.
        let _ = windows_threads::join();
        // One that panics has told so by itself, as a job without a result.
        let _ = catch_unwind(AssertUnwindSafe(job));
    };
    let thread = std::thread::Builder::new().name("bale-subtitles".to_owned());
    drop(thread.spawn(run));
}

impl Subtitles {
    /// Of the visit with this number. `panel`: the page's SwapChainPanel.
    pub fn new(
        visit: u64,
        ui: UiThread,
        host: host::Host,
        panel: Option<IInspectable>,
        size: Panel,
    ) -> Self {
        let log = host.writer();
        let around = Host {
            log: Arc::clone(&log),
            work: Box::new(work),
            wake: Box::new(move || {
                ui.post(move || {
                    with(visit, Visit::step_subtitles);
                });
            }),
        };
        let pointer = panel
            .as_ref()
            .map_or(std::ptr::null_mut(), Interface::as_raw);
        // SAFETY: the panel is kept longer than what draws on it.
        let layer = unsafe { GpuLayer::new(pointer, BALE_GPU, log) };
        Self {
            core: RefCell::new(Some(PlayerSubtitles::new(layer, around))),
            _panel: panel,
            size: Cell::new(size),
        }
    }

    /// The panel has another size. The film's comes with [`Self::lay_out`].
    pub fn resized(&self, size: Panel) {
        self.size.set(size);
    }

    /// Until the film's size is known they use the whole panel.
    fn panel(&self, (video_width, video_height): (u32, u32)) -> Panel {
        Panel {
            video_width,
            video_height,
            ..self.size.get()
        }
    }

    fn with<T>(&self, work: impl FnOnce(&mut PlayerSubtitles<GpuLayer>) -> T) -> Option<T> {
        self.core.borrow_mut().as_mut().map(work)
    }

    pub fn lay_out(&self, picture: (u32, u32)) {
        self.with(|core| core.set_layout(self.panel(picture)));
    }

    /// Takes what is done since the last time.
    pub fn step(&self, now: &Moment) {
        self.with(|core| core.step(now));
    }

    /// The controls came over them, or went.
    pub fn cover(&self, is_covered: bool, milliseconds: u32) {
        self.with(|core| core.set_covered(is_covered, milliseconds));
    }

    /// Ends what is shown and what is under way.
    pub fn close(&self) {
        let core = self.core.take();
        drop(core);
    }

    /// What draws and how it does.
    #[cfg(feature = "debug-probes")]
    pub fn report(&self) -> String {
        self.with(|core| core.overlay_report()).unwrap_or_default()
    }

    #[cfg(feature = "debug-probes")]
    pub fn describe_captions(&self, film: Option<&str>) -> String {
        self.with(|core| core.captions_report(film))
            .unwrap_or_default()
    }

    /// Draws a text given by hand over the film that plays, and answers the layer's result. None: they are gone.
    #[cfg(feature = "debug-probes")]
    pub fn load_by_hand(
        &self,
        format: u32,
        script: &[u8],
        fonts: &[(&str, &[u8])],
        now: &Moment,
    ) -> Option<i32> {
        self.with(|core| core.load_by_hand(format, script, fonts, now))
    }

    #[cfg(feature = "debug-probes")]
    pub fn clear(&self) {
        self.with(PlayerSubtitles::clear);
    }
}

impl Visit {
    pub fn tell_subtitles(&self, call: SubtitleCall, now: &Moment) -> SubtitleAnswer {
        let answer = self
            .subtitles
            .with(|core| self.call_subtitles(core, call, now));
        answer.unwrap_or(SubtitleAnswer::Nothing)
    }

    fn call_subtitles(
        &self,
        core: &mut PlayerSubtitles<GpuLayer>,
        call: SubtitleCall,
        now: &Moment,
    ) -> SubtitleAnswer {
        match call {
            SubtitleCall::Start(start) => {
                return SubtitleAnswer::Started(core.start(self.subtitle_of(start), now));
            }
            SubtitleCall::Change(start) => {
                return SubtitleAnswer::Started(core.change_track(self.subtitle_of(start), now));
            }
            SubtitleCall::OpenCaptions { mount, codec } => {
                let token = core.open_captions(mount, codec.as_deref(), now);
                return SubtitleAnswer::Token(token.unwrap_or(0));
            }
            SubtitleCall::Opened {
                mount,
                has_recovered,
            } => return SubtitleAnswer::Is(core.opened(mount, has_recovered)),
            SubtitleCall::Clock { is_forced } => {
                return SubtitleAnswer::Is(core.clock(now, is_forced));
            }
            SubtitleCall::Pick(index) => return SubtitleAnswer::Picks(core.pick(index, now)),
            SubtitleCall::Captions => return SubtitleAnswer::Captions(core.captions()),
            SubtitleCall::BeginPlay => core.begin_play(),
            SubtitleCall::FoundStreams { mount, streams } => core.found_streams(mount, &streams),
            SubtitleCall::CloseMount => core.close_mount(),
            SubtitleCall::Clear => core.clear(),
            SubtitleCall::DropLayer { keeps_file } => core.drop_layer(keeps_file),
            SubtitleCall::Layout => {
                core.set_layout(self.subtitles.panel(self.films.picture_size()));
            }
            SubtitleCall::Style => core.set_style(self.subtitle_style(), now),
            SubtitleCall::SettlePick => core.settle_pick(),
        }
        SubtitleAnswer::Nothing
    }

    fn subtitle_of(&self, start: SubtitleStart) -> Start {
        let file = self.request.debug_file.as_ref();
        let viewer = self.questions.prepared();
        let play = viewer
            .filter(|_| start.play != 0)
            .map(|prepared| Arc::new(prepared.viewer.served_play(start.play)) as Arc<dyn Play>);
        Start {
            mount: start.mount,
            play,
            // No server's plan names a stream of a debug file.
            stream: file.and_then(|file| file.subtitle),
            is_ffmpeg: start.is_ffmpeg,
            has_recovered: start.has_recovered,
            panel: self.subtitles.panel(self.films.picture_size()),
            style: self.subtitle_style(),
            is_style_read: start.is_look_read,
        }
    }

    /// Settings › Subtitles, with the console's caption settings over it while the viewer uses those. ASS keeps its own
    /// styles and pictures their pixels.
    fn subtitle_style(&self) -> Style {
        let look = self
            .session
            .memory
            .settings
            .known()
            .subtitles
            .appearance
            .value;
        let captions = self
            .uses_xbox_captions()
            .then(|| system_captions::read(&self.host));
        match captions.flatten() {
            Some(captions) => Style::of(&with_xbox_captions(&captions, &look)),
            None => Style::of(&look),
        }
    }

    fn uses_xbox_captions(&self) -> bool {
        let known = self.session.sign_in().map(|sign_in| sign_in.known());
        let Some(profile) = known.and_then(|known| known.profile) else {
            return false;
        };
        let viewer = format!("{}/\n{profile}", self.session.address());
        let read = Remembered::SubtitlesMatchDevice.read(app_storage::here(), &viewer);
        read.is_ok_and(|value| value.as_deref() == Some("1"))
    }
}
