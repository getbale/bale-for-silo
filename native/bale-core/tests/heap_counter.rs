//! Isolated ABI/global-allocator check; accounting starts before the first debug export call.
#![cfg(feature = "debug-probes")]

use bale_core as _;
use std::hint::black_box;

unsafe extern "C" {
    fn bale_core_debug_heap_bytes() -> u64;
}

#[test]
fn export_counts_global_allocations_even_before_the_first_read() {
    let mut bytes = black_box(vec![0x5a_u8; 4096]);
    // SAFETY: the export takes no arguments and only reads an atomic counter.
    let read = || unsafe { bale_core_debug_heap_bytes() };
    let initial = read();
    assert!(initial >= bytes.capacity() as u64);
    let old_capacity = bytes.capacity();
    bytes.reserve_exact(8192);
    black_box(&mut bytes);
    assert_eq!(read(), initial + (bytes.capacity() - old_capacity) as u64);
    drop(bytes);
    assert_eq!(read(), initial - old_capacity as u64);
}
