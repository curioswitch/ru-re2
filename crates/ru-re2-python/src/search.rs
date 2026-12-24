// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! A single search, and the offset handling it shares with `Scanner`.

use std::cmp::Reverse;

use pyo3::prelude::*;
use pyo3::types::{PyBytes, PyString};
use ru_re2::__re2::{Anchor, SlotBuf};

use crate::compile_error;
use crate::hints::MatchResult;
use crate::offsets::{Position, byte_offset};
use crate::regexp::{Match, Regexp};
use crate::scanner::Scanner;
use crate::text::DETACH;

/// Returns the first match between pos and endpos, or None.
///
/// The caller keeps `text` alive, so this borrows a `str` or `bytes`. A
/// [`Scanner`] has to own its text, which costs more than a short search.
pub fn search<'py>(
    regexp: &Bound<'py, Regexp>,
    text: &Bound<'_, PyAny>,
    pos: Option<isize>,
    endpos: Option<isize>,
    anchor: Anchor,
) -> PyResult<Option<MatchResult<'py>>> {
    let py = regexp.py();
    let (mut bounds, bytes) = if let Ok(text) = text.cast::<PyString>() {
        let len = text.code_point_len()?;
        (Bounds::of_str(|| text.to_str(), len, pos, endpos)?, &[][..])
    } else if let Ok(text) = text.cast::<PyBytes>() {
        let bytes = text.as_bytes();
        (Bounds::of_bytes(bytes.len(), pos, endpos), bytes)
    } else {
        return Scanner::new(regexp, text, pos, endpos, anchor)?.next_match(py);
    };
    if bounds.next > bounds.end {
        return Ok(None);
    }
    let Regexp { engine, groups, .. } = regexp.get();
    let mut slots = SlotBuf::new(2 * (groups + 1));
    let range = bounds.next..bounds.end;
    let detach = range.len() >= DETACH;
    let run = || match bounds.utf8 {
        // Any match in ASCII text starts at a character boundary.
        Some(text) if bounds.position.is_some() => {
            engine.search_str_slot_buf(text, range, anchor, &mut slots)
        }
        Some(text) => Ok(engine.search_slot_buf(text.as_bytes(), range, anchor, &mut slots)),
        None => Ok(engine.search_slot_buf(bytes, range, anchor, &mut slots)),
    };
    let found = if detach {
        py.check_signals()?;
        py.detach(run)
    } else {
        run()
    };
    if !found.map_err(|error| compile_error(py, error.message()))? {
        return Ok(None);
    }
    let lastindex = last_index(&slots);
    if let Some((position, utf8)) = bounds.position.as_mut().zip(bounds.utf8) {
        slots.convert(|byte| position.seek(utf8, byte));
    }
    let found = Match {
        regexp: regexp.clone().unbind(),
        text: text.clone().unbind(),
        pos: bounds.pos,
        endpos: bounds.endpos,
        slots,
        lastindex,
    };
    Ok(Some(MatchResult(Bound::new(py, found)?)))
}

/// The part of a text to search.
pub struct Bounds<'a> {
    /// The `pos` and `endpos` arguments clamped to the text.
    pub pos: usize,
    pub endpos: usize,
    /// The same range in bytes. Nothing is left to search if `next > end`.
    pub next: usize,
    pub end: usize,
    /// Where to start converting offsets in a non-ASCII `str`. Byte and
    /// character offsets are the same in any other text.
    pub position: Option<Position>,
    /// The text if it is a `str` and there is something to search.
    utf8: Option<&'a str>,
}

impl<'a> Bounds<'a> {
    /// Bounds in a text whose offsets are bytes.
    pub fn of_bytes(len: usize, pos: Option<isize>, endpos: Option<isize>) -> Self {
        let clamp = |at: isize| at.max(0).cast_unsigned().min(len);
        let pos = pos.map_or(0, clamp);
        let endpos = endpos.map_or(len, clamp);
        Self {
            pos,
            endpos,
            next: pos,
            end: endpos,
            position: None,
            utf8: None,
        }
    }

    /// Bounds in a `str` of `len` characters. If `pos` is past `endpos`,
    /// nothing matches, so this does not call `utf8`, which can fail.
    pub fn of_str(
        utf8: impl FnOnce() -> PyResult<&'a str>,
        len: usize,
        pos: Option<isize>,
        endpos: Option<isize>,
    ) -> PyResult<Self> {
        let mut bounds = Self::of_bytes(len, pos, endpos);
        let Self { pos, endpos, .. } = bounds;
        if pos > endpos {
            return Ok(bounds);
        }
        let utf8 = utf8()?;
        bounds.utf8 = Some(utf8);
        if utf8.len() != len {
            bounds.next = byte_offset(utf8, pos);
            bounds.end = if endpos == len {
                utf8.len()
            } else {
                bounds.next + byte_offset(&utf8[bounds.next..], endpos - pos)
            };
            bounds.position = Some(Position {
                byte: bounds.next,
                index: pos,
            });
        }
        Ok(bounds)
    }
}

/// The group that ends furthest to the right, or the first of several. Call
/// this with byte offsets, which can differ inside a character.
pub fn last_index(slots: &SlotBuf) -> Option<usize> {
    // A group with an end always has a start.
    let ends = (1..slots.len() / 2).filter_map(|index| Some((slots.get(2 * index + 1)?, index)));
    let last = ends.max_by_key(|&(end, index)| (end, Reverse(index)));
    last.map(|(_, index)| index)
}
