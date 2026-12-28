//! A thread for the calls that take FFmpegInteropX's source lock. Its sample thread may hold that for as long as a decoder
//! lets it wait: rav1g once held the UI thread there (2026-11-18), and with it everything that would have ended the film.
//! So neither the UI thread nor the film's worker makes such a call while the film plays.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Mutex;
use std::sync::mpsc::{Sender, channel};
use std::thread;

use bale_core::windows_threads;

use super::shared::lock;

type Job = Box<dyn FnOnce() + Send>;

/// Starts its thread with the first job, and lets it go when it is dropped.
#[derive(Default)]
pub struct Helper {
    jobs: Mutex<Option<Sender<Job>>>,
}

impl Helper {
    /// One after another. False: there is no thread for it.
    pub fn run(&self, job: impl FnOnce() + Send + 'static) -> bool {
        let mut jobs = lock(&self.jobs);
        if jobs.is_none() {
            *jobs = start();
        }
        let sends = jobs.as_ref();
        sends.is_some_and(|sends| sends.send(Box::new(job)).is_ok())
    }
}

fn start() -> Option<Sender<Job>> {
    let (sends, receives) = channel::<Job>();
    let work = move || {
        let _ = windows_threads::join();
        for job in receives {
            let _ = catch_unwind(AssertUnwindSafe(job));
        }
    };
    let name = "bale-film-helper".to_owned();
    let started = thread::Builder::new().name(name).spawn(work);
    started.is_ok().then_some(sends)
}
