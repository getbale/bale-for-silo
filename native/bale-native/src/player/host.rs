//! The page in C#, which has the elements, the keys and what only .NET has (`bale_app::player_host`). It is asked for one
//! thing at a time. What it does then may call the player back: whatever that is waits until the step at hand is done.

use std::ffi::c_void;
use std::sync::Arc;

use bale_app::player_host::Ask;
use ui::log;

/// A line for the app's log, or several that belong together. From any thread.
pub type Log = extern "C" fn(text: *const u8, length: usize);
/// [`Ask`] as JSON. `number` is 0, or comes back with the answer (`bale_player_answer`).
type Asks = extern "C" fn(context: *mut c_void, number: u64, json: *const u8, length: usize) -> i32;
type Reads = extern "C" fn(context: *mut c_void, facts: *mut HostFacts);

/// The page's functions as it hands them over.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct HostCalls {
    context: *mut c_void,
    log: Option<Log>,
    ask: Option<Asks>,
    facts: Option<Reads>,
}

/// What the page says before every step.
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct HostFacts {
    /// The seconds since the viewer's midnight.
    pub day_seconds: f64,
    flags: u32,
    reserved: u32,
}

// C# declares them again (Native/PlayerHost.cs in Bale.Core).
const _: () = assert!(size_of::<HostCalls>() == 32 && size_of::<HostFacts>() == 16);

const OFFLINE: u32 = 1;
const ANIMATIONS: u32 = 2;
const HOST_FOCUSED: u32 = 4;

impl HostFacts {
    /// The console has no network.
    pub fn is_offline(&self) -> bool {
        self.flags & OFFLINE != 0
    }

    /// The system's animations are on.
    pub fn animates(&self) -> bool {
        self.flags & ANIMATIONS != 0
    }

    /// The element with the controls has the keyboard's focus.
    pub fn is_host_focused(&self) -> bool {
        self.flags & HOST_FOCUSED != 0
    }
}

#[derive(Clone, Copy)]
pub struct Host {
    context: *mut c_void,
    log: Log,
    ask: Asks,
    facts: Reads,
}

impl Host {
    pub fn of(calls: HostCalls) -> Option<Self> {
        Some(Self {
            context: calls.context,
            log: calls.log?,
            ask: calls.ask?,
            facts: calls.facts?,
        })
    }

    pub fn facts(&self) -> HostFacts {
        let mut facts = HostFacts::default();
        (self.facts)(self.context, &raw mut facts);
        facts
    }

    /// One thing to be done, or with an answer at once.
    pub fn ask(&self, ask: &Ask<'_>) -> i32 {
        self.ask_for(0, ask)
    }

    /// A question whose answer comes with this number.
    pub fn ask_for(&self, number: u64, ask: &Ask<'_>) -> i32 {
        match serde_json::to_vec(ask) {
            Ok(json) => (self.ask)(self.context, number, json.as_ptr(), json.len()),
            Err(error) => {
                log::write(&format!("the player's page can't be asked: {error}"));
                0
            }
        }
    }

    pub fn log(&self) -> Log {
        self.log
    }

    pub fn write(&self, line: &str) {
        (self.log)(line.as_ptr(), line.len());
    }

    /// The same for the subtitles, whose lines come from any thread.
    pub fn writer(&self) -> Arc<dyn Fn(&str) + Send + Sync> {
        let log = self.log;
        Arc::new(move |line: &str| log(line.as_ptr(), line.len()))
    }
}
