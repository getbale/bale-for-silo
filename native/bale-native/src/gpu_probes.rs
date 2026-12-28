//! What the debug server reads and tries in bale_gpu.dll. These functions are in a debug build's library only.

use std::ffi::c_void;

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
    const OURS: &str = include_str!("gpu_probes.rs");

    #[test]
    fn the_functions_are_those_of_bale_gpu() {
        compare(LEDGER, LedgerFunctions::SIGNATURES);
        compare(MEMPROBE, MemprobeFunctions::SIGNATURES);
        let (devices, heap) = CountFunctions::SIGNATURES.split_at(1);
        compare(LIFECYCLE, devices);
        compare(HEAP, heap);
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
        assert_eq!(size_of::<LedgerEntry>(), 24);
        assert_eq!(size_of::<ProbeSample>(), 104);
    }
}
