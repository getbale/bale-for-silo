//! Taking memory and letting go of it, on a machine that only counts.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, AtomicU64};

use super::*;
use crate::debug_server::answer::{CONFLICT, FAILED, OK};

/// Its app has 468 MiB of its own.
const OWN: u64 = 468 * MIB;

#[derive(Default)]
pub struct FakeMachine {
    /// What was taken from it and not given back.
    taken: Arc<AtomicU64>,
    /// What else the app has by now.
    pub grows: Cell<u64>,
    /// None: 3328 MiB.
    pub limit: Cell<Option<u64>>,
    pub level: Cell<i32>,
    /// The memory can't be read.
    pub fails: Cell<bool>,
    pub log: RefCell<Vec<String>>,
    /// Allocations that succeed. None: all.
    blocks_left: Cell<Option<u32>>,
    has_no_probe: Cell<bool>,
    /// Its step of this number fails.
    fails_at: Cell<Option<u32>>,
    watches: Cell<u32>,
    clock: Cell<u64>,
    /// Done before the memory is read the next time but one.
    meanwhile: RefCell<Option<Rc<dyn Fn()>>>,
}

struct Block(Arc<AtomicU64>, u64);

impl Drop for Block {
    fn drop(&mut self) {
        self.0.fetch_sub(self.1, Ordering::Relaxed);
    }
}

struct FakeProbe {
    textures: Vec<Block>,
    taken: Arc<AtomicU64>,
    steps: AtomicU32,
    fails_at: Option<u32>,
}

impl Probe for FakeProbe {
    fn step(&mut self, bytes: u64) -> Step {
        let step = self.steps.fetch_add(1, Ordering::Relaxed) + 1;
        let is_broken = self.fails_at == Some(step);
        let adds = if step == 1 { 128 * MIB } else { bytes };
        self.taken.fetch_add(adds, Ordering::Relaxed);
        self.textures.push(Block(Arc::clone(&self.taken), adds));
        Step {
            hresult: if is_broken { E_OUTOFMEMORY } else { 0 },
            stage: if is_broken { 3 } else { 0 },
            bytes: self.textures.iter().map(|Block(_, bytes)| bytes).sum(),
            ..Step::default()
        }
    }
}

impl Machine for FakeMachine {
    fn log(&self, line: &str) {
        self.log.borrow_mut().push(line.to_owned());
    }

    fn now_ms(&self) -> u64 {
        self.clock.set(self.clock.get() + 5);
        self.clock.get()
    }

    fn app_memory(&self) -> Result<AppMemory, i32> {
        if self.fails.get() {
            return Err(0x8000_4005_u32.cast_signed());
        }
        let usage = OWN + self.grows.get() + self.taken.load(Ordering::Relaxed);
        let memory = AppMemory {
            usage,
            limit: self.limit.get().unwrap_or(3328 * MIB),
            level: self.level.get(),
        };
        let meanwhile = self.meanwhile.borrow_mut().take();
        if let Some(meanwhile) = meanwhile {
            meanwhile();
        }
        Ok(memory)
    }

    fn hold_block(&self, bytes: u64) -> Option<Box<dyn Send>> {
        if let Some(left) = self.blocks_left.get() {
            self.blocks_left.set(Some(left.checked_sub(1)?));
        }
        self.taken.fetch_add(bytes, Ordering::Relaxed);
        Some(Box::new(Block(Arc::clone(&self.taken), bytes)))
    }

    fn open_probe(&self, _: Graphics) -> Result<Box<dyn Probe>, i32> {
        if self.has_no_probe.get() {
            return Err(0x8007_007F_u32.cast_signed());
        }
        Ok(Box::new(FakeProbe {
            textures: Vec::new(),
            taken: Arc::clone(&self.taken),
            steps: AtomicU32::new(0),
            fails_at: self.fails_at.get(),
        }))
    }

    fn watch_pressure(&self) {
        self.watches.set(self.watches.get() + 1);
    }
}

fn cpu(mib: u64) -> Size {
    let kind = Kind::Cpu;
    Size { kind, mib }
}

fn gpu(mib: u64) -> Size {
    let kind = Kind::Gpu;
    Size { kind, mib }
}

fn add(pressure: &Pressure, size: Size, machine: &FakeMachine) -> (String, String) {
    let answer = pressure.add(size, machine).unwrap();
    let (status, text) = answer.read();
    (status.to_owned(), text.to_owned())
}

fn said(status: &str, text: &str) -> (String, String) {
    (status.to_owned(), text.to_owned())
}

/// The probe's line with so much on it. The driver has no numbers here.
fn measured(mib: u64) -> Step {
    Step {
        bytes: mib * MIB,
        ..Step::default()
    }
}

#[test]
fn native_memory_is_held_until_it_is_released() {
    let (pressure, machine) = (Pressure::default(), FakeMachine::default());
    let held = "held 100.0 MiB (cpu 100.0 MiB in 2 blocks · gpu 0.0 MiB) · App memory without it 468.0 MiB · ceiling 3128.0 MiB \
                (limit - 200 MiB) · room 2560.0 MiB";
    assert_eq!(
        add(&pressure, cpu(100), &machine),
        said(
            OK,
            &format!(
                "cpu +100.0 MiB in 2 chunks (5 ms)\nMemory pressure: {held}\nApp memory: 568.0 MiB of 3328.0 MiB · level Low\n"
            )
        )
    );
    let line = format!(
        "Memory pressure: cpu +100.0 MiB in 2 chunks (5 ms); {held}; App memory 568.0 MiB level Low"
    );
    assert_eq!(*machine.log.borrow(), [line]);
    assert_eq!(pressure.held_bytes(), 100 * MIB);
    assert_eq!(
        pressure.status(&machine).unwrap(),
        format!(
            "Memory pressure: {held}\nApp memory: 568.0 MiB of 3328.0 MiB · level Low\nMemory events: increased=0 decreased=0 \
             limit-changing=0\n"
        )
    );
    // The next adds to it, and is watched already.
    add(&pressure, cpu(1), &machine);
    assert_eq!(machine.watches.get(), 1);

    let released = "released cpu 101.0 MiB in 3 blocks · gpu 0.0 MiB (request)";
    assert_eq!(
        pressure.release("request", &machine).unwrap(),
        format!("{released}\nApp memory: 468.0 MiB of 3328.0 MiB · level Low\n")
    );
    let line = format!("Memory pressure: {released}");
    assert_eq!(machine.log.borrow().last(), Some(&line));
    assert_eq!(pressure.held_bytes(), 0);
}

#[test]
fn what_would_cross_the_ceiling_is_refused_or_ends_early() {
    let (pressure, machine) = (Pressure::default(), FakeMachine::default());
    let (status, refusal) = add(&pressure, cpu(2661), &machine);
    assert_eq!(status, CONFLICT);
    assert!(refusal.starts_with("refused: +2661 MiB would take App memory from 468.0 MiB"));
    let line = format!("Memory pressure: {}", refusal.trim_end());
    assert_eq!(*machine.log.borrow(), [line]);
    assert_eq!((pressure.held_bytes(), machine.watches.get()), (0, 0));

    // The app itself grows once the request was let in.
    let grown = machine.limit.get();
    assert_eq!(grown, None);
    let machine = Rc::new(machine);
    let growing = Rc::downgrade(&machine);
    *machine.meanwhile.borrow_mut() = Some(Rc::new(move || {
        growing.upgrade().unwrap().grows.set(2500 * MIB);
    }));
    let (status, text) = add(&pressure, cpu(200), &machine);
    assert_eq!(status, OK);
    let begins = "cpu +128.0 MiB in 2 chunks (5 ms); stopped early: the next chunk would cross the ceiling\n";
    assert!(text.starts_with(begins), "{text}");
}

#[test]
fn no_memory_ends_a_request() {
    let (pressure, machine) = (Pressure::default(), FakeMachine::default());
    machine.blocks_left.set(Some(1));
    let (_, text) = add(&pressure, cpu(192), &machine);
    let begins =
        "cpu +64.0 MiB in 1 chunks (5 ms); stopped early: allocation failed hr=0x8007000E\n";
    assert!(text.starts_with(begins), "{text}");
    assert_eq!(machine.watches.get(), 1);
}

#[test]
fn textures_are_a_probes() {
    let (pressure, machine) = (Pressure::default(), FakeMachine::default());
    let (status, refusal) = add(&pressure, gpu(127), &machine);
    assert_eq!(status, CONFLICT);
    assert!(refusal.starts_with("refused: the first gpu request must be at least 128 MiB"));
    let (_, text) = add(&pressure, gpu(200), &machine);
    let begins = format!(
        "gpu +200.0 MiB in 3 steps (5 ms)\ngpu: {}\nMemory pressure: held 200.0 MiB (cpu 0.0 MiB in 0 blocks · gpu 200.0 MiB)",
        measured(200)
    );
    assert!(text.starts_with(&begins), "{text}");
    // The same probe goes on.
    let (_, text) = add(&pressure, gpu(64), &machine);
    let begins = format!(
        "gpu +64.0 MiB in 1 steps (5 ms)\ngpu: {}\nMemory pressure: held 264.0 MiB",
        measured(264)
    );
    assert!(text.starts_with(&begins), "{text}");
    let released = pressure.release("request", &machine).unwrap();
    assert!(released.starts_with("released cpu 0.0 MiB in 0 blocks · gpu 264.0 MiB (request)\n"));
    assert_eq!(machine.app_memory().unwrap().usage, OWN);
}

#[test]
fn a_probe_that_fails_goes_with_all_it_holds() {
    let (pressure, machine) = (Pressure::default(), FakeMachine::default());
    machine.fails_at.set(Some(2));
    let (status, text) = add(&pressure, gpu(256), &machine);
    assert_eq!(status, OK);
    let begins = format!(
        "gpu +128.0 MiB in 1 steps (5 ms); stopped early: gpu step failed hr=0x8007000E stage=3 removed=0x00000000; all gpu \
         pressure released\ngpu: {}\nMemory pressure: held 0.0 MiB",
        measured(192)
    );
    assert!(text.starts_with(&begins), "{text}");
    assert_eq!(machine.app_memory().unwrap().usage, OWN);
    // The next one is fresh again.
    assert_eq!(add(&pressure, gpu(64), &machine).0, CONFLICT);

    machine.has_no_probe.set(true);
    let hr = "0x8007007F";
    let text = format!("gpu pressure unavailable: no bale_gpu memprobe D3D11 device (hr={hr})\n");
    assert_eq!(add(&pressure, gpu(128), &machine), said(FAILED, &text));
    let line = format!("Memory pressure: gpu unavailable hr={hr}");
    assert_eq!(machine.log.borrow().last(), Some(&line));
}

#[test]
fn a_release_stops_a_request_that_is_at_work() {
    for size in [cpu(256), gpu(256)] {
        let (pressure, machine) = (
            Rc::new(Pressure::default()),
            Rc::new(FakeMachine::default()),
        );
        let (letting_go, on) = (Rc::downgrade(&pressure), Rc::downgrade(&machine));
        *machine.meanwhile.borrow_mut() = Some(Rc::new(move || {
            let (pressure, machine) = (letting_go.upgrade().unwrap(), on.upgrade().unwrap());
            pressure.release("request", &*machine).unwrap();
        }));
        let (_, text) = add(&pressure, size, &machine);
        assert!(text.contains(" +0.0 MiB in 0 "), "{text}");
        assert!(
            text.contains("; stopped early: released meanwhile\n"),
            "{text}"
        );
        assert_eq!((pressure.held_bytes(), machine.watches.get()), (0, 0));
    }
}

#[test]
fn the_watch_lets_go_near_the_limit_and_ends_with_nothing_held() {
    let (pressure, machine) = (Pressure::default(), FakeMachine::default());
    assert!(!pressure.look(&machine));
    add(&pressure, cpu(2560), &machine);
    assert!(pressure.look(&machine));
    assert_eq!(pressure.held_bytes(), 2560 * MIB);
    machine.fails.set(true);
    assert!(pressure.look(&machine));
    let line = "Memory pressure: watch failed hr=0x80004005";
    assert_eq!(machine.log.borrow().last().unwrap(), line);
    machine.fails.set(false);
    machine.grows.set(210 * MIB);
    assert!(pressure.look(&machine));
    assert_eq!(
        machine.log.borrow().last().unwrap(),
        "Memory pressure: released cpu 2560.0 MiB in 40 blocks · gpu 0.0 MiB (App memory 3238.0 MiB came within 100 MiB of the \
         3328.0 MiB limit)"
    );
    assert!(!pressure.look(&machine));
    // What is held after that is watched anew.
    machine.grows.set(0);
    add(&pressure, cpu(1), &machine);
    assert_eq!(machine.watches.get(), 2);
}

#[test]
fn the_systems_events_are_told_and_can_let_go() {
    let (pressure, machine) = (Pressure::default(), FakeMachine::default());
    let last = || machine.log.borrow().last().unwrap().clone();
    log_watching(Ok(()), &machine);
    assert_eq!(
        last(),
        "Memory events: watching level and limit; now level Low at 468.0 MiB of 3328.0 MiB"
    );
    log_watching(Err(0x8007_0005_u32.cast_signed()), &machine);
    assert_eq!(last(), "Memory events: unavailable hr=0x80070005");

    add(&pressure, cpu(64), &machine);
    machine.level.set(1);
    pressure.level_changes(true, &machine);
    let detail = "usage increased to Medium at 532.0 MiB of 3328.0 MiB (pressure 64.0 MiB, without it 468.0 MiB)";
    assert_eq!(last(), format!("Memory event: {detail}"));
    assert!(
        pressure
            .describe_events(0)
            .contains(&format!("last: {detail}, "))
    );
    assert_eq!(pressure.held_bytes(), 64 * MIB);
    machine.level.set(3);
    pressure.level_changes(true, &machine);
    assert!(last().ends_with("(platform level OverLimit)"));
    assert_eq!(pressure.held_bytes(), 0);

    machine.level.set(0);
    add(&pressure, cpu(64), &machine);
    pressure.limit_changes(3328 * MIB, 3000 * MIB, &machine);
    assert!(
        last().starts_with("Memory event: limit changing 3328.0 MiB -> 3000.0 MiB at 532.0 MiB")
    );
    assert_eq!(pressure.held_bytes(), 64 * MIB);
    pressure.limit_changes(3328 * MIB, 256 * MIB, &machine);
    assert!(last().ends_with("(limit changing to 256.0 MiB)"));
    assert_eq!(pressure.held_bytes(), 0);
    let events = pressure.describe_events(0);
    assert!(events.starts_with("increased=2 decreased=0 limit-changing=2 · last: "));

    machine.fails.set(true);
    pressure.level_changes(false, &machine);
    assert_eq!(last(), "Memory event: read failed hr=0x80004005");
}
