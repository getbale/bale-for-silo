//! The C# side of the program, which answers what isn't Rust's yet. It is asked by number and answers later, from any thread.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::sync::{LazyLock, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::Duration;

use bale_app::debug_server::answer::{Answer, UNAVAILABLE};
use bale_app::debug_server::request::Request;

/// `{"method", "path", "query": {}}`. The answer comes with the number (`bale_debug_server_answer`), whatever becomes of it.
pub type Asks = extern "C" fn(number: u64, request: *const u8, length: usize);

/// Longer than any command takes: this is only so that no thread waits forever.
const LIMIT: Duration = Duration::from_secs(15 * 60);

static WAITING: LazyLock<Mutex<HashMap<u64, Sender<Answer>>>> = LazyLock::new(Mutex::default);

fn waiting() -> MutexGuard<'static, HashMap<u64, Sender<Answer>>> {
    WAITING.lock().unwrap_or_else(PoisonError::into_inner)
}

#[derive(Clone, Copy)]
pub struct Host(pub Asks);

impl Host {
    pub fn ask(self, request: &Request) -> Answer {
        static NUMBER: AtomicU64 = AtomicU64::new(1);
        let number = NUMBER.fetch_add(1, Ordering::Relaxed);
        let (sender, answer) = channel();
        waiting().insert(number, sender);
        let request = request.json().to_string();
        (self.0)(number, request.as_ptr(), request.len());
        answer.recv_timeout(LIMIT).unwrap_or_else(|_| {
            waiting().remove(&number);
            Answer::text(UNAVAILABLE, "the C# side gave no answer\n")
        })
    }
}

/// False: nobody waits for it any more.
pub fn answered(number: u64, answer: Answer) -> bool {
    let waits = waiting().remove(&number);
    waits.is_some_and(|sender| sender.send(answer).is_ok())
}

/// What .NET's garbage collector did since the program began.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct Collections {
    /// How long it held the program up, in units of 100 ns.
    pub pause_ticks: i64,
    /// By generation.
    pub counts: [i32; 3],
    pub reserved: i32,
}

// C# declares it again (DebugServer.Host.cs).
const _: () = assert!(size_of::<Collections>() == 24);

pub type ReadsCollections = extern "C" fn(*mut Collections);

static COLLECTIONS: OnceLock<ReadsCollections> = OnceLock::new();

pub fn knows_collections(read: Option<ReadsCollections>) {
    if let Some(read) = read {
        _ = COLLECTIONS.set(read);
    }
}

/// Nothing in a program without .NET.
pub fn collections() -> Collections {
    let mut now = Collections::default();
    if let Some(read) = COLLECTIONS.get() {
        read(&mut now);
    }
    now
}
