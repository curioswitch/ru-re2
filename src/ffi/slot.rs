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
///
/// A few slots are stored inline, since allocating them can take longer than
/// a short search.
#[derive(Clone, Debug, Default)]
pub struct SlotBuf {
    len: usize,
    inline: [Option<NonMaxUsize>; INLINE],
    /// Holds every slot, instead of `inline`, if there are more than `INLINE`.
    heap: Vec<Option<NonMaxUsize>>,
}

/// Enough for the whole match and three groups.
const INLINE: usize = 8;

impl SlotBuf {
    /// Creates `len` slots, all `None`.
    #[must_use]
    pub fn new(len: usize) -> Self {
        Self {
            len,
            inline: [None; INLINE],
            heap: vec![None; if len > INLINE { len } else { 0 }],
        }
    }

    /// The number of slots.
    #[must_use]
    pub fn len(&self) -> usize {
        self.len
    }

    /// Whether there are no slots.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Returns the offset in slot `index`, or `None` if the group did not
    /// participate.
    ///
    /// # Panics
    ///
    /// If `index >= self.len()`.
    #[must_use]
    pub fn get(&self, index: usize) -> Option<usize> {
        self.slots()[index].map(NonMaxUsize::get)
    }

    /// The offsets of a group, or `None` if it did not participate.
    ///
    /// # Panics
    ///
    /// If the group is outside the buffer.
    #[must_use]
    pub fn group(&self, index: usize) -> Option<(usize, usize)> {
        span(&self.slots().as_chunks().0[index])
    }

    /// The offsets of each group, group 0 first.
    pub fn groups(&self) -> impl ExactSizeIterator<Item = Option<(usize, usize)>> {
        self.slots().as_chunks().0.iter().map(span)
    }

    /// Replaces each offset, for example to count characters.
    ///
    /// # Panics
    ///
    /// If `offset` returns `usize::MAX`.
    pub fn convert(&mut self, mut offset: impl FnMut(usize) -> usize) {
        for slot in self.automata().iter_mut().flatten() {
            *slot = NonMaxUsize::new(offset(slot.get())).expect("an offset into a text");
        }
    }

    fn slots(&self) -> &[Option<NonMaxUsize>] {
        if self.len > INLINE {
            &self.heap
        } else {
            &self.inline[..self.len]
        }
    }

    /// The slots in the type that `regex-automata` searches fill.
    pub(super) fn automata(&mut self) -> &mut [Option<NonMaxUsize>] {
        if self.len > INLINE {
            &mut self.heap
        } else {
            &mut self.inline[..self.len]
        }
    }
}

/// The offsets in the two slots of a group.
fn span([start, end]: &[Option<NonMaxUsize>; 2]) -> Option<(usize, usize)> {
    Some(((*start)?.get(), (*end)?.get()))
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
        // Converting offsets leaves absent groups absent.
        slots.convert(|offset| offset - 2);
        assert!(slots.groups().eq([Some((0, 1)), None, Some((0, 1))]));
        // A failed search makes no promise about the slots.
        assert!(!engine.search_slot_buf(b"xxb", 0..2, Anchor::Unanchored, &mut slots));
        // Only as many slots as fit are filled.
        let mut slots = SlotBuf::new(3);
        assert!(engine.search_slot_buf(b"a", 0..1, Anchor::Both, &mut slots));
        let found: Vec<_> = (0..3).map(|index| slots.get(index)).collect();
        assert_eq!(found, [Some(0), Some(1), Some(0)]);
        assert!(SlotBuf::new(0).is_empty());
        // Few slots are inline and more are on the heap.
        for groups in 1..=super::INLINE {
            let engine =
                __re2::compile("(b)".repeat(groups).as_bytes(), &Options::default()).unwrap();
            let len = 2 * (groups + 1);
            let text = "a".to_owned() + &"b".repeat(groups);
            let mut slots = SlotBuf::new(len);
            assert_eq!(slots.len(), len);
            assert!(engine.search_slot_buf(
                text.as_bytes(),
                0..text.len(),
                Anchor::Unanchored,
                &mut slots
            ));
            assert_eq!((slots.get(0), slots.get(1)), (Some(1), Some(groups + 1)));
            for group in 1..=groups {
                assert_eq!(slots.group(group), Some((group, group + 1)));
            }
            assert!(
                slots
                    .groups()
                    .eq((0..=groups).map(|group| slots.group(group)))
            );
            slots.convert(|offset| 10 * offset);
            assert_eq!(slots.group(0), Some((10, 10 * (groups + 1))));
            assert_eq!(slots.group(groups), Some((10 * groups, 10 * (groups + 1))));
        }
        assert!(engine.is_match(b"b", 0..1, Anchor::Start));
        assert!(!engine.is_match(b"xb", 0..2, Anchor::Start));
    }
}
