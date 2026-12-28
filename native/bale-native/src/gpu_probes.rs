//! What the debug server reads and tries in bale_gpu.dll. These functions are in a debug build's library only.

use std::ffi::c_void;

use bale_app::film_measures::{stage_timing, tone_map_peak};

use crate::gpu_layer::functions;

type Pointer = *mut c_void;

/// bale_gpu.dll's versions of what is called here.
pub const LEDGER_ABI: u32 = 1;
pub const MEMPROBE_ABI: u32 = 1;

functions! {
    /// What Bale's own libraries keep on the GPU.
    LedgerFunctions {
        bale_mem_snapshot: fn(*mut LedgerEntry, u32) -> u32;
        bale_mem_reset_peaks: fn();
        bale_mem_underflows: fn(u32) -> u64;
        bale_mem_account: fn(u32, i64, i32);
    }
}

functions! {
    /// How long the tone map's stage takes. Only a build with bale_gpu's feature `stage-timing` has them.
    TimingFunctions {
        bale_tonemap_debug_timing_enable: fn(u32) -> i32;
        bale_tonemap_debug_timing_read: fn(*mut stage_timing::Stats) -> i32;
    }
}

functions! {
    /// As above.
    BenchFunctions {
        bale_tonemap_debug_bench: fn(u32, *mut u8, u32) -> u32;
    }
}

functions! {
    PeakFunctions {
        bale_tonemap_peak_read: fn(*mut tone_map_peak::Info) -> i32;
    }
}

functions! {
    SubtitleEventFunctions {
        bale_sub_debug_bitmap_events: fn(u32, *mut u8, u32) -> u32;
    }
}

functions! {
    /// A device of its own that holds textures.
    MemprobeFunctions {
        bale_memprobe_create: fn(u32, Pointer, *mut Pointer) -> i32;
        bale_memprobe_step: fn(Pointer, u64, *mut ProbeSample) -> i32;
        bale_memprobe_destroy: fn(Pointer);
    }
}

functions! {
    /// What the library counts of itself.
    CountFunctions {
        bale_gpu_device_release_counts: fn(*mut u64, *mut u64);
        bale_gpu_debug_heap_bytes: fn() -> u64;
    }
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct LedgerEntry {
    pub category: u32,
    pub count: i32,
    pub bytes: i64,
    pub peak_bytes: i64,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct ProbeSegment {
    pub budget: u64,
    pub usage: u64,
    pub available: u64,
    pub reservation: u64,
    pub hr: i32,
    pub reserved: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct ProbeSample {
    pub bytes: u64,
    pub copy_ms: f64,
    pub local: ProbeSegment,
    pub non_local: ProbeSegment,
    pub removed_hr: i32,
    pub stage: u32,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::film::gpu::tests::{compare, fields};

    const LEDGER: &str = include_str!("../../bale-gpu/src/memledger.rs");
    const MEMPROBE: &str = include_str!("../../bale-gpu/src/memprobe/gpu.rs");
    const SAMPLES: &str = include_str!("../../bale-gpu/src/memprobe.rs");
    const LIFECYCLE: &str = include_str!("../../bale-gpu/src/lifecycle.rs");
    const HEAP: &str = include_str!("../../bale-gpu/src/counting_allocator.rs");
    const TONE_MAP: &str = include_str!("../../bale-gpu/src/tonemap/ffi.rs");
    const TONE_MAP_TYPES: &str = include_str!("../../bale-gpu/src/tonemap/types.rs");
    const BENCH: &str = include_str!("../../bale-gpu/src/tonemap/bench.rs");
    const GPU: &str = include_str!("../../bale-gpu/src/lib.rs");
    const OURS: &str = include_str!("gpu_probes.rs");
    const TIMING: &str = include_str!("../../bale-app/src/film_measures/stage_timing.rs");
    const PEAK: &str = include_str!("../../bale-app/src/film_measures/tone_map_peak.rs");

    #[test]
    fn the_functions_are_those_of_bale_gpu() {
        compare(LEDGER, LedgerFunctions::SIGNATURES);
        compare(MEMPROBE, MemprobeFunctions::SIGNATURES);
        let (devices, heap) = CountFunctions::SIGNATURES.split_at(1);
        compare(LIFECYCLE, devices);
        compare(HEAP, heap);
        compare(TONE_MAP, TimingFunctions::SIGNATURES);
        compare(TONE_MAP, PeakFunctions::SIGNATURES);
        compare(BENCH, BenchFunctions::SIGNATURES);
        compare(GPU, SubtitleEventFunctions::SIGNATURES);
        for (source, function, abi) in [
            (LEDGER, "bale_mem_abi_version", LEDGER_ABI),
            (MEMPROBE, "bale_memprobe_abi_version", MEMPROBE_ABI),
        ] {
            assert!(source.contains(&format!("fn {function}() -> u32 {{\n    {abi}\n")));
        }
    }

    #[test]
    fn what_is_read_has_the_same_fields() {
        let plain = |fields: Vec<&str>| -> Vec<String> {
            let ours = |field: &&str| field.replace("ProbeSegment", "Segment");
            fields.iter().map(ours).collect()
        };
        for (ours, source, theirs) in [
            ("LedgerEntry", LEDGER, "BaleMemEntry"),
            ("ProbeSegment", SAMPLES, "Segment"),
            ("ProbeSample", SAMPLES, "Sample"),
        ] {
            assert_eq!(plain(fields(OURS, ours)), fields(source, theirs), "{ours}");
        }
        for (ours, name, theirs) in [
            (TIMING, "Stats", "BaleToneMapTimingStats"),
            (PEAK, "Info", "BaleToneMapPeakInfo"),
        ] {
            assert_eq!(fields(ours, name), fields(TONE_MAP_TYPES, theirs), "{name}");
        }
        assert_eq!(size_of::<stage_timing::Stats>(), 112);
        assert_eq!(size_of::<tone_map_peak::Info>(), 40);
        assert_eq!(size_of::<LedgerEntry>(), 24);
        assert_eq!(size_of::<ProbeSample>(), 104);
    }
}
