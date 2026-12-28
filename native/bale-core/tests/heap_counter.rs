//! The library's allocator counts from the beginning, before anybody reads it.
#![cfg(feature = "debug-probes")]

use bale_core::heap_bytes;
use std::hint::black_box;

#[test]
fn it_counts_allocations_even_before_the_first_read() {
    let mut bytes = black_box(vec![0x5a_u8; 4096]);
    let initial = heap_bytes();
    assert!(initial >= bytes.capacity() as u64);
    let old_capacity = bytes.capacity();
    bytes.reserve_exact(8192);
    black_box(&mut bytes);
    let grown = (bytes.capacity() - old_capacity) as u64;
    assert_eq!(heap_bytes(), initial + grown);
    drop(bytes);
    assert_eq!(heap_bytes(), initial - old_capacity as u64);
}
