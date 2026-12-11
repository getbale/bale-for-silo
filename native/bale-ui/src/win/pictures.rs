//! Pictures read, decoded and scaled to their drawn size by WIC on worker threads. The UI thread only uploads.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;

use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_WICPixelFormat32bppPBGRA, IWICImagingFactory,
    WICBitmapDitherTypeNone, WICBitmapInterpolationModeFant, WICBitmapPaletteTypeCustom,
    WICDecodeMetadataCacheOnDemand, WICRect,
};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
};

use crate::log;
use crate::queue::Queue;

/// Two decodes at a time: the console has four cores, and the UI thread and the compositor need theirs.
const WORKERS: usize = 2;

/// A decoded picture: `height` rows of `width` premultiplied BGRA pixels.
pub struct Pixels {
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
}

struct Job {
    path: PathBuf,
    width: u32,
    height: u32,
    /// Kept when cropping: the centre, or (a backdrop) the top right.
    top_right: bool,
}

type Finished = (u64, Result<Pixels, String>);

struct Shared {
    queue: Mutex<Queue<Job>>,
    waiting: Condvar,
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
            finished: Mutex::default(),
            notify: Box::new(notify),
        });
        for index in 0..WORKERS {
            let shared = shared.clone();
            thread::Builder::new()
                .name(format!("picture {index}"))
                .spawn(move || work(&shared))?;
        }
        Ok(Self { shared, next: 0 })
    }

    /// Asks for `path` covering a `width` x `height` box. Lower `priority` numbers come first.
    pub fn request(
        &mut self,
        path: &Path,
        (width, height): (u32, u32),
        top_right: bool,
        priority: u32,
    ) -> u64 {
        self.next += 1;
        let job = Job {
            path: path.to_owned(),
            width,
            height,
            top_right,
        };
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

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn work(shared: &Shared) {
    // SAFETY: initialises COM for this thread, which uses it until the process ends.
    let factory: windows_core::Result<IWICImagingFactory> = unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED)
            .ok()
            .and_then(|()| CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER))
    };
    let factory = match factory {
        Ok(factory) => factory,
        Err(error) => return log::write(&format!("no picture decoder: {error}")),
    };
    loop {
        let (id, job) = {
            let mut queue = lock(&shared.queue);
            loop {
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
        let picture = std::fs::read(&job.path)
            .map_err(|error| error.to_string())
            .and_then(|bytes| decode(&factory, &bytes, &job).map_err(|error| error.to_string()));
        lock(&shared.finished).push_back((id, picture));
        (shared.notify)();
    }
}

fn decode(factory: &IWICImagingFactory, bytes: &[u8], job: &Job) -> windows_core::Result<Pixels> {
    let (width, height) = (job.width, job.height);
    let stride = width * 4;
    let mut data = vec![0; (stride * height) as usize];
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
        let scale = (f64::from(width) / f64::from(from_width.max(1)))
            .max(f64::from(height) / f64::from(from_height.max(1)));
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
        let crop = WICRect {
            X: if job.top_right { spare_x } else { spare_x / 2 } as i32,
            Y: if job.top_right { 0 } else { spare_y / 2 } as i32,
            Width: width as i32,
            Height: height as i32,
        };
        converter.CopyPixels(&crop, stride, &mut data)?;
    }
    Ok(Pixels {
        width,
        height,
        data,
    })
}
