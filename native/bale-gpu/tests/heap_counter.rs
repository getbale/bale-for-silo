//! One test in its own process: test the installed allocator and the exported symbol together,
//! rather than calling a separate CountingAllocator directly. Runs on Linux and Windows.
#![cfg(feature = "debug-probes")]

use bale_gpu as _;
use std::hint::black_box;

unsafe extern "C" {
    fn bale_gpu_debug_heap_bytes() -> u64;
}

#[test]
fn export_counts_global_allocations_even_before_the_first_read() {
    // Allocate before the first read: accounting must not depend on probe/engine initialization.
    let mut bytes = black_box(vec![0x5a_u8; 4096]);
    // SAFETY: the export takes no arguments and only reads an atomic counter.
    let read = || unsafe { bale_gpu_debug_heap_bytes() };
    let initial = read();
    assert!(initial >= bytes.capacity() as u64);
    let old_capacity = bytes.capacity();
    bytes.reserve_exact(8192);
    black_box(&mut bytes);
    assert_eq!(read(), initial + (bytes.capacity() - old_capacity) as u64);
    drop(bytes);
    assert_eq!(read(), initial - old_capacity as u64);
}
