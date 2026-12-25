// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! The match iterator that `finditer`, `findall`, `split` and `sub` share.

use pyo3::exceptions::PyValueError;
use pyo3::gc::PyVisit;
use pyo3::prelude::*;
use ru_re2::__re2::{Anchor, SlotBuf};

use crate::compile_error;
use crate::hints::MatchResult;
use crate::offsets::Position;
use crate::regexp::{Match, Regexp};
use crate::search::{Bounds, last_index};
use crate::text::{DETACH, Haystack, SearchText};

/// Searches from left to right, resuming at the end of each match.
/// After an empty match, advance one character for `str` or one byte for
/// `bytes`. A string match must start on a character boundary.
pub struct Scanner {
    regexp: Py<Regexp>,
    text: SearchText,
    anchor: Anchor,
    /// Avoid releasing the GIL for every short hit in one iteration.
    /// Independent searches always start with a fresh decision.
    detach: bool,
    /// The groups of the current match. Bulk searches borrow these offsets. A
    /// Python Match copies them because it can outlive the scanner or be
    /// retained by a callback.
    pub slots: SlotBuf,
    lastindex: Option<usize>,
    /// The `pos` and `endpos` arguments clamped to the text.
    pos: usize,
    pub endpos: usize,
    /// The byte range left to search. Nothing is left once `next > end`.
    next: usize,
    end: usize,
    /// The last offset converted in a non-ASCII `str`. Byte and character
    /// offsets are the same in any other text.
    position: Option<Position>,
}

impl Scanner {
    pub fn new(
        regexp: &Bound<'_, Regexp>,
        text: &Bound<'_, PyAny>,
        pos: Option<isize>,
        endpos: Option<isize>,
        anchor: Anchor,
    ) -> PyResult<Self> {
        let py = text.py();
        let text = SearchText::new(text)?;
        let len = text.len(py)?;
        let Bounds {
            pos,
            endpos,
            next,
            end,
            position,
            ..
        } = match &text {
            SearchText::Str(text) => Bounds::of_str(|| text.to_str(py), len, pos, endpos)?,
            _ => Bounds::of_bytes(len, pos, endpos),
        };
        Ok(Self {
            regexp: regexp.clone().unbind(),
            text,
            anchor,
            detach: true,
            slots: SlotBuf::default(),
            lastindex: None,
            pos,
            endpos,
            next,
            end,
            position,
        })
    }

    /// Returns the next match's offsets and fills group 0 and the first
    /// `groups` capturing groups.
    pub fn next_span(&mut self, py: Python<'_>, groups: usize) -> PyResult<Option<(usize, usize)>> {
        if self.next > self.end {
            return Ok(None);
        }
        py.check_signals()?;
        let slot_count = 2 * (groups + 1);
        if self.slots.len() != slot_count {
            self.slots = SlotBuf::new(slot_count);
        }
        let engine = &self.regexp.get().engine;
        let (next, end, anchor) = (&mut self.next, self.end, self.anchor);
        let slots = &mut self.slots;
        let allow_detach = self.detach && end - *next >= DETACH;
        let found = self
            .text
            .with_haystack(py, allow_detach, |haystack| match haystack {
                Haystack::Str(text) => {
                    // An empty match advances one byte, and a Latin-1 match can
                    // end within a character. Resume at the next boundary.
                    *next = text.ceil_char_boundary(*next);
                    engine.search_str_slot_buf(text, *next..end, anchor, slots)
                }
                Haystack::Bytes(bytes) => {
                    Ok(engine.search_slot_buf(bytes, *next..end, anchor, slots))
                }
            })?
            .map_err(|error| compile_error(py, error.message()))?;
        if !found {
            self.next = self.end + 1;
            return Ok(None);
        }
        let (start, end) = self.slots.group(0).expect("group 0 on a successful search");
        self.detach = end - self.next >= DETACH;
        self.next = end + usize::from(start == end);
        self.lastindex = last_index(&self.slots);
        if let (Some(position), SearchText::Str(text)) = (&mut self.position, &self.text) {
            let utf8 = text.to_str(py)?;
            self.slots.convert(|byte| position.seek(utf8, byte));
        }
        Ok(self.slots.group(0))
    }

    /// Returns the next match.
    pub(crate) fn next_match<'py>(
        &mut self,
        py: Python<'py>,
    ) -> PyResult<Option<MatchResult<'py>>> {
        let found = self.next_span(py, self.regexp.get().groups)?;
        found
            .map(|_| Bound::new(py, self.match_object(py)).map(MatchResult))
            .transpose()
    }

    /// Copies the current match out of the scanner.
    pub fn match_object(&self, py: Python<'_>) -> Match {
        Match {
            regexp: self.regexp.clone_ref(py),
            text: self.text.original().clone_ref(py),
            pos: self.pos,
            endpos: self.endpos,
            slots: self.slots.clone(),
            lastindex: self.lastindex,
        }
    }
}

/// An exhausted iterator releases the input, including any exported buffer.
#[pyclass(name = "Scanner", module = "ru_re2._ru_re2")]
pub struct FindIter(pub Option<Scanner>);

#[pymethods]
impl FindIter {
    fn __traverse__(&self, visit: PyVisit<'_>) -> Result<(), pyo3::PyTraverseError> {
        if let Some(scanner) = &self.0 {
            visit.call(&scanner.regexp)?;
            scanner.text.traverse(visit)?;
        }
        Ok(())
    }

    fn __iter__(slf: Bound<'_, Self>) -> Bound<'_, Self> {
        slf
    }

    fn __next__<'py>(slf: &Bound<'py, Self>) -> PyResult<Option<MatchResult<'py>>> {
        let mut iter = slf
            // Reject overlapping calls to `next`, notably because we release the GIL.
            .try_borrow_mut()
            .map_err(|_| PyValueError::new_err("generator already executing"))?;
        let Some(scanner) = &mut iter.0 else {
            return Ok(None);
        };
        let result = scanner.next_match(slf.py());
        if !matches!(result, Ok(Some(_))) {
            iter.0 = None;
        }
        result
    }
}
