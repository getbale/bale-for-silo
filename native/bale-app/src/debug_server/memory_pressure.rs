//! `mem-pressure` (docs/ui-memory.md, "Memory pressure"): native memory or textures that this program holds until told to let go, to
//! see what the system gives back once an app comes near its limit. Nothing asked for may take the app past 200 MiB below that
//! limit, and all of it goes at once when the app itself comes within 100 MiB of it, so that the system never ends the app over it.

mod events;
mod measured;
mod plan;
#[cfg(test)]
pub mod tests;

use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

use self::events::EventLog;
pub use self::measured::{Segment, Step};
pub use self::plan::MIB;
use self::plan::{Kind, Size, chunks, fits, gpu_steps, is_above_ceiling, must_shed, refusal};
use super::Around;
use super::answer::Answer;
use super::memory::{AppMemory, mib};
use super::request::Request;

const USAGE: &str = "usage: GET /mem-pressure (what is held) or POST /mem-pressure?cpu=<MiB> | gpu=<MiB> | action=release (MiB 1-4096)\n";
const RELEASED_MEANWHILE: &str = "released meanwhile";
/// Windows's word for no memory, as .NET has it too.
const E_OUTOFMEMORY: i32 = 0x8007_000E_u32.cast_signed();

/// What makes the textures of a probe.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Graphics {
    D3d11,
    D3d12,
}

/// What the pressure takes memory from.
pub trait Machine {
    /// A line for the app's log.
    fn log(&self, line: &str);
    fn now_ms(&self) -> u64;
    /// Err: an HRESULT.
    fn app_memory(&self) -> Result<AppMemory, i32>;
    /// As many bytes, each page of them written once so that it counts. None: there is no memory. They go when this does.
    fn hold_block(&self, bytes: u64) -> Option<Box<dyn Send>>;
    /// A device of its own for textures. Err: an HRESULT.
    fn open_probe(&self, graphics: Graphics) -> Result<Box<dyn Probe>, i32>;
    /// Calls [`Pressure::look`] twice a second until that says no.
    fn watch_pressure(&self);
}

/// bale_gpu's device that holds textures. They go with it.
pub trait Probe: Send {
    /// Makes textures of so many bytes; the first call makes two of its own instead, with none.
    fn step(&mut self, bytes: u64) -> Step;
}

#[derive(Default)]
pub struct Pressure {
    held: Mutex<Held>,
    /// Written while `held` is locked and read without it: a step on the GPU takes its time.
    cpu_bytes: AtomicU64,
    gpu_bytes: AtomicU64,
    cpu_blocks: AtomicU64,
    /// Another number after each release: a request that is still at work stops before its next piece.
    generation: AtomicU32,
    events: EventLog,
}

#[derive(Default)]
struct Held {
    blocks: Vec<Box<dyn Send>>,
    probe: Option<Box<dyn Probe>>,
    is_watched: bool,
}

/// What a request got.
#[derive(Default)]
struct Added {
    bytes: u64,
    pieces: u32,
    /// Why it isn't all of it.
    stopped: Option<String>,
    /// What the probe measured last.
    measured: Option<Step>,
}

impl Added {
    fn stop(mut self, why: impl Into<String>) -> Self {
        self.stopped = Some(why.into());
        self
    }

    fn piece(&mut self, bytes: u64) {
        self.bytes += bytes;
        self.pieces += 1;
    }
}

fn code(hresult: i32) -> String {
    format!("0x{hresult:08X}")
}

/// `App memory: 148.3 MiB of 3328.0 MiB · level Low`, without its beginning.
fn of_limit(memory: &AppMemory) -> String {
    let (usage, limit) = (mib(memory.usage), mib(memory.limit));
    format!("{usage} of {limit} · level {}", memory.level_name())
}

impl Pressure {
    fn held(&self) -> MutexGuard<'_, Held> {
        self.held.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn held_bytes(&self) -> u64 {
        self.cpu_bytes.load(Ordering::Acquire) + self.gpu_bytes.load(Ordering::Acquire)
    }

    fn is_released_since(&self, generation: u32) -> bool {
        self.generation.load(Ordering::Acquire) != generation
    }

    /// `mem`'s line.
    pub fn describe(&self, memory: &AppMemory) -> String {
        plan::describe(
            self.cpu_bytes.load(Ordering::Acquire),
            self.cpu_blocks.load(Ordering::Acquire),
            self.gpu_bytes.load(Ordering::Acquire),
            memory,
        )
    }

    /// `mem`'s line about what the system said.
    pub fn describe_events(&self, now_ms: u64) -> String {
        self.events.describe(now_ms)
    }

    /// How often the system changed the app's limit, and said that it uses more.
    pub fn limits_and_rises(&self) -> (u32, u32) {
        self.events.limits_and_rises()
    }

    fn status(&self, machine: &dyn Machine) -> Result<String, i32> {
        let memory = machine.app_memory()?;
        Ok(format!(
            "Memory pressure: {}\nApp memory: {}\nMemory events: {}\n",
            self.describe(&memory),
            of_limit(&memory),
            self.describe_events(machine.now_ms())
        ))
    }

    /// Adds to what is held.
    fn add(&self, size: Size, machine: &dyn Machine) -> Result<Answer, i32> {
        let generation = self.generation.load(Ordering::Acquire);
        let is_fresh = self.held().probe.is_none();
        if let Some(refusal) = refusal(size, &machine.app_memory()?, is_fresh) {
            machine.log(&format!("Memory pressure: {}", refusal.trim_end()));
            return Ok(Answer::conflict(refusal));
        }
        let begun = machine.now_ms();
        let added = match size.kind {
            Kind::Cpu => self.add_blocks(size.bytes(), generation, machine),
            Kind::Gpu => match self.open_probe(generation, machine) {
                Err(hresult) => {
                    let hr = code(hresult);
                    machine.log(&format!("Memory pressure: gpu unavailable hr={hr}"));
                    self.begin_watch(machine);
                    let body = format!(
                        "gpu pressure unavailable: no bale_gpu memprobe D3D11 device (hr={hr})\n"
                    );
                    return Ok(Answer::text(super::answer::FAILED, body));
                }
                Ok(false) => Ok(Added::default().stop(RELEASED_MEANWHILE)),
                Ok(true) => self.add_textures(size.bytes(), is_fresh, generation, machine),
            },
        };
        self.begin_watch(machine);
        let added = added?;
        self.report(size.kind, &added, machine.now_ms() - begun, machine)
    }

    fn report(
        &self,
        kind: Kind,
        added: &Added,
        took_ms: u64,
        machine: &dyn Machine,
    ) -> Result<Answer, i32> {
        let after = machine.app_memory()?;
        let (name, pieces) = match kind {
            Kind::Cpu => ("cpu", "chunks"),
            Kind::Gpu => ("gpu", "steps"),
        };
        let stopped = added.stopped.as_ref();
        let summary = format!(
            "{name} +{} in {} {pieces} ({took_ms} ms){}",
            mib(added.bytes),
            added.pieces,
            stopped.map_or_else(String::new, |why| format!("; stopped early: {why}"))
        );
        let held = self.describe(&after);
        machine.log(&format!(
            "Memory pressure: {summary}; {held}; App memory {} level {}",
            mib(after.usage),
            after.level_name()
        ));
        let measured = added.measured.as_ref();
        let measured = measured.map_or_else(String::new, |step| format!("gpu: {step}\n"));
        Ok(Answer::ok(format!(
            "{summary}\n{measured}Memory pressure: {held}\nApp memory: {}\n",
            of_limit(&after)
        )))
    }

    /// False: there was a release meanwhile.
    fn open_probe(&self, generation: u32, machine: &dyn Machine) -> Result<bool, i32> {
        let mut held = self.held();
        if self.is_released_since(generation) {
            return Ok(false);
        }
        if held.probe.is_none() {
            held.probe = Some(machine.open_probe(Graphics::D3d11)?);
        }
        Ok(true)
    }

    fn add_textures(
        &self,
        bytes: u64,
        is_fresh: bool,
        generation: u32,
        machine: &dyn Machine,
    ) -> Result<Added, i32> {
        let mut added = Added::default();
        for (step, adds) in gpu_steps(bytes, is_fresh) {
            if !fits(&machine.app_memory()?, adds) {
                return Ok(added.stop("the next texture would cross the ceiling"));
            }
            let mut held = self.held();
            let Some(probe) = held
                .probe
                .as_mut()
                .filter(|_| !self.is_released_since(generation))
            else {
                return Ok(added.stop(RELEASED_MEANWHILE));
            };
            let went = probe.step(step);
            added.measured = Some(went);
            self.gpu_bytes.store(went.bytes, Ordering::Release);
            if went.hresult < 0 || went.removed < 0 {
                // A device that failed isn't asked again: it goes, with every texture.
                held.probe = None;
                self.gpu_bytes.store(0, Ordering::Release);
                return Ok(added.stop(format!(
                    "gpu step failed hr={} stage={} removed={}; all gpu pressure released",
                    code(went.hresult),
                    went.stage,
                    code(went.removed)
                )));
            }
            added.piece(adds);
        }
        Ok(added)
    }

    fn add_blocks(&self, bytes: u64, generation: u32, machine: &dyn Machine) -> Result<Added, i32> {
        let mut added = Added::default();
        for chunk in chunks(bytes) {
            if !fits(&machine.app_memory()?, chunk) {
                return Ok(added.stop("the next chunk would cross the ceiling"));
            }
            let mut held = self.held();
            if self.is_released_since(generation) {
                return Ok(added.stop(RELEASED_MEANWHILE));
            }
            let Some(block) = machine.hold_block(chunk) else {
                let hr = code(E_OUTOFMEMORY);
                return Ok(added.stop(format!("allocation failed hr={hr}")));
            };
            held.blocks.push(block);
            self.cpu_bytes.fetch_add(chunk, Ordering::AcqRel);
            self.cpu_blocks.fetch_add(1, Ordering::AcqRel);
            added.piece(chunk);
        }
        Ok(added)
    }

    /// Lets go of everything. `why` is for the log.
    fn release(&self, why: &str, machine: &dyn Machine) -> Result<String, i32> {
        self.generation.fetch_add(1, Ordering::AcqRel);
        let mut held = self.held();
        let (blocks, probe) = (std::mem::take(&mut held.blocks), held.probe.take());
        let cpu = self.cpu_bytes.swap(0, Ordering::AcqRel);
        let gpu = self.gpu_bytes.swap(0, Ordering::AcqRel);
        self.cpu_blocks.store(0, Ordering::Release);
        drop(held);
        let count = blocks.len();
        drop((blocks, probe));
        let line = format!(
            "released cpu {} in {count} blocks · gpu {} ({why})",
            mib(cpu),
            mib(gpu)
        );
        machine.log(&format!("Memory pressure: {line}"));
        Ok(format!(
            "{line}\nApp memory: {}\n",
            of_limit(&machine.app_memory()?)
        ))
    }

    /// While anything is held, the app's own growth must not run it into its limit.
    fn begin_watch(&self, machine: &dyn Machine) {
        let mut held = self.held();
        if self.held_bytes() > 0 && !held.is_watched {
            held.is_watched = true;
            machine.watch_pressure();
        }
    }

    /// Lets go of everything once the app comes too near its limit. False: there is nothing to watch any more.
    pub fn look(&self, machine: &dyn Machine) -> bool {
        let mut held = self.held();
        held.is_watched = self.held_bytes() > 0;
        if !held.is_watched {
            return false;
        }
        drop(held);
        match machine.app_memory() {
            Ok(memory) if must_shed(&memory) => {
                let (usage, limit) = (mib(memory.usage), mib(memory.limit));
                let near = plan::SHED / MIB;
                let why = format!("App memory {usage} came within {near} MiB of the {limit} limit");
                _ = self.release(&why, machine);
            }
            Ok(_) => {}
            Err(hresult) => machine.log(&format!(
                "Memory pressure: watch failed hr={}",
                code(hresult)
            )),
        }
        true
    }

    // ---- What the system says

    /// The app is at another level of its memory.
    pub fn level_changes(&self, is_up: bool, machine: &dyn Machine) {
        let Some(memory) = read_for_event(machine) else {
            return;
        };
        let detail = events::level(is_up, &memory, self.held_bytes());
        self.note(events::Kind::of_level(is_up), &detail, machine);
        if memory.is_over_limit() && self.held_bytes() > 0 {
            _ = self.release("platform level OverLimit", machine);
        }
    }

    /// Just before the limit changes, as when the app goes to the background: over the new one it may be ended.
    pub fn limit_changes(&self, from: u64, to: u64, machine: &dyn Machine) {
        let Some(memory) = read_for_event(machine) else {
            return;
        };
        let held = self.held_bytes();
        let detail = events::limit(from, to, &memory, held);
        self.note(events::Kind::Limit, &detail, machine);
        if held > 0 && is_above_ceiling(memory.usage, to) {
            _ = self.release(&format!("limit changing to {}", mib(to)), machine);
        }
    }

    fn note(&self, kind: events::Kind, detail: &str, machine: &dyn Machine) {
        self.events.add(kind, detail, machine.now_ms());
        machine.log(&format!("Memory event: {detail}"));
    }
}

fn read_for_event(machine: &dyn Machine) -> Option<AppMemory> {
    let memory = machine.app_memory();
    memory
        .map_err(|hresult| {
            machine.log(&format!("Memory event: read failed hr={}", code(hresult)));
        })
        .ok()
}

/// From the debug server's beginning on. `watches`: the system tells of its levels and limits from now on, or why not.
pub fn log_watching(watches: Result<(), i32>, machine: &dyn Machine) {
    let line = match watches.and_then(|()| machine.app_memory()) {
        Ok(memory) => format!(
            "watching level and limit; now level {} at {} of {}",
            memory.level_name(),
            mib(memory.usage),
            mib(memory.limit)
        ),
        Err(hresult) => format!("unavailable hr={}", code(hresult)),
    };
    machine.log(&format!("Memory events: {line}"));
}

pub fn answer(request: &Request, around: &impl Around) -> Answer {
    let media = around.media();
    let (pressure, machine) = (media.pressure(), media.machine());
    let failed = |hresult| Answer::failed(hresult);
    if request.method == "GET" {
        if !request.query.is_empty() {
            return Answer::bad(USAGE);
        }
        return pressure.status(machine).map_or_else(failed, Answer::ok);
    }
    let Some(size) = plan::read(&request.query) else {
        return Answer::bad(USAGE);
    };
    // A release waits for nobody: it stops a request that is at work.
    let Some(size) = size else {
        let released = pressure.release("request", machine);
        return released.map_or_else(failed, Answer::ok);
    };
    let Some(_probing) = media.probes().begin() else {
        return Answer::conflict("a probe or another pressure request is running\n");
    };
    pressure.add(size, machine).unwrap_or_else(failed)
}
