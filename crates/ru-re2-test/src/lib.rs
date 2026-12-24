// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! Build the public byte matcher and the bindings' range matcher from the
//! same options. Tests use [`Pair`] to check that the two agree on the same
//! input. Ordinary methods such as `find` use the public matcher through
//! `Deref`. Range searches use [`Pair::engine`].

use std::ops::{Deref, Range};

pub use ru_re2::__re2::Anchor;
use ru_re2::__re2::{self, Engine, SlotBuf};
use ru_re2::Error;
use ru_re2::bytes::{Regex, RegexBuilder, longest};

/// Two matchers compiled from the same pattern and options. `R` is the
/// public type, which is `Regex` or `longest::Regex`.
#[derive(Debug)]
pub struct Pair<R = Regex> {
    ordinary: R,
    pub engine: Engine,
}

impl<R> Deref for Pair<R> {
    type Target = R;

    fn deref(&self) -> &R {
        &self.ordinary
    }
}

/// Compiles both matchers.
pub trait BuildPair {
    /// # Errors
    /// Returns a compilation error from either implementation.
    fn build_pair(&self) -> Result<Pair, Error>;

    /// Compiles both matchers for the leftmost-longest match.
    ///
    /// # Errors
    /// Returns a compilation error from either implementation.
    fn build_longest_pair(&self) -> Result<Pair<longest::Regex>, Error>;
}

impl BuildPair for RegexBuilder {
    fn build_pair(&self) -> Result<Pair, Error> {
        Ok(Pair {
            ordinary: self.build()?,
            engine: __re2::build_engine(self, false)?,
        })
    }

    fn build_longest_pair(&self) -> Result<Pair<longest::Regex>, Error> {
        Ok(Pair {
            ordinary: self.build_longest()?,
            engine: __re2::build_engine(self, true)?,
        })
    }
}

/// Byte ranges in group order, with `None` for unmatched groups.
pub type Spans = Vec<Option<Range<usize>>>;

impl Pair {
    /// # Errors
    /// Returns a compilation error from either implementation.
    pub fn new(pattern: &str) -> Result<Self, Error> {
        RegexBuilder::new(pattern).build_pair()
    }
}

impl<R> Pair<R> {
    /// Searches with space for `count` offsets. A capture uses two offsets,
    /// so an odd count leaves the final group without a complete range.
    pub fn search_slots(
        &self,
        text: &[u8],
        range: Range<usize>,
        anchor: Anchor,
        count: usize,
    ) -> Option<Spans> {
        let mut slots = SlotBuf::new(count);
        self.engine
            .search_slot_buf(text, range, anchor, &mut slots)
            .then(|| {
                (0..count)
                    .step_by(2)
                    .map(|i| {
                        // An odd last slot has no end offset.
                        if i + 1 == count {
                            return None;
                        }
                        Some(slots.get(i)?..slots.get(i + 1)?)
                    })
                    .collect()
            })
    }

    /// Returns the byte range of the whole match without requesting captures.
    ///
    /// # Panics
    ///
    /// Panics if the range is invalid or the engine omits the match offsets.
    pub fn match_range(
        &self,
        text: impl AsRef<[u8]>,
        range: Range<usize>,
        anchor: Anchor,
    ) -> Option<Range<usize>> {
        let mut slots = SlotBuf::new(2);
        if !self
            .engine
            .search_slot_buf(text.as_ref(), range, anchor, &mut slots)
        {
            return None;
        }
        Some(slots.get(0).expect("match start")..slots.get(1).expect("match end"))
    }

    /// Returns the whole match followed by the range of each capture.
    pub fn captures_range(
        &self,
        text: impl AsRef<[u8]>,
        range: Range<usize>,
        anchor: Anchor,
    ) -> Option<Spans> {
        self.search_slots(text.as_ref(), range, anchor, 2 * self.engine.group_count())
    }
}
