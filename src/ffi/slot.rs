// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! Capture offsets for ru-re2's bindings.
//!
//! The C++ binding borrows the caller's buffer as [`Slots`]. The Python
//! binding, tests and fuzz targets use [`SlotBuf`] to own the buffer.

use alloc::vec;
use alloc::vec::Vec;

use regex_automata::util::primitives::NonMaxUsize;

/// A borrowed buffer for [`Engine::search_slots`](crate::__re2::Engine::search_slots).
///
/// Each group has two slots, for its start and its end. A slot holds an
/// offset into the haystack, or `None` if the group did not participate.
///
/// # Layout
///
/// A `Slots` of length `n` has the layout of `[usize; n]`. Every `usize` is
/// a valid slot, and zero means the group did not participate.
/// `ru-re2-cpp` zeroes the caller's `size_t` buffer and casts it from
/// `*mut [usize]` to `*mut Slots` in place. After a successful search it
/// reads each slot with [`get`](Self::get) and writes back the byte offset
/// or `SIZE_MAX` for an absent group.
///
/// The offset that a nonzero `usize` stands for is unspecified.
///
/// The layout holds because `Slots` is `repr(transparent)` over a slice of
/// `regex-automata`'s `Option<NonMaxUsize>`. `NonMaxUsize` is documented as
/// `repr(transparent)` over `NonZeroUsize`. The `Option` of that type has
/// the size and alignment of `usize`, with zero as `None` and any other
/// value as `Some`.
#[repr(transparent)]
pub struct Slots([Option<NonMaxUsize>]);

// Check the layout required by `ru-re2-cpp` for the in-place cast.
const _: () = assert!(
    size_of::<Option<NonMaxUsize>>() == size_of::<usize>()
        && align_of::<Option<NonMaxUsize>>() == align_of::<usize>()
);

impl Slots {
    /// Returns the offset in slot `index`, or `None` if the group did not
    /// participate.
    ///
    /// # Panics
    ///
    /// If `index` is outside the buffer.
    #[must_use]
    pub fn get(&self, index: usize) -> Option<usize> {
        self.0[index].map(NonMaxUsize::get)
    }

    /// The slots in the type that `regex-automata` searches fill.
    pub(super) fn automata(&mut self) -> &mut [Option<NonMaxUsize>] {
        &mut self.0
    }
}

/// An owned buffer for [`Engine::search_slot_buf`](crate::__re2::Engine::search_slot_buf).
/// The offsets have the same meaning as in [`Slots`].
#[derive(Debug, Default)]
pub struct SlotBuf(Vec<Option<NonMaxUsize>>);

impl SlotBuf {
    /// Creates `len` slots, all `None`.
    #[must_use]
    pub fn new(len: usize) -> Self {
        Self(vec![None; len])
    }

    /// The number of slots.
    #[must_use]
    pub fn len(&self) -> usize {
        self.0.len()
    }

    /// Whether there are no slots.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Returns the offset in slot `index`, or `None` if the group did not
    /// participate.
    ///
    /// # Panics
    ///
    /// If `index >= self.len()`.
    #[must_use]
    pub fn get(&self, index: usize) -> Option<usize> {
        self.0[index].map(NonMaxUsize::get)
    }

    /// The slots in the type that `regex-automata` searches fill.
    pub(super) fn automata(&mut self) -> &mut [Option<NonMaxUsize>] {
        &mut self.0
    }
}

#[cfg(test)]
mod tests {
    use super::SlotBuf;
    use crate::__re2::{self, Options};
    use crate::ffi::Anchor;

    #[test]
    fn slot_buf() {
        let engine = __re2::compile(b"(a)|(b)", &Options::default()).unwrap();
        let mut slots = SlotBuf::new(6);
        assert_eq!((slots.len(), slots.is_empty()), (6, false));
        assert!((0..6).all(|index| slots.get(index).is_none()));
        assert!(engine.search_slot_buf(b"xxb", 0..3, Anchor::Unanchored, &mut slots));
        let found: Vec<_> = (0..6).map(|index| slots.get(index)).collect();
        assert_eq!(found, [Some(2), Some(3), None, None, Some(2), Some(3)]);
        // A failed search makes no promise about the slots.
        assert!(!engine.search_slot_buf(b"xxb", 0..2, Anchor::Unanchored, &mut slots));
        // Only as many slots as fit are filled.
        let mut slots = SlotBuf::new(3);
        assert!(engine.search_slot_buf(b"a", 0..1, Anchor::Both, &mut slots));
        let found: Vec<_> = (0..3).map(|index| slots.get(index)).collect();
        assert_eq!(found, [Some(0), Some(1), Some(0)]);
        assert!(SlotBuf::new(0).is_empty());
        assert!(engine.is_match(b"b", 0..1, Anchor::Start));
        assert!(!engine.is_match(b"xb", 0..2, Anchor::Start));
    }
}
