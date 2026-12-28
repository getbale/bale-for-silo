//! The thread that reads what bale_gpu notes of the film's pictures (`bale_app::film_measures::frame_reading`), and writes the frame
//! log's lines. The thread that hands over the pictures never waits for it.

use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use bale_app::film_measures::frame_reading::{FrameReading, LOOK_MS};
use bale_core::film_media::ReaderFigures;
use bale_core::frames::{DeliverySnapshot, Environment};

use super::probes::{FrameObserver, unavailable};
use super::shared::{Shared, lock, seconds};
use crate::abi::debug_server::host;

const E_OUTOFMEMORY: i32 = 0x8007_000E_u32.cast_signed();
const TICKS_PER_SECOND: f64 = 10_000_000.0;

pub struct FrameReader {
    film: Arc<Shared>,
    reading: Arc<Mutex<FrameReading<FrameObserver>>>,
    /// The thread ends once this is gone.
    runs: Mutex<Option<(Sender<()>, JoinHandle<()>)>>,
}

impl FrameReader {
    /// The film keeps it until it closes.
    pub fn start(film: &Arc<Shared>, observer: FrameObserver) {
        let reading = FrameReading::new(observer, now(film));
        let reading = Arc::new(Mutex::new(reading));
        let (goes_on, ends) = channel();
        let of_thread = (Arc::clone(film), Arc::clone(&reading));
        let thread = thread::Builder::new().name("bale-frame-drain".to_owned());
        let thread = thread.spawn(move || {
            let (film, reading) = of_thread;
            let look = Duration::from_millis(LOOK_MS);
            while ends.recv_timeout(look) == Err(RecvTimeoutError::Timeout) {
                match lock(&reading).look(now(&film)) {
                    Ok(true) => {}
                    Ok(false) => break,
                    Err(why) => unavailable(&film, why),
                }
                write_lines(&film, &reading);
            }
        });
        let Ok(thread) = thread else {
            return unavailable(film, E_OUTOFMEMORY);
        };
        *lock(&film.frames) = Some(Arc::new(Self {
            film: Arc::clone(film),
            reading,
            runs: Mutex::new(Some((goes_on, thread))),
        }));
    }

    /// Before the film's source closes. The last lines are in the log then.
    pub fn end(&self) {
        if let Some((goes_on, thread)) = lock(&self.runs).take() {
            drop(goes_on);
            _ = thread.join();
        }
        let ended = lock(&self.reading).end();
        self.told(ended);
        write_lines(&self.film, &self.reading);
    }

    pub fn read(&self) -> Option<DeliverySnapshot> {
        let position = (self.film.moment().position * TICKS_PER_SECOND).round() as i64;
        let read = lock(&self.reading).read(position, (seconds() * 1000.0) as i64);
        self.told(read).flatten()
    }

    /// The frames of a seek don't count.
    pub fn mark_seek(&self, runs: bool) {
        let marked = lock(&self.reading).mark_seek(runs);
        self.told(marked);
    }

    /// Of the pictures that came late; it begins anew with `resets`.
    pub fn trace(&self, resets: bool) -> String {
        let traced = lock(&self.reading).trace(resets);
        // What has failed says so from then on.
        self.told(traced)
            .unwrap_or_else(|| lock(&self.reading).trace(false).unwrap_or_default())
    }

    fn told<T>(&self, read: Result<T, i32>) -> Option<T> {
        read.inspect_err(|why| unavailable(&self.film, *why)).ok()
    }
}

fn write_lines(film: &Shared, reading: &Mutex<FrameReading<FrameObserver>>) {
    // Written outside of the lock, which the statistics want too.
    let lines = lock(reading).take_lines();
    if !lines.is_empty() {
        film.log(&lines.join("\n"));
    }
}

/// What a late picture is held against: .NET's collections, if there is a .NET, and the reader's waits for the network.
fn now(film: &Shared) -> Environment {
    let collections = host::collections();
    let mut now = Environment {
        now_milliseconds: seconds() * 1000.0,
        gc_pause_total_ticks: collections.pause_ticks,
        gen0: collections.counts[0],
        gen1: collections.counts[1],
        gen2: collections.counts[2],
        ..Environment::default()
    };
    let reader = lock(&film.reader).clone();
    if let Some(ReaderFigures::File(reads)) = reader.map(|reader| reader.figures()) {
        now.demand_waits = reads.demand_waits.cast_signed();
        // In units of 100 ns.
        now.demand_wait_ticks = reads.demand_wait_us.cast_signed().saturating_mul(10);
        now.flags = 0b11;
    }
    now
}
