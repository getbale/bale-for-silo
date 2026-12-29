//! `memprobe` (docs/player-plan.md): how much memory this program really gets. It takes more step by step, each page written
//! once, until the next step wouldn't fit below the app's limit, and gives all of it back. What the program lost for good without
//! any count of its own knowing shows as less than before.

use std::ops::ControlFlow;

use bale_core::dotnet::format_fixed;

use super::Around;
use super::answer::Answer;
use super::memory::AppMemory;
use super::memory_pressure::{Graphics, MIB, Machine, Pressure, Step};
use super::request::{Query, Request, whole};

const USAGE: &str = "usage: GET /memprobe?mode=cpu|d3d11|d3d12|mixed&step=100&max=3400[&cpu=1000] (MiB; step/max 1-4096, step<=max; GPU \
                     max>=128; cpu 0-4096, mixed only)\n";
const MOST_MIB: u64 = 4096;
/// The first step on the GPU makes two textures of 64 MiB, between which it measures a copy.
const FIRST_PAIR: u64 = 128;
/// Memory that must be fetched from elsewhere takes much longer than the first copy.
const SLOWER: f64 = 5.0;
const E_OUTOFMEMORY: &str = "0x8007000E";
/// It took as much as it was to.
const ALL: &str = "max";
const NEAR_LIMIT: &str = "app-limit";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Cpu,
    Gpu(Graphics),
    /// The program's own memory first, and textures beside it.
    Mixed,
}

/// Sizes in MiB.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Plan {
    mode: Mode,
    step: u64,
    max: u64,
    /// The program's own memory before the textures.
    cpu: u64,
}

impl Mode {
    fn read(name: &str) -> Option<Self> {
        Some(match name {
            "cpu" => Self::Cpu,
            "d3d11" => Self::Gpu(Graphics::D3d11),
            "d3d12" => Self::Gpu(Graphics::D3d12),
            "mixed" => Self::Mixed,
            _ => return None,
        })
    }

    fn name(self) -> &'static str {
        match self {
            Self::Cpu => "cpu",
            Self::Gpu(Graphics::D3d11) => "d3d11",
            Self::Gpu(Graphics::D3d12) => "d3d12",
            Self::Mixed => "mixed",
        }
    }

    fn graphics(self) -> Option<Graphics> {
        match self {
            Self::Cpu => None,
            Self::Gpu(graphics) => Some(graphics),
            Self::Mixed => Some(Graphics::D3d11),
        }
    }
}

impl Plan {
    fn read(query: &Query) -> Option<Self> {
        if !query.has_only(&["mode", "step", "max", "cpu"]) {
            return None;
        }
        let mode = Mode::read(query.get("mode")?)?;
        let own = if mode == Mode::Mixed { "1000" } else { "0" };
        let plan = Self {
            mode,
            step: size(query.get("step").unwrap_or("100"), 1)?,
            max: size(query.get("max").unwrap_or("3400"), 1)?,
            cpu: size(query.get("cpu").unwrap_or(own), 0)?,
        };
        let fits_mode = match mode {
            Mode::Cpu => query.get("cpu").is_none(),
            Mode::Gpu(_) => query.get("cpu").is_none() && plan.max >= FIRST_PAIR,
            Mode::Mixed => plan.max >= FIRST_PAIR,
        };
        (fits_mode && plan.step <= plan.max).then_some(plan)
    }

    /// How much of the program's own memory it takes.
    fn blocks(self) -> u64 {
        if self.mode == Mode::Cpu {
            self.max
        } else {
            self.cpu
        }
    }
}

fn size(text: &str, least: u64) -> Option<u64> {
    let is_short = (1..=4).contains(&text.len());
    whole(text).filter(|mib| is_short && (least..=MOST_MIB).contains(mib))
}

fn mib(bytes: u64) -> String {
    format_fixed(bytes as f64 / MIB as f64, 1)
}

fn describe(memory: &AppMemory) -> String {
    format!(
        "app_mib={} limit_mib={} level={}",
        mib(memory.usage),
        mib(memory.limit),
        memory.level_name()
    )
}

/// The next step would bring the app to its limit.
fn is_near_limit(memory: &AppMemory, step: u64) -> bool {
    memory.usage >= memory.limit || step >= memory.limit - memory.usage
}

fn is_much_slower(first: f64, now: f64) -> bool {
    first.is_finite() && first > 0.0 && now.is_finite() && now > first * SLOWER
}

/// Why it stopped.
type Stop = String;

struct Probing<'a> {
    machine: &'a dyn Machine,
    pressure: &'a Pressure,
    /// What the system had said before.
    before: (u32, u32),
    report: String,
    plan: Plan,
}

impl<'a> Probing<'a> {
    fn new(plan: Plan, machine: &'a dyn Machine, pressure: &'a Pressure) -> Self {
        Self {
            machine,
            pressure,
            before: pressure.limits_and_rises(),
            report: String::new(),
            plan,
        }
    }

    /// Into the log at once: a program that the system ends leaves its last reading there.
    fn line(&mut self, line: &str) {
        self.machine.log(line);
        self.report.push_str(line);
        self.report.push('\n');
    }

    fn events(&self) -> String {
        let (limits, rises) = self.pressure.limits_and_rises();
        let (limits_before, rises_before) = self.before;
        format!(
            "limit_changes={} usage_increased={}",
            limits.wrapping_sub(limits_before),
            rises.wrapping_sub(rises_before)
        )
    }

    fn memory(&self) -> Result<AppMemory, Stop> {
        let read = self.machine.app_memory();
        read.map_err(|hresult| format!("error hr=0x{hresult:08X}"))
    }

    fn run(mut self) -> String {
        let mut held = Vec::new();
        let stop = self.take(&mut held).err();
        let stop = stop.unwrap_or_else(|| ALL.to_owned());
        self.line(&format!("STOP reason={stop} {}", self.events()));
        drop(held);
        let after = match self.machine.app_memory() {
            Ok(memory) => describe(&memory),
            Err(hresult) => format!("app_memory_hr=0x{hresult:08X}"),
        };
        self.line(&format!("freed cpu_mib=0 gpu_mib=0 {after}"));
        self.report
    }

    /// What it takes stays in `held`, the textures of the GPU but for as long as they are counted.
    fn take(&mut self, held: &mut Vec<Box<dyn Send>>) -> Result<(), Stop> {
        let Plan { step, max, cpu, .. } = self.plan;
        let graphics = self.plan.mode.graphics();
        let (copy, working) = graphics.map_or((0, 0), |_| (64, FIRST_PAIR));
        let memory = describe(&self.memory()?);
        let mode = self.plan.mode.name();
        self.line(&format!(
            "memprobe mode={mode} step_mib={step} max_mib={max} cpu_mib={cpu} copy_mib={copy} working_mib={working} \
             ledger=excluded {memory}"
        ));
        self.take_blocks(held)?;
        graphics.map_or(Ok(()), |graphics| self.take_textures(graphics))
    }

    fn take_blocks(&mut self, held: &mut Vec<Box<dyn Send>>) -> Result<(), Stop> {
        let (step, all) = (self.plan.step, self.plan.blocks());
        let (mut taken, mut index) = (0, 0);
        while taken < all {
            if is_near_limit(&self.memory()?, step * MIB) {
                return Err(NEAR_LIMIT.to_owned());
            }
            let begun = self.machine.now_ms();
            let more = step.min(all - taken);
            let block = self.machine.hold_block(more * MIB);
            let took = self.machine.now_ms() - begun;
            index += 1;
            let has_failed = block.is_none();
            if let Some(block) = block {
                held.push(block);
                taken += more;
            }
            let memory = describe(&self.memory()?);
            let failure = if has_failed {
                format!(" allocation_hr={E_OUTOFMEMORY}")
            } else {
                String::new()
            };
            self.line(&format!(
                "step={index} phase=cpu cpu_mib={taken}.0 {memory} step_ms={took}{failure} {}",
                self.events()
            ));
            if has_failed {
                return Err("cpu-allocation".to_owned());
            }
        }
        Ok(())
    }

    fn take_textures(&mut self, graphics: Graphics) -> Result<(), Stop> {
        let (step, max) = (self.plan.step * MIB, self.plan.max * MIB);
        if is_near_limit(&self.memory()?, step.max(FIRST_PAIR * MIB)) {
            return Err(NEAR_LIMIT.to_owned());
        }
        let probe = self.machine.open_probe(graphics);
        let mut probe = probe.map_err(|hresult| format!("error hr=0x{hresult:08X}"))?;
        let (mut taken, mut first_copy) = (0, None);
        for index in 0.. {
            if is_near_limit(&self.memory()?, step) {
                return Err(NEAR_LIMIT.to_owned());
            }
            // The first row is what it needs for itself.
            let more = if taken == 0 { 0 } else { step.min(max - taken) };
            let begun = self.machine.now_ms();
            let went = probe.step(more);
            let took = self.machine.now_ms() - begun;
            taken = went.bytes;
            self.tell_texture(index, &went, took)?;
            let first = *first_copy.get_or_insert(went.copy_ms);
            if let ControlFlow::Break(stop) = judge(&went, first) {
                return Err(stop);
            }
            if taken >= max {
                break;
            }
        }
        Ok(())
    }

    fn tell_texture(&mut self, index: u32, went: &Step, took: u64) -> Result<(), Stop> {
        let memory = describe(&self.memory()?);
        self.line(&format!(
            "step={index} phase=gpu cpu_mib={}.0 {went} {memory} step_ms={took} hr=0x{:08X} stage={} {}",
            self.plan.cpu,
            went.hresult,
            went.stage,
            self.events()
        ));
        Ok(())
    }
}

/// Whether to go on after this step.
fn judge(went: &Step, first_copy: f64) -> ControlFlow<Stop> {
    ControlFlow::Break(if went.removed < 0 {
        "device-removed".to_owned()
    } else if went.hresult < 0 {
        format!("gpu-failure stage={} hr=0x{:08X}", went.stage, went.hresult)
    } else if is_much_slower(first_copy, went.copy_ms) {
        "copy-jump>5x".to_owned()
    } else {
        return ControlFlow::Continue(());
    })
}

pub fn answer(request: &Request, around: &impl Around) -> Answer {
    let Some(plan) = Plan::read(&request.query) else {
        return Answer::bad(USAGE);
    };
    let media = around.media();
    let pressure = media.pressure();
    // What it holds would shift every reading, and go halfway through.
    if pressure.held_bytes() > 0 {
        return Answer::conflict("memory pressure is held; run mem pressure release first\n");
    }
    let Some(_probing) = media.probes().begin() else {
        return Answer::conflict("a probe is already running\n");
    };
    match around.screen(false) {
        Err(refused) => refused,
        Ok(screen) if screen.player.is_some() => Answer::conflict("leave the player first\n"),
        Ok(_) => Answer::ok(Probing::new(plan, media.machine(), pressure).run()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(pairs: &[(&str, &str)]) -> Option<Plan> {
        Plan::read(&Query::of(pairs))
    }

    #[test]
    fn sizes_have_defaults_and_bounds() {
        for (name, cpu) in [("cpu", 0), ("d3d11", 0), ("d3d12", 0), ("mixed", 1000)] {
            let mode = Mode::read(name).unwrap();
            assert_eq!(mode.name(), name);
            let plan = |step, max, cpu| {
                let plan = Plan {
                    mode,
                    step,
                    max,
                    cpu,
                };
                Some(plan)
            };
            assert_eq!(read(&[("mode", name)]), plan(100, 3400, cpu));
            let mut pairs = vec![("mode", name), ("step", "0001"), ("max", "4096")];
            if name == "mixed" {
                pairs.push(("cpu", "0"));
            }
            assert_eq!(read(&pairs), plan(1, 4096, 0));
        }
    }

    #[test]
    fn what_does_not_go_together_is_refused() {
        let slips: [&[(&str, &str)]; 12] = [
            &[],
            &[("mode", "")],
            &[("mode", "CPU")],
            &[("mode", "gpu")],
            &[("step", "100")],
            &[("mode", "cpu"), ("extra", "1")],
            &[("mode", "cpu"), ("step", "0")],
            &[("mode", "cpu"), ("step", "101"), ("max", "100")],
            &[("mode", "d3d11"), ("step", "1"), ("max", "127")],
            &[("mode", "d3d12"), ("max", "128"), ("cpu", "0")],
            &[("mode", "cpu"), ("cpu", "1000")],
            &[("mode", "mixed"), ("cpu", "4097")],
        ];
        for slip in slips {
            assert_eq!(read(slip), None, "{slip:?}");
        }
        for key in ["step", "max", "cpu"] {
            for value in [
                "", "-1", "+1", " 1", "1 ", "1.0", "1,0", "1e2", "0x10", "4097", "00001",
            ] {
                assert_eq!(
                    read(&[("mode", "mixed"), (key, value)]),
                    None,
                    "{key}={value}"
                );
            }
        }
    }

    #[test]
    fn a_step_stays_free_below_the_limit() {
        let near =
            |usage, limit, step| is_near_limit(&AppMemory::of(usage * MIB, limit * MIB), step);
        assert!(!near(100, 201, 100 * MIB));
        assert!(near(100, 200, 100 * MIB));
        assert!(near(201, 200, 100 * MIB));
        assert!(near(0, 0, 1));
        assert!(!is_near_limit(&AppMemory::of(0, u64::MAX), 1));
    }

    #[test]
    fn a_copy_that_takes_much_longer_ends_it() {
        assert!(is_much_slower(2.0, 10.001));
        for (first, now) in [
            (2.0, 10.0),
            (0.0, 1.0),
            (f64::NAN, 10.0),
            (1.0, f64::NAN),
            (1.0, f64::INFINITY),
            (-1.0, 10.0),
        ] {
            assert!(!is_much_slower(first, now), "{first} {now}");
        }
        let step = |hresult, removed, copy_ms| Step {
            hresult,
            removed,
            copy_ms,
            stage: 3,
            ..Step::default()
        };
        let stop = |step: Step| match judge(&step, 1.0) {
            ControlFlow::Break(stop) => stop,
            ControlFlow::Continue(()) => String::new(),
        };
        assert_eq!(stop(step(0, 0, 2.0)), "");
        assert_eq!(stop(step(0, 0, 5.5)), "copy-jump>5x");
        assert_eq!(stop(step(-1, -2, 1.0)), "device-removed");
        let failed = 0x8007_000E_u32.cast_signed();
        assert_eq!(
            stop(step(failed, 0, 1.0)),
            "gpu-failure stage=3 hr=0x8007000E"
        );
    }
}
