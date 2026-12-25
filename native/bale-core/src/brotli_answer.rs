//! Brotli answers of the menus' servers. Silo compresses every answer above 8 KB with the largest window, whatever the
//! answer's size, and the decoder sets aside the whole window: 16 MiB for each answer that is being read. When the
//! console refuses that much, only this answer is lost; Rust's own containers would end the app.

use brotli_decompressor::{Allocator, SliceWrapper, SliceWrapperMut, StandardAlloc};
use std::alloc::{Layout, alloc_zeroed};
use std::io::Read;

/// Reads `raw` uncompressed. A window the console has no memory for is an error of kind `InvalidData`, as is a broken answer.
pub(crate) fn decoder<R: Read>(raw: R) -> impl Read {
    with_memory(raw, Refusable)
}

fn with_memory<R: Read, A: Allocator<u8>>(raw: R, window: A) -> impl Read {
    let input: Box<[u8]> = vec![0; 8192].into_boxed_slice();
    brotli_decompressor::reader::DecompressorCustomAlloc::new(
        raw,
        Bytes(input),
        window,
        StandardAlloc::default(),
        StandardAlloc::default(),
    )
}

#[derive(Default)]
struct Bytes(Box<[u8]>);

impl SliceWrapper<u8> for Bytes {
    fn slice(&self) -> &[u8] {
        &self.0
    }
}

impl SliceWrapperMut<u8> for Bytes {
    fn slice_mut(&mut self) -> &mut [u8] {
        &mut self.0
    }
}

/// Zeroed memory from the system, which touches no page of it, or nothing at all when it is refused.
struct Refusable;

impl Allocator<u8> for Refusable {
    type AllocatedMemory = Bytes;

    fn alloc_cell(&mut self, len: usize) -> Bytes {
        let Some(layout) = Layout::array::<u8>(len).ok().filter(|_| len > 0) else {
            return Bytes::default();
        };
        // SAFETY: the layout isn't empty.
        let start = unsafe { alloc_zeroed(layout) };
        if start.is_null() {
            return Bytes::default();
        }
        // SAFETY: `start` is `len` initialized bytes of the global allocator with the layout a box of them is freed with.
        Bytes(unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(start, len)) })
    }

    fn free_cell(&mut self, _: Bytes) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    /// "abcdef" and "ghi" in two pieces, neither marked as the last, with a window of 24 bits as Silo sends it.
    const LARGE_WINDOW: [u8; 16] = [
        143, 2, 128, b'a', b'b', b'c', b'd', b'e', b'f', 16, 0, 8, b'g', b'h', b'i', 3,
    ];

    /// Has no memory for a cell above `most`; counts the largest cell it was asked for.
    struct Short<'a> {
        most: usize,
        asked: &'a mut usize,
    }

    impl Allocator<u8> for Short<'_> {
        type AllocatedMemory = Bytes;

        fn alloc_cell(&mut self, len: usize) -> Bytes {
            *self.asked = len.max(*self.asked);
            if len > self.most {
                return Bytes::default();
            }
            Refusable.alloc_cell(len)
        }

        fn free_cell(&mut self, _: Bytes) {}
    }

    #[test]
    fn an_answer_with_the_largest_window_is_read() {
        let mut text = String::new();
        decoder(&LARGE_WINDOW[..])
            .read_to_string(&mut text)
            .unwrap();
        assert_eq!(text, "abcdefghi");
    }

    #[test]
    fn a_refused_window_is_an_error_and_ends_nothing_else() {
        let mut asked = 0;
        let memory = Short {
            most: 1 << 20,
            asked: &mut asked,
        };
        let error = with_memory(&LARGE_WINDOW[..], memory)
            .read_to_end(&mut Vec::new())
            .unwrap_err();
        assert_eq!(error.kind(), std::io::ErrorKind::InvalidData);
        assert!(asked > 1 << 24, "the window was {asked} bytes");
    }

    #[test]
    fn memory_nobody_has_is_refused_instead_of_ending_the_process() {
        assert!(Refusable.alloc_cell(usize::MAX / 4).slice().is_empty());
        assert!(Refusable.alloc_cell(usize::MAX).slice().is_empty());
        assert!(Refusable.alloc_cell(0).slice().is_empty());
        assert_eq!(Refusable.alloc_cell(3).slice(), [0, 0, 0]);
    }
}
