//! The debug server's tools for films, sound and memory: what of them needs Windows.

use std::sync::LazyLock;

use bale_app::debug_server::answer::Answer;
use bale_app::debug_server::av1::Rav1gFound;
use bale_app::debug_server::decoder_log::DecoderLog;
use bale_app::debug_server::film_switches::FilmSwitches;
use bale_app::debug_server::media::Media;
use bale_app::debug_server::memory::{Counts, Entry, Managed, XboxMemory};
use bale_app::debug_server::memory_pressure::{Machine, Pressure};
use bale_app::debug_server::probe_gate::ProbeGate;
use bale_app::debug_server::threads::Thread;
use bale_app::debug_server::ui_delay::Delay;
use bale_app::player_host::debug::Settings;

use super::machine::{Here, PRESSURE};
use super::{Server, memory, threads};
use crate::console;
use crate::console::system::Av1Switches;

static FILMS: LazyLock<FilmSwitches> = LazyLock::new(FilmSwitches::default);
static DECODERS: DecoderLog = DecoderLog::new();
/// The host has probes too, which ask here.
pub static PROBES: ProbeGate = ProbeGate::new();

/// What is set here for an attempt that begins.
pub fn put_into(settings: &mut Settings) {
    FILMS.put_into(settings);
    settings.overrides.tone_map_words = tone_map_words();
}

/// `tonemap-debug` leaves its words where bale_gpu reads them.
fn tone_map_words() -> Vec<String> {
    let words = std::env::var("BALE_TONEMAP_DEBUG").unwrap_or_default();
    let words = words.split(',').filter(|word| !word.is_empty());
    words.map(str::to_owned).collect()
}

/// What is set of the AV1 decoder, for the next film and for the claims.
pub fn av1_switches() -> Av1Switches {
    FILMS.read(|set| Av1Switches {
        uses_rav1g: !set.uses_dav1d,
        claims_rav1g: set.av1_claim.max_height() == 2160,
    })
}

/// What the decoders say in FFmpeg's log.
pub fn decoder_log() -> &'static DecoderLog {
    &DECODERS
}

impl Media for Server {
    fn film_switches(&self) -> &FilmSwitches {
        &FILMS
    }

    fn decoder_log(&self) -> &DecoderLog {
        &DECODERS
    }

    fn wrapper(&self) -> String {
        let console = console::here();
        console.map_or_else(String::new, |console| console.wrapper().to_owned())
    }

    fn rav1g(&self) -> Rav1gFound {
        console::here().map_or_else(Rav1gFound::default, |console| Rav1gFound {
            is_packaged: console.has_rav1g(),
            is_usable: console.is_rav1g_usable(),
            detail: console.rav1g_detail().to_owned(),
        })
    }

    fn warm_rav1g(&self) {
        if let Some(console) = console::here() {
            console.warm_rav1g_now();
        }
    }

    fn probes(&self) -> &ProbeGate {
        &PROBES
    }

    fn machine(&self) -> &dyn Machine {
        &Here
    }

    fn pressure(&self) -> &Pressure {
        &PRESSURE
    }

    fn managed_memory(&self, collects: bool) -> Result<Option<Managed>, Answer> {
        memory::managed(self.host, collects)
    }

    fn xbox_memory(&self) -> Result<XboxMemory, i32> {
        memory::xbox()
    }

    fn memory_counts(&self) -> Counts {
        memory::counts()
    }

    fn gpu_ledger(&self) -> Option<Vec<Entry>> {
        memory::gpu_ledger()
    }

    fn reset_gpu_peaks(&self) -> bool {
        memory::reset_gpu_peaks()
    }

    fn threads(&self) -> Result<Vec<Thread>, String> {
        threads::threads()
    }

    fn process_ticks(&self) -> Option<u64> {
        threads::process_ticks()
    }

    fn ui_delays(&self, seconds: u64) -> Vec<Delay> {
        threads::ui_delays(&self.ui, seconds)
    }
}
