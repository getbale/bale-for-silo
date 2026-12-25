//! Pictures read, decoded and scaled to their drawn size by WIC on worker threads. The UI thread only uploads.

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;

use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_WICPixelFormat32bppPBGRA, IWICImagingFactory,
    WICBitmapDitherTypeNone, WICBitmapInterpolationModeFant, WICBitmapPaletteTypeCustom,
    WICDecodeMetadataCacheOnDemand, WICRect,
};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
};

use crate::art::{self, Image, PosterLook, TitleArtLook, logo_box};
use crate::card_art::{CardArt, CardArtFiles, CardArtLook, GapLook};
use crate::log;
use crate::queue::Queue;

/// Two decodes at a time: the console has four cores, and the UI thread and the compositor need theirs.
const WORKERS: usize = 2;

/// Workers that have not ended yet.
static RUNNING: AtomicUsize = AtomicUsize::new(0);

/// How many picture workers run in this process: two while a page is open, none some time after it closes.
pub fn workers() -> usize {
    RUNNING.load(Ordering::Relaxed)
}

/// A decoded picture: `height` rows of `width` premultiplied BGRA pixels.
pub struct Pixels {
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
}

impl From<Pixels> for Image {
    fn from(pixels: Pixels) -> Self {
        Self {
            width: pixels.width as usize,
            height: pixels.height as usize,
            data: pixels.data,
        }
    }
}

impl From<Image> for Pixels {
    fn from(image: Image) -> Self {
        Self {
            width: image.width as u32,
            height: image.height as u32,
            data: image.data,
        }
    }
}

/// How a picture meets its box.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fit {
    /// Covers the box, cropped around its centre (cards).
    Centre,
    /// Covers the box, its top right kept (a backdrop).
    TopRight,
    /// Inside the box, uncropped: the picture is as large as fits (a logo).
    Inside,
}

struct Job {
    width: u32,
    height: u32,
    draw: Draw,
}

/// What a job makes; all but the first are cards made from other art (ui-components.md B.4).
enum Draw {
    Picture(PathBuf, Fit),
    Title {
        logo: Option<PathBuf>,
        background: Option<PathBuf>,
        look: TitleArtLook,
    },
    Poster(PathBuf, PosterLook),
    Gap(PathBuf, GapLook),
}

type Finished = (u64, Result<Pixels, String>);

struct Shared {
    queue: Mutex<Queue<Job>>,
    waiting: Condvar,
    /// The loader is gone: the workers end. Set with `queue` locked, so that no worker misses it.
    closed: AtomicBool,
    finished: Mutex<VecDeque<Finished>>,
    notify: Box<dyn Fn() + Send + Sync>,
}

pub struct Loader {
    shared: Arc<Shared>,
    next: u64,
}

impl Loader {
    /// `notify` runs on a worker thread after each picture.
    pub fn new(notify: impl Fn() + Send + Sync + 'static) -> std::io::Result<Self> {
        let shared = Arc::new(Shared {
            queue: Mutex::default(),
            waiting: Condvar::new(),
            closed: AtomicBool::new(false),
            finished: Mutex::default(),
            notify: Box::new(notify),
        });
        // Made first: if a worker cannot start, dropping it ends the others.
        let loader = Self { shared, next: 0 };
        for index in 0..WORKERS {
            let shared = loader.shared.clone();
            thread::Builder::new()
                .name(format!("picture {index}"))
                .spawn(move || work(&shared))?;
        }
        Ok(loader)
    }

    /// Asks for `path` in a `width` x `height` box, as `fit` says. Lower `priority` numbers come first.
    pub fn request(
        &mut self,
        path: &Path,
        (width, height): (u32, u32),
        fit: Fit,
        priority: u32,
    ) -> u64 {
        let job = Job {
            width,
            height,
            draw: Draw::Picture(path.to_owned(), fit),
        };
        self.push(job, priority)
    }

    /// Asks for `art` drawn `size` large from the files the host has answered; `None` when there is nothing to draw
    /// (yet).
    pub fn request_card_art(
        &mut self,
        art: &CardArt,
        answered: &HashMap<String, Option<PathBuf>>,
        look: &CardArtLook,
        size: (u32, u32),
        priority: u32,
    ) -> Option<u64> {
        Some(match art.files(answered)? {
            CardArtFiles::Cover(path) => self.request(path, size, Fit::Centre, priority),
            CardArtFiles::Poster(path) => {
                let job = Job {
                    width: size.0,
                    height: size.1,
                    draw: Draw::Poster(path.to_owned(), look.poster),
                };
                self.push(job, priority)
            }
            CardArtFiles::Title { logo, background } => {
                self.request_title_art(background, logo, size, look.title, priority)
            }
            CardArtFiles::Gap {
                path,
                is_still,
                is_gray,
            } => {
                let job = Job {
                    width: size.0,
                    height: size.1,
                    draw: Draw::Gap(path.to_owned(), look.gap(is_still, is_gray)),
                };
                self.push(job, priority)
            }
        })
    }

    /// Asks for a title-art card `width` x `height`: `logo` centred over `background` (blurred and dimmed), or over
    /// nothing, as `look` says; no logo, the background alone.
    pub fn request_title_art(
        &mut self,
        background: Option<&Path>,
        logo: Option<&Path>,
        (width, height): (u32, u32),
        look: TitleArtLook,
        priority: u32,
    ) -> u64 {
        let job = Job {
            width,
            height,
            draw: Draw::Title {
                logo: logo.map(Path::to_owned),
                background: background.map(Path::to_owned),
                look,
            },
        };
        self.push(job, priority)
    }

    fn push(&mut self, job: Job, priority: u32) -> u64 {
        self.next += 1;
        lock(&self.shared.queue).push(self.next, priority, job);
        self.shared.waiting.notify_one();
        self.next
    }

    /// Forgets a request that no worker has started. A started one still finishes.
    pub fn cancel(&self, id: u64) {
        lock(&self.shared.queue).cancel(id);
    }

    pub fn take_finished(&self) -> Option<Finished> {
        lock(&self.shared.finished).pop_front()
    }
}

impl Drop for Loader {
    /// The workers end after the picture in hand, unwaited: that one can take some milliseconds.
    fn drop(&mut self) {
        let queue = lock(&self.shared.queue);
        self.shared.closed.store(true, Ordering::Relaxed);
        drop(queue);
        self.shared.waiting.notify_all();
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn work(shared: &Shared) {
    struct Running;
    impl Drop for Running {
        fn drop(&mut self) {
            RUNNING.fetch_sub(1, Ordering::Relaxed);
        }
    }
    struct Com;
    impl Drop for Com {
        fn drop(&mut self) {
            // SAFETY: made only after this thread's successful CoInitializeEx, and dropped after everything that
            // uses COM on it.
            unsafe { CoUninitialize() };
        }
    }
    RUNNING.fetch_add(1, Ordering::Relaxed);
    let _running = Running;
    // SAFETY: this thread's first use of COM.
    if let Err(error) = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.ok() {
        return log::write(&format!("no COM: {error}"));
    }
    let _com = Com;
    // SAFETY: COM is initialised on this thread.
    let factory: windows_core::Result<IWICImagingFactory> =
        unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) };
    let factory = match factory {
        Ok(factory) => factory,
        Err(error) => return log::write(&format!("no picture decoder: {error}")),
    };
    loop {
        let (id, job) = {
            let mut queue = lock(&shared.queue);
            loop {
                if shared.closed.load(Ordering::Relaxed) {
                    return;
                }
                match queue.pop() {
                    Some(next) => break next,
                    None => {
                        queue = shared
                            .waiting
                            .wait(queue)
                            .unwrap_or_else(PoisonError::into_inner);
                    }
                }
            }
        };
        let size = (job.width, job.height);
        let picture = match &job.draw {
            Draw::Picture(path, fit) => load(&factory, path, size, *fit),
            Draw::Title {
                logo,
                background,
                look,
            } => title_art(&factory, logo.as_deref(), background.as_deref(), size, look),
            Draw::Poster(path, look) => load(&factory, path, size, Fit::Inside).map(|poster| {
                let card = (size.0 as usize, size.1 as usize);
                art::whole_poster(&poster.into(), card, look).into()
            }),
            Draw::Gap(path, look) => load(&factory, path, size, Fit::Centre)
                .map(|picture| art::gap_art(picture.into(), look).into()),
        };
        lock(&shared.finished).push_back((id, picture));
        (shared.notify)();
    }
}

/// A small picture read and decoded now, on the calling thread (COM already initialised there), covering `size`.
pub fn decode_now(bytes: &[u8], size: (u32, u32)) -> Result<Pixels, String> {
    // SAFETY: the caller's thread has COM.
    let factory: windows_core::Result<IWICImagingFactory> =
        unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) };
    let factory = factory.map_err(|error| error.to_string())?;
    decode(&factory, bytes, size, Fit::Centre).map_err(|error| error.to_string())
}

fn load(
    factory: &IWICImagingFactory,
    path: &Path,
    size: (u32, u32),
    fit: Fit,
) -> Result<Pixels, String> {
    std::fs::read(path)
        .map_err(|error| error.to_string())
        .and_then(|bytes| decode(factory, &bytes, size, fit).map_err(|error| error.to_string()))
}

/// The logo (fitted inside its box) over the background (covering the card) blurred and dimmed; a background that
/// can't be had leaves the card clear, as one there is none. No logo (title art off): the background alone.
fn title_art(
    factory: &IWICImagingFactory,
    logo: Option<&Path>,
    background: Option<&Path>,
    size: (u32, u32),
    look: &TitleArtLook,
) -> Result<Pixels, String> {
    let card = (size.0 as usize, size.1 as usize);
    let background = background
        .and_then(|path| load(factory, path, size, Fit::Centre).ok())
        .map(Image::from);
    let logo = match logo {
        Some(path) => {
            let fitted = load(factory, path, logo_box(look, card.0, card.1), Fit::Inside)?;
            Some(Image::from(fitted))
        }
        None => None,
    };
    Ok(art::title_art(background, logo.as_ref(), card, look).into())
}

fn decode(
    factory: &IWICImagingFactory,
    bytes: &[u8],
    (job_width, job_height): (u32, u32),
    fit: Fit,
) -> windows_core::Result<Pixels> {
    // SAFETY: `bytes` outlives the stream and everything that reads it (all dropped on return), and `data` is
    // `height` rows of `stride` bytes, as CopyPixels is told.
    unsafe {
        let stream = factory.CreateStream()?;
        stream.InitializeFromMemory(bytes)?;
        let frame = factory
            .CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?
            .GetFrame(0)?;
        let (mut from_width, mut from_height) = (0, 0);
        frame.GetSize(&mut from_width, &mut from_height)?;
        let (across, down) = (
            f64::from(job_width) / f64::from(from_width.max(1)),
            f64::from(job_height) / f64::from(from_height.max(1)),
        );
        let (scale, width, height) = if fit == Fit::Inside {
            let scale = across.min(down);
            let fitted = |from: u32| ((f64::from(from) * scale).round() as u32).max(1);
            (scale, fitted(from_width), fitted(from_height))
        } else {
            (across.max(down), job_width, job_height)
        };
        let stride = width * 4;
        let mut data = vec![0; (stride * height) as usize];
        let scaled = |from: u32, to: u32| ((f64::from(from) * scale).round() as u32).max(to);
        let (scaled_width, scaled_height) =
            (scaled(from_width, width), scaled(from_height, height));
        let scaler = factory.CreateBitmapScaler()?;
        scaler.Initialize(
            &frame,
            scaled_width,
            scaled_height,
            WICBitmapInterpolationModeFant,
        )?;
        let converter = factory.CreateFormatConverter()?;
        converter.Initialize(
            &scaler,
            &GUID_WICPixelFormat32bppPBGRA,
            WICBitmapDitherTypeNone,
            None,
            0.0,
            WICBitmapPaletteTypeCustom,
        )?;
        let (spare_x, spare_y) = (scaled_width - width, scaled_height - height);
        let top_right = fit == Fit::TopRight;
        let crop = WICRect {
            X: if top_right { spare_x } else { spare_x / 2 } as i32,
            Y: if top_right { 0 } else { spare_y / 2 } as i32,
            Width: width as i32,
            Height: height as i32,
        };
        converter.CopyPixels(&crop, stride, &mut data)?;
        Ok(Pixels {
            width,
            height,
            data,
        })
    }
}

/// The UI thread's share of a turn given to uploading pictures before input gets another look.
pub struct UploadBudget(std::time::Instant);

impl UploadBudget {
    const SHARE: std::time::Duration = std::time::Duration::from_millis(4);

    pub fn start() -> Self {
        Self(std::time::Instant::now())
    }

    /// Whether the rest waits for another turn.
    pub fn spent(&self) -> bool {
        self.0.elapsed() > Self::SHARE
    }
}
