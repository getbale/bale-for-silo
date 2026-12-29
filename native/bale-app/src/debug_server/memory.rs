//! `mem`: what the app holds and who has it.

mod ledger;

use std::fmt::Write as _;

use bale_core::dotnet::format_fixed;

pub use self::ledger::Entry;
use super::Around;
use super::answer::Answer;
use super::media::Media;
use super::memory_split::{self, Parts};
use super::request::Request;

const PEAKS_USAGE: &str = "usage: POST /mem?action=peaks-reset\n";
pub fn mib(bytes: u64) -> String {
    signed_mib(bytes as f64)
}

fn signed_mib(bytes: f64) -> String {
    format!("{} MiB", format_fixed(bytes / (1024.0 * 1024.0), 1))
}

/// The app's memory as the system counts it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AppMemory {
    pub usage: u64,
    pub limit: u64,
    /// `AppMemoryUsageLevel`.
    pub level: i32,
}

impl AppMemory {
    #[cfg(test)]
    pub fn of(usage: u64, limit: u64) -> Self {
        let level = 0;
        Self {
            usage,
            limit,
            level,
        }
    }

    pub fn is_over_limit(&self) -> bool {
        self.level == 3
    }

    pub fn level_name(&self) -> String {
        match self.level {
            0 => "Low".to_owned(),
            1 => "Medium".to_owned(),
            2 => "High".to_owned(),
            3 => "OverLimit".to_owned(),
            other => other.to_string(),
        }
    }
}

/// The Xbox's own count: of what is general and of what is the graphics' alone, how much is used and how much there is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct XboxMemory {
    pub general: (u64, u64),
    pub graphics: (u64, u64),
}

impl XboxMemory {
    pub fn describe(&self) -> String {
        let of = |(used, limit): (u64, u64)| {
            let used = format_fixed(used as f64 / 1_048_576.0, 1);
            format!("{used} of {}", mib(limit))
        };
        let (general, graphics) = (self.general, self.graphics);
        let total = (general.0 + graphics.0, general.1 + graphics.1);
        format!(
            "general {} · graphics {} · total {}",
            of(general),
            of(graphics),
            of(total)
        )
    }
}

pub fn describe_xbox(read: Result<XboxMemory, i32>) -> String {
    read.map_or_else(
        |hresult| format!("unavailable (0x{hresult:08X})"),
        |memory| memory.describe(),
    )
}

/// What Bale's libraries count of their own. None: not to be had.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    /// Devices of films that were watched, and those of them that are really gone.
    pub devices: (u64, u64),
    pub handles: Option<u32>,
    /// How often what no film uses was given back.
    pub idle_releases: u32,
    /// How often bale_gpu's devices were trimmed, and how many there are.
    pub trimmed: Option<(u64, u32)>,
    pub is_rav1g_warm: bool,
    /// What the heaps of these hold: Bale's own library, bale_gpu and FFmpeg.
    pub core: Option<u64>,
    pub gpu: Option<u64>,
    pub ffmpeg: Option<u64>,
}

pub fn answer(request: &Request, around: &impl Around) -> Answer {
    let (query, media) = (&request.query, around.media());
    if request.method == "POST" {
        if query.len() != 1 || query.get("action") != Some("peaks-reset") {
            return Answer::bad(PEAKS_USAGE);
        }
        return Answer::ok(if media.reset_gpu_peaks() {
            "GPU ledger: peaks reset to current bytes\n"
        } else {
            ledger::UNAVAILABLE
        });
    }
    if !query.is_empty() {
        return Answer::bad("mem takes no arguments\n");
    }
    describe(media)
}

fn describe(media: &dyn Media) -> Answer {
    let mut text = String::new();
    let machine = media.machine();
    let memory = machine.app_memory();
    match &memory {
        Ok(memory) => {
            _ = writeln!(
                text,
                "App memory: {} of {} · level {}\nMemory pressure: {}",
                mib(memory.usage),
                mib(memory.limit),
                memory.level_name(),
                media.pressure().describe(memory)
            );
        }
        Err(hresult) => _ = writeln!(text, "App memory: unavailable (0x{hresult:08X})"),
    }
    let events = media.pressure().describe_events(machine.now_ms());
    let counts = media.memory_counts();
    _ = writeln!(text, "Memory events: {events}");
    write_counts(&mut text, &counts, media.xbox_memory());

    let entries = media.gpu_ledger();
    let video = entries.as_deref().map(ledger::counted);
    let parts = Parts {
        total: memory.ok().map(|memory| memory.usage),
        video,
        ffmpeg: counts.ffmpeg,
        core: counts.core,
        gpu: counts.gpu,
        rav1g: None,
        artwork: None,
    };
    _ = writeln!(
        text,
        "{}\n{}",
        memory_split::describe(&parts),
        memory_split::describe_heaps(counts.core, counts.gpu, None)
    );
    // Read again: the ledger is of now.
    let now = machine.app_memory().ok().map(|memory| memory.usage);
    text.push_str(&ledger::describe(entries.as_deref(), now));
    Answer::ok(text)
}

fn write_counts(text: &mut String, counts: &Counts, xbox: Result<XboxMemory, i32>) {
    let (watched, gone) = counts.devices;
    let handles = counts.handles.map(|count| count.to_string());
    let films = counts.trimmed.map(|(trimmed, devices)| {
        let releases = counts.idle_releases;
        format!("idle releases={releases} trimmed={trimmed} owned D3D11={devices}")
    });
    let or_not = |value: Option<String>| value.unwrap_or_else(|| "unavailable".to_owned());
    let warm = if counts.is_rav1g_warm {
        "requested"
    } else {
        "not-requested"
    };
    _ = writeln!(
        text,
        "D3D11 devices: watched {watched} destroyed {gone} alive {}\nHandles: {}\nXbox memory: {}\nPlayback resources: {}\n\
         rav1g-prewarm={warm}",
        watched.saturating_sub(gone),
        or_not(handles),
        describe_xbox(xbox),
        or_not(films)
    );
}
