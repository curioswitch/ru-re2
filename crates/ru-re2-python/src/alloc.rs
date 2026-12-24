// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! A global allocator backed by `CPython`'s raw memory domain (`PyMem_Raw*`).
//!
//! It makes Rust allocations visible to `tracemalloc` and other
//! `PyMem_SetAllocator` hooks. On a free-threaded Python 3.15 or later it is
//! also mimalloc, which scales better across threads than `malloc`.
//!
//! Only used when `Py_GIL_DISABLED` is set, which covers the cp314t and abi3t
//! wheels:
//!
//! - The stable ABI has `PyMem_Raw*` from 3.13, so the abi3 wheel for 3.11
//!   can't call it.
//! - Until 3.15, `tracemalloc` attaches the calling thread to Python for each
//!   raw allocation. Long searches allocate while detached. With a GIL they
//!   would wait for each other, and deadlock if the thread that has the GIL
//!   waits for them. A free-threaded Python has no GIL to wait for. The abi3t
//!   wheel also runs on a Python with a GIL, but only from 3.15, where
//!   `tracemalloc` no longer attaches.
//!   See <https://github.com/python/cpython/issues/155725>.

use std::alloc::{GlobalAlloc, Layout};
use std::ffi::c_void;
use std::{process, ptr};

#[cfg(not(Py_LIMITED_API))]
use pyo3::ffi::{PyMem_RawCalloc, PyMem_RawFree, PyMem_RawMalloc, PyMem_RawRealloc};

// PyO3 0.30 doesn't declare these for the stable ABI.
#[cfg(Py_LIMITED_API)]
#[cfg_attr(windows, link(name = "python3t", kind = "raw-dylib"))]
unsafe extern "C" {
    fn PyMem_RawMalloc(size: usize) -> *mut c_void;
    fn PyMem_RawCalloc(count: usize, size: usize) -> *mut c_void;
    fn PyMem_RawRealloc(ptr: *mut c_void, size: usize) -> *mut c_void;
    fn PyMem_RawFree(ptr: *mut c_void);
}

#[global_allocator]
static ALLOCATOR: PyMemRawAllocator = PyMemRawAllocator;

struct PyMemRawAllocator;

/// The alignment we rely on from `CPython`. It promises `ALIGNOF_MAX_ALIGN_T`,
/// which is 8 on Windows and Apple silicon and at least 8 elsewhere.
const MIN_ALIGN: usize = 8;

/// The pointer `CPython` returned, stored just before an over-aligned block.
#[derive(Clone, Copy)]
#[repr(transparent)]
struct Header(*mut u8);

const HEADER: usize = size_of::<Header>();
const _: () = assert!(align_of::<Header>() <= MIN_ALIGN);

/// Returns where the header of an over-aligned block is.
#[expect(
    clippy::cast_ptr_alignment,
    reason = "over-aligned blocks are aligned to more than a header needs"
)]
fn header(block: *mut u8) -> *mut Header {
    block.cast::<Header>().wrapping_sub(1)
}

/// The size to request for a layout that needs at most [`MIN_ALIGN`].
/// Allocators may align a block only as strictly as its size requires.
fn direct_size(size: usize, align: usize) -> usize {
    size.max(align)
}

/// Allocates a block aligned to more than [`MIN_ALIGN`] by requesting extra
/// space from `alloc` and storing a [`Header`] in front of the block.
///
/// # Safety
///
/// `alloc` must return null or a block of the requested size that is aligned
/// to [`MIN_ALIGN`].
#[cold]
unsafe fn alloc_over_aligned(layout: Layout, alloc: impl FnOnce(usize) -> *mut c_void) -> *mut u8 {
    let Some(total) =
        (layout.size().checked_add(layout.align())).and_then(|total| total.checked_add(HEADER))
    else {
        return ptr::null_mut();
    };
    let raw = alloc(total).cast::<u8>();
    if raw.is_null() {
        return ptr::null_mut();
    }
    let addr = raw.addr() + HEADER;
    let offset = addr.next_multiple_of(layout.align()) - raw.addr();
    // SAFETY: `HEADER <= offset < HEADER + align`, so both the header and the
    // block fit in `total`. The block's alignment also suits the header.
    unsafe {
        let block = raw.add(offset);
        header(block).write(Header(raw));
        block
    }
}

/// Returns the pointer to free for a block from [`alloc_over_aligned`].
/// Aborts if something has overwritten the header.
///
/// # Safety
///
/// `block` must be a live block that [`alloc_over_aligned`] returned for
/// `align`.
unsafe fn over_aligned_raw(block: *mut u8, align: usize) -> *mut u8 {
    // SAFETY: `alloc_over_aligned` wrote a header just before the block.
    let Header(raw) = unsafe { header(block).read() };
    let offset = block.addr().wrapping_sub(raw.addr());
    if offset.wrapping_sub(HEADER) >= align {
        process::abort();
    }
    raw
}

// SAFETY: Blocks come from `PyMem_Raw*`, which any thread can call, attached
// or not. The layout's alignment, which never changes, selects the same path
// to allocate, resize and free a block.
unsafe impl GlobalAlloc for PyMemRawAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if layout.align() <= MIN_ALIGN {
            // SAFETY: `PyMem_RawMalloc` accepts any size.
            unsafe { PyMem_RawMalloc(direct_size(layout.size(), layout.align())) }.cast()
        } else {
            // SAFETY: As above, and its blocks are aligned to `MIN_ALIGN`.
            unsafe { alloc_over_aligned(layout, |size| PyMem_RawMalloc(size)) }
        }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        if layout.align() <= MIN_ALIGN {
            // SAFETY: `PyMem_RawCalloc` accepts any size.
            unsafe { PyMem_RawCalloc(1, direct_size(layout.size(), layout.align())) }.cast()
        } else {
            // SAFETY: As above, and its blocks are aligned to `MIN_ALIGN`.
            unsafe { alloc_over_aligned(layout, |size| PyMem_RawCalloc(1, size)) }
        }
    }

    unsafe fn dealloc(&self, block: *mut u8, layout: Layout) {
        let raw = if layout.align() <= MIN_ALIGN {
            block
        } else {
            // SAFETY: The caller passes the layout the block was allocated with.
            unsafe { over_aligned_raw(block, layout.align()) }
        };
        // SAFETY: `raw` came from `PyMem_Raw*` and the caller gives it up.
        unsafe { PyMem_RawFree(raw.cast()) };
    }

    unsafe fn realloc(&self, block: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        if layout.align() <= MIN_ALIGN {
            let new_size = direct_size(new_size, layout.align());
            // SAFETY: `block` came from `PyMem_Raw*`.
            return unsafe { PyMem_RawRealloc(block.cast(), new_size) }.cast();
        }
        // A resized block could need a different offset, so move to a new one.
        // SAFETY: The caller guarantees that the new layout is valid.
        let new_layout = unsafe { Layout::from_size_align_unchecked(new_size, layout.align()) };
        // SAFETY: The caller guarantees that `new_size` isn't zero.
        let new_block = unsafe { self.alloc(new_layout) };
        if !new_block.is_null() {
            // SAFETY: Both blocks have at least the copied size. The new one is
            // a separate allocation, and the caller gives up the old one.
            unsafe {
                new_block.copy_from_nonoverlapping(block, layout.size().min(new_size));
                self.dealloc(block, layout);
            }
        }
        new_block
    }
}
