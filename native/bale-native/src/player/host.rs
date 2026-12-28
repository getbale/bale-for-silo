//! What has the player's place on screen (`bale_app::player_host`): the page in C#, with its elements, keys and what only .NET
//! has, or the program in Rust. It is asked for one thing at a time. What it does then may call the player back: whatever that
//! is waits until the step at hand is done.

use std::ffi::c_void;
use std::rc::Rc;
use std::sync::Arc;

use bale_app::player_host::Ask;
use ui::log;

use crate::abi::app_abi::window::reads;

/// Takes a line for the app's log, or several that belong together. From any thread.
pub type Log = Arc<dyn Fn(&str) + Send + Sync>;

type Lines = extern "C" fn(text: *const u8, length: usize);
/// [`Ask`] as JSON. `number` is 0, or comes back with the answer (`bale_player_answer`).
type Asks = extern "C" fn(context: *mut c_void, number: u64, json: *const u8, length: usize) -> i32;
type Reads = extern "C" fn(context: *mut c_void, facts: *mut HostFacts);

/// The page's functions as C# hands them over.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct HostCalls {
    context: *mut c_void,
    log: Option<Lines>,
    ask: Option<Asks>,
    facts: Option<Reads>,
}

/// What C# says of the page before every step.
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct HostFacts {
    /// The seconds since the viewer's midnight.
    day_seconds: f64,
    flags: u32,
    reserved: u32,
}

// C# declares them again (Native/PlayerHost.cs in Bale.Core).
const _: () = assert!(size_of::<HostCalls>() == 32 && size_of::<HostFacts>() == 16);

const ANIMATIONS: u32 = 1;
const HOST_FOCUSED: u32 = 2;

/// What the place says before every step.
#[derive(Clone, Copy, Debug, Default)]
pub struct PlaceFacts {
    /// The seconds since the viewer's midnight.
    pub day_seconds: f64,
    /// The system's animations are on.
    pub animates: bool,
    /// The controls have the keyboard's focus.
    pub is_host_focused: bool,
}

/// The program's side.
pub trait PlayerHost {
    fn facts(&self) -> PlaceFacts;

    /// Does it at once, and gives what it returns: a [`Layer`](bale_app::player_host::Layer)'s number, or 0. A question with a
    /// `number` other than 0 has its [`Answer`](bale_app::player_host::Answer) later, or before this returns.
    fn does(&self, number: u64, ask: &Ask<'_>) -> i32;
}

#[derive(Clone)]
pub struct Host {
    log: Log,
    side: Side,
}

#[derive(Clone)]
enum Side {
    App {
        context: *mut c_void,
        ask: Asks,
        facts: Reads,
    },
    Program(Rc<dyn PlayerHost>),
}

impl Host {
    /// The page in C#. None: a function is missing.
    pub fn of(calls: HostCalls) -> Option<Self> {
        let log = calls.log?;
        Some(Self {
            log: Arc::new(move |line: &str| log(line.as_ptr(), line.len())),
            side: Side::App {
                context: calls.context,
                ask: calls.ask?,
                facts: calls.facts?,
            },
        })
    }

    pub fn of_program(log: Log, program: Rc<dyn PlayerHost>) -> Self {
        Self {
            log,
            side: Side::Program(program),
        }
    }

    pub fn facts(&self) -> PlaceFacts {
        match &self.side {
            Side::App { context, facts, .. } => {
                let mut said = HostFacts::default();
                facts(*context, &raw mut said);
                PlaceFacts {
                    day_seconds: said.day_seconds,
                    animates: said.flags & ANIMATIONS != 0,
                    is_host_focused: said.flags & HOST_FOCUSED != 0,
                }
            }
            Side::Program(program) => program.facts(),
        }
    }

    /// One thing to be done, or with an answer at once.
    pub fn ask(&self, ask: &Ask<'_>) -> i32 {
        self.ask_for(0, ask)
    }

    /// A question whose answer comes with this number.
    pub fn ask_for(&self, number: u64, ask: &Ask<'_>) -> i32 {
        reads::player_asks(ask);
        let (context, asks) = match &self.side {
            Side::App { context, ask, .. } => (*context, *ask),
            Side::Program(program) => return program.does(number, ask),
        };
        match serde_json::to_vec(ask) {
            Ok(json) => asks(context, number, json.as_ptr(), json.len()),
            Err(error) => {
                log::write(&format!("the player's page can't be asked: {error}"));
                0
            }
        }
    }

    /// For what says something from any thread.
    pub fn log(&self) -> Log {
        Arc::clone(&self.log)
    }

    pub fn write(&self, line: &str) {
        (self.log)(line);
    }
}
