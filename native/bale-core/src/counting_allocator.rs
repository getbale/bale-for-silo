//! Live Rust-requested heap bytes, per DLL. System still owns every allocation; this counts neither
//! allocator metadata/retained pages nor allocations made by C/C++/COM, drivers or GPU resources.

use std::alloc::{GlobalAlloc, System};
use std::sync::atomic::{AtomicUsize, Ordering};

pub(crate) struct CountingAllocator<A> {
    inner: A,
    bytes: AtomicUsize,
}

impl<A> CountingAllocator<A> {
    pub(crate) const fn new(inner: A) -> Self {
        Self {
            inner,
            bytes: AtomicUsize::new(0),
        }
    }

    #[cfg(any(test, feature = "debug-probes"))]
    pub(crate) fn bytes(&self) -> usize {
        self.bytes.load(Ordering::Relaxed)
    }
}

// SAFETY: forward the GlobalAlloc contract unchanged to the wrapped allocator. Accounting never
// allocates, locks or unwinds; failed allocation/reallocation must leave the old total untouched.
unsafe impl<A: GlobalAlloc> GlobalAlloc for CountingAllocator<A> {
    unsafe fn alloc(&self, layout: std::alloc::Layout) -> *mut u8 {
        // SAFETY: forwards the GlobalAlloc::alloc call unchanged; our own caller upholds its contract for the same
        // arguments.
        let ptr = unsafe { self.inner.alloc(layout) };
        if !ptr.is_null() {
            self.bytes.fetch_add(layout.size(), Ordering::Relaxed);
        }
        ptr
    }

    unsafe fn alloc_zeroed(&self, layout: std::alloc::Layout) -> *mut u8 {
        // SAFETY: forwards the GlobalAlloc::alloc_zeroed call unchanged; our own caller upholds its contract for the
        // same arguments.
        let ptr = unsafe { self.inner.alloc_zeroed(layout) };
        if !ptr.is_null() {
            self.bytes.fetch_add(layout.size(), Ordering::Relaxed);
        }
        ptr
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: std::alloc::Layout) {
        // SAFETY: forwards the GlobalAlloc::dealloc call unchanged; our own caller upholds its contract for the same
        // arguments.
        unsafe { self.inner.dealloc(ptr, layout) };
        self.bytes.fetch_sub(layout.size(), Ordering::Relaxed);
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: std::alloc::Layout, new_size: usize) -> *mut u8 {
        // SAFETY: forwards the GlobalAlloc::realloc call unchanged; our own caller upholds its contract for the same
        // arguments.
        let resized = unsafe { self.inner.realloc(ptr, layout, new_size) };
        if !resized.is_null() {
            if new_size >= layout.size() {
                self.bytes
                    .fetch_add(new_size - layout.size(), Ordering::Relaxed);
            } else {
                self.bytes
                    .fetch_sub(layout.size() - new_size, Ordering::Relaxed);
            }
        }
        resized
    }
}

#[global_allocator]
static ALLOCATOR: CountingAllocator<System> = CountingAllocator::new(System);

/// Current live Rust-requested heap bytes for this DLL (all allocations counted; debug read-out only).
#[cfg(feature = "debug-probes")]
#[unsafe(no_mangle)]
pub extern "C" fn bale_core_debug_heap_bytes() -> u64 {
    ALLOCATOR.bytes() as u64
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::alloc::Layout;
    use std::sync::atomic::AtomicBool;

    #[test]
    fn allocations_zeroing_alignment_and_frees_balance() {
        let counter = CountingAllocator::new(System);
        let ordinary = Layout::from_size_align(37, 64).unwrap();
        let zeroed = Layout::from_size_align(128, 16).unwrap();
        // SAFETY: test: each pointer is used only after a null check, within the size of the Layout it was allocated
        // with, and freed once with that Layout.
        unsafe {
            let a = counter.alloc(ordinary);
            let b = counter.alloc_zeroed(zeroed);
            assert!(!a.is_null() && !b.is_null());
            assert_eq!(a as usize % 64, 0);
            assert_eq!(counter.bytes(), 165);
            assert!(
                std::slice::from_raw_parts(b, zeroed.size())
                    .iter()
                    .all(|&byte| byte == 0)
            );
            counter.dealloc(a, ordinary);
            assert_eq!(counter.bytes(), 128);
            counter.dealloc(b, zeroed);
            assert_eq!(counter.bytes(), 0);
        }
    }

    #[test]
    fn reallocation_counts_the_live_size_and_preserves_data() {
        let counter = CountingAllocator::new(System);
        // SAFETY: test: each pointer is used only after a null check, within the size of the Layout it was allocated
        // with, and freed once with that Layout.
        unsafe {
            let small = Layout::from_size_align(32, 16).unwrap();
            let ptr = counter.alloc(small);
            assert!(!ptr.is_null());
            ptr.write_bytes(0x5a, small.size());
            let grown = counter.realloc(ptr, small, 4096);
            assert!(!grown.is_null());
            assert_eq!(counter.bytes(), 4096);
            assert_eq!(std::slice::from_raw_parts(grown, 32), &[0x5a; 32]);
            let large = Layout::from_size_align(4096, 16).unwrap();
            let shrunk = counter.realloc(grown, large, 16);
            assert!(!shrunk.is_null());
            assert_eq!(counter.bytes(), 16);
            assert_eq!(std::slice::from_raw_parts(shrunk, 16), &[0x5a; 16]);
            counter.dealloc(shrunk, Layout::from_size_align(16, 16).unwrap());
            assert_eq!(counter.bytes(), 0);
        }
    }

    struct RefusingAllocator(AtomicBool);

    // SAFETY: every pointer it returns comes from System with the caller's Layout (or is null, a refused
    // allocation); dealloc hands them back to System, and realloc always refuses, leaving the block as it was.
    unsafe impl GlobalAlloc for RefusingAllocator {
        unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
            if self.0.load(Ordering::Relaxed) {
                std::ptr::null_mut()
            } else {
                // SAFETY: test allocator: forwards alloc unchanged to System; the caller of this GlobalAlloc method
                // upholds its contract.
                unsafe { System.alloc(layout) }
            }
        }
        unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
            if self.0.load(Ordering::Relaxed) {
                std::ptr::null_mut()
            } else {
                // SAFETY: test allocator: forwards alloc_zeroed unchanged to System; the caller of this GlobalAlloc
                // method upholds its contract.
                unsafe { System.alloc_zeroed(layout) }
            }
        }
        unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
            // SAFETY: test allocator: forwards dealloc unchanged to System; the caller of this GlobalAlloc method
            // upholds its contract.
            unsafe { System.dealloc(ptr, layout) };
        }
        unsafe fn realloc(&self, _ptr: *mut u8, _layout: Layout, _new_size: usize) -> *mut u8 {
            std::ptr::null_mut()
        }
    }

    #[test]
    fn failures_do_not_count_and_failed_realloc_keeps_the_original_allocation() {
        let counter = CountingAllocator::new(RefusingAllocator(AtomicBool::new(false)));
        let layout = Layout::from_size_align(64, 16).unwrap();
        // SAFETY: test: each pointer is used only after a null check, within the size of the Layout it was allocated
        // with, and freed once with that Layout.
        unsafe {
            let ptr = counter.alloc(layout);
            assert!(!ptr.is_null());
            ptr.write(73);
            counter.inner.0.store(true, Ordering::Relaxed);
            assert!(counter.alloc(layout).is_null());
            assert!(counter.alloc_zeroed(layout).is_null());
            assert!(counter.realloc(ptr, layout, 128).is_null());
            assert_eq!(counter.bytes(), 64);
            assert_eq!(ptr.read(), 73);
            counter.dealloc(ptr, layout);
            assert_eq!(counter.bytes(), 0);
        }
    }

    #[test]
    fn concurrent_allocations_share_one_total() {
        let counter = CountingAllocator::new(System);
        let barrier = std::sync::Barrier::new(4);
        std::thread::scope(|scope| {
            let barrier = &barrier;
            let counter = &counter;
            let mut threads = Vec::new();
            for _ in 0..4 {
                // SAFETY: test: the pointer is checked non-null and freed once with the Layout it was allocated with.
                threads.push(scope.spawn(move || unsafe {
                    let layout = Layout::from_size_align(256, 16).unwrap();
                    let ptr = counter.alloc(layout);
                    assert!(!ptr.is_null());
                    barrier.wait();
                    assert_eq!(counter.bytes(), 1024);
                    barrier.wait();
                    counter.dealloc(ptr, layout);
                }));
            }
            for thread in threads {
                thread.join().unwrap();
            }
        });
        assert_eq!(counter.bytes(), 0);
    }
}
