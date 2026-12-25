//! The system's allocator, but on a Mac the big blocks are pages of their own.
//!
//! A Mac's allocator keeps big blocks that were freed for the next that asks,
//! and they count as the game's: 1.6 GB of them after the models were loaded
//! (macOS 27.3, where `malloc_zone_pressure_relief` lets none go). Pages of
//! their own go back as the block is freed. The other systems' allocators mostly
//! do this by themselves.

use std::alloc::{GlobalAlloc, Layout, System};

/// Blocks from this size on are mapped: what a load takes, not what a frame
/// does, since fresh pages cost a fault each.
const BIG: usize = 8 << 20;
/// The least a page can be, so what every mapping is aligned to.
const PAGE: usize = 4096;
/// Whether this build maps them. The tests do on Linux too.
const MAPS: bool = cfg!(any(target_os = "macos", all(test, unix)));

pub struct Blocks;

/// Whether a block of this layout is mapped. A block's layout is the same
/// when it is freed, so this tells there which kind it is.
#[inline]
fn is_big(layout: Layout) -> bool {
    MAPS && layout.size() >= BIG && layout.align() <= PAGE
}

unsafe impl GlobalAlloc for Blocks {
    #[inline]
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if is_big(layout) {
            pages::map(layout.size())
        } else {
            unsafe { System.alloc(layout) }
        }
    }

    #[inline]
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        if is_big(layout) {
            // Fresh pages are zero.
            pages::map(layout.size())
        } else {
            unsafe { System.alloc_zeroed(layout) }
        }
    }

    #[inline]
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        if is_big(layout) {
            unsafe { pages::unmap(ptr, layout.size()) };
        } else {
            unsafe { System.dealloc(ptr, layout) };
        }
    }

    #[inline]
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        let Ok(new) = Layout::from_size_align(new_size, layout.align()) else {
            return std::ptr::null_mut();
        };
        if !is_big(layout) && !is_big(new) {
            return unsafe { System.realloc(ptr, layout, new_size) };
        }
        if is_big(layout) && is_big(new) && layout.size().div_ceil(PAGE) == new_size.div_ceil(PAGE)
        {
            return ptr;
        }
        let moved = unsafe { self.alloc(new) };
        if !moved.is_null() {
            unsafe {
                moved.copy_from_nonoverlapping(ptr, layout.size().min(new_size));
                self.dealloc(ptr, layout);
            }
        }
        moved
    }
}

#[cfg(unix)]
mod pages {
    use std::ffi::{c_int, c_void};

    // From <sys/mman.h>.
    const PROT_READ_WRITE: c_int = 1 | 2;
    const MAP_PRIVATE: c_int = 2;
    const MAP_ANON: c_int = if cfg!(target_os = "macos") {
        0x1000
    } else {
        0x20
    };

    unsafe extern "C" {
        fn mmap(
            at: *mut c_void,
            len: usize,
            prot: c_int,
            flags: c_int,
            fd: c_int,
            from: i64,
        ) -> *mut c_void;
        fn munmap(at: *mut c_void, len: usize) -> c_int;
    }

    /// `len` bytes of fresh pages, all zero, or null.
    pub fn map(len: usize) -> *mut u8 {
        let flags = MAP_PRIVATE | MAP_ANON;
        // Safety: a new mapping where the system likes touches nothing else.
        let at = unsafe { mmap(std::ptr::null_mut(), len, PROT_READ_WRITE, flags, -1, 0) };
        // (What it says when it fails is -1.)
        if at.addr() == usize::MAX {
            std::ptr::null_mut()
        } else {
            at.cast()
        }
    }

    /// Give back what [`map`] gave for the same `len` (the system rounds it
    /// up to whole pages both times).
    pub unsafe fn unmap(at: *mut u8, len: usize) {
        unsafe { munmap(at.cast(), len) };
    }
}

#[cfg(not(unix))]
mod pages {
    pub fn map(_: usize) -> *mut u8 {
        unreachable!("no block is big here")
    }

    pub unsafe fn unmap(_: *mut u8, _: usize) {
        unreachable!("no block is big here")
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    /// Blocks keep their bytes as they grow and shrink over the limit, page
    /// by page and from one kind to the other.
    #[test]
    fn a_block_keeps_its_bytes_across_the_limit() {
        let mut layout = Layout::from_size_align(1000, 64).unwrap();
        let mut at = unsafe { Blocks.alloc(layout) };
        let byte = |k: usize| (k % 251) as u8;
        let mut kept = 0;
        for size in [
            BIG - 1,
            BIG,
            BIG + 1,
            BIG + 100,
            3 * BIG + 5,
            2 * BIG,
            BIG,
            BIG - 1,
            10,
            BIG,
        ] {
            for k in kept..layout.size() {
                unsafe { at.add(k).write(byte(k)) };
            }
            kept = layout.size().min(size);
            at = unsafe { Blocks.realloc(at, layout, size) };
            assert!(!at.is_null() && at.addr() % 64 == 0);
            layout = Layout::from_size_align(size, 64).unwrap();
            let same = (0..kept).all(|k| unsafe { at.add(k).read() } == byte(k));
            assert!(same, "{size}");
        }
        unsafe { Blocks.dealloc(at, layout) };
    }

    #[test]
    fn zeroed_blocks_are_zero_and_wide_alignments_hold() {
        for (size, align) in [(BIG, 16), (BIG - 1, 16), (BIG, 1 << 16)] {
            let layout = Layout::from_size_align(size, align).unwrap();
            assert_eq!(is_big(layout), size == BIG && align == 16);
            let at = unsafe { Blocks.alloc_zeroed(layout) };
            assert_eq!(at.addr() % align, 0);
            assert!(
                unsafe { std::slice::from_raw_parts(at, size) }
                    .iter()
                    .all(|&b| b == 0)
            );
            unsafe { Blocks.dealloc(at, layout) };
        }
    }
}
