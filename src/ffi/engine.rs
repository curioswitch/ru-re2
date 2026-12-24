// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! Range searches for ru-re2's bindings, implementing RE2's
//! `Match(text, startpos, endpos, anchor)`.
//!
//! The public regex crate cannot restrict the end of a search while keeping
//! the following text as context. Build the range searchers from the same
//! translation, with the same limits. Both builds can fail, so they belong
//! in the constructor. The optional Python string matcher is built on first
//! use.

use alloc::boxed::Box;
use alloc::vec;
use core::ops::Range;

use once_cell::race::OnceBox;
use regex_automata::util::primitives::{NonMaxUsize, PatternID};
use regex_automata::util::syntax;
use regex_automata::{Anchored, Input, meta};
use regex_syntax::hir::{Hir, Look};

use super::Anchor;
use super::program_size;
use super::slot::{SlotBuf, Slots};
use crate::compile::Config;
use crate::error::Error;
use crate::matcher::{Matcher, search_first};
use crate::options::Options;
use crate::re2::group_name::{decode, is_repeat};

/// The range matchers for a single translated pattern.
#[derive(Debug)]
pub struct Engine {
    matcher: Matcher,
    longest_match: bool,
    // Python can search a Unicode string with a byte pattern. Only build
    // this matcher if the byte search actually starts inside a character.
    // Later searches of strings then use only this matcher, though it can be
    // slower. If each one tried the byte search first, iterating over matches
    // could scan the same suffix quadratically.
    at_boundary: OnceBox<meta::Regex>,
    // Reparse for the string matcher and the program sizes. A pattern with
    // Unicode classes can be much smaller than its parsed form.
    pattern: Box<str>,
    syntax: syntax::Config,
}

impl Engine {
    /// The Rust builders have a separate type for `longest_match`, so it is not
    /// in `options`.
    pub(crate) fn compile(
        pattern: &str,
        options: &Options,
        longest_match: bool,
    ) -> Result<Self, Error> {
        let source = options.translate(pattern)?;
        let mut config = options.config(false);
        let (hir, _) = config.parse_search(&source)?;
        let matcher = Matcher::new(&hir, config.meta)?;
        Ok(Self {
            matcher,
            longest_match,
            at_boundary: OnceBox::new(),
            pattern: source.into_boxed_str(),
            syntax: config.syntax,
        })
    }

    /// Number of capture groups, including group 0 for the whole match.
    #[must_use]
    pub fn group_count(&self) -> usize {
        self.matcher.first.group_info().group_len(PatternID::ZERO)
    }

    /// The names of the groups, group 0 first.
    pub fn group_names(&self) -> impl ExactSizeIterator<Item = Option<&str>> {
        self.matcher
            .first
            .group_info()
            .pattern_names(PatternID::ZERO)
            .map(|name| name.map(decode))
    }

    /// The name of the group at this index, if any.
    #[must_use]
    pub fn group_name(&self, index: usize) -> Option<&str> {
        self.encoded_name(index).map(decode)
    }

    /// Whether the name of the group at this index refers to that group. It is
    /// false for an unnamed group and for one with the name of an earlier
    /// group.
    #[must_use]
    pub fn name_refers_to(&self, index: usize) -> bool {
        self.encoded_name(index)
            .is_some_and(|name| !is_repeat(name))
    }

    fn encoded_name(&self, index: usize) -> Option<&str> {
        self.matcher
            .first
            .group_info()
            .to_name(PatternID::ZERO, index)
    }

    fn hir(&self) -> Hir {
        syntax::parse_with(&self.pattern, &self.syntax)
            .expect("the constructor parsed this pattern with the same syntax")
    }

    /// Returns whether [`search_slots`](Self::search_slots) would find a
    /// match, without recording capture offsets.
    ///
    /// # Panics
    ///
    /// If `range.start > range.end` or `range.end > haystack.len()`.
    pub fn is_match(&self, haystack: &[u8], range: Range<usize>, anchor: Anchor) -> bool {
        self.search(haystack, range, anchor, &mut [])
    }

    /// Searches within `range` and records capture offsets in `slots`.
    /// Assertions such as `^`, `$` and `\b` see the entire `haystack`.
    ///
    /// Returns `true` on a match. Each group uses two slots, starting with
    /// group 0 for the whole match. Only as many offsets as fit are written.
    ///
    /// Neither the ends of `range` nor the reported positions need be
    /// character boundaries.
    ///
    /// # Panics
    ///
    /// If `range.start > range.end` or `range.end > haystack.len()`.
    pub fn search_slots(
        &self,
        haystack: &[u8],
        range: Range<usize>,
        anchor: Anchor,
        slots: &mut Slots,
    ) -> bool {
        self.search(haystack, range, anchor, slots.automata())
    }

    /// Like [`search_slots`](Self::search_slots), using an owned [`SlotBuf`].
    ///
    /// # Panics
    ///
    /// If `range.start > range.end` or `range.end > haystack.len()`.
    pub fn search_slot_buf(
        &self,
        haystack: &[u8],
        range: Range<usize>,
        anchor: Anchor,
        slots: &mut SlotBuf,
    ) -> bool {
        self.search(haystack, range, anchor, slots.automata())
    }

    /// Like [`search_slot_buf`](Self::search_slot_buf), but a match must
    /// start at a character boundary. Latin-1 groups may still split a
    /// character. Python rounds those offsets when slicing the string.
    ///
    /// # Errors
    ///
    /// Returns a compilation error if the additional assertion exceeds the size limit.
    ///
    /// # Panics
    ///
    /// Panics unless `range` is a valid slice of `text`.
    pub fn search_str_slot_buf(
        &self,
        text: &str,
        range: Range<usize>,
        anchor: Anchor,
        slots: &mut SlotBuf,
    ) -> Result<bool, super::Error> {
        let Range { start, end } = range;
        assert!(text.get(start..end).is_some(), "invalid string range");
        if anchor != Anchor::Unanchored {
            return Ok(self.search_slot_buf(text.as_bytes(), start..end, anchor, slots));
        }
        if self.at_boundary.get().is_none() {
            // Even a boolean answer needs the candidate's start to check
            // whether it is inside a character.
            let mut first = [None];
            let offsets = if slots.is_empty() {
                &mut first
            } else {
                slots.automata()
            };
            let found = self.search(text.as_bytes(), start..end, anchor, offsets);
            if !found || offsets[0].is_some_and(|at| text.is_char_boundary(at.get())) {
                return Ok(found);
            }
        }
        // Retrying at the end of a rejected match skips valid starts.
        // Retrying at each byte can scan the same suffix quadratically.
        let re = self
            .at_boundary
            .get_or_try_init(|| self.boundary_matcher())
            .map_err(|err| super::Error::new(err, &[]))?;
        Ok(self.search_from(re, Input::new(text).range(start..end), slots.automata()))
    }

    fn boundary_matcher(&self) -> Result<Box<meta::Regex>, Error> {
        let mut config = Config {
            meta: self.matcher.first.get_config().clone(),
            syntax: self.syntax,
        };
        let (hir, _) = config.parse_search(&self.pattern)?;
        // Exactly one assertion holds at any UTF-8 boundary. Neither
        // holds inside a character, even in a Latin-1 byte search.
        let boundary = Hir::alternation(vec![
            Hir::look(Look::WordUnicode),
            Hir::look(Look::WordUnicodeNegate),
        ]);
        // The zero-width assertion preserves the original prefixes. Avoid
        // clearing a backtracking bitmap for each short match in a long text.
        meta::Regex::builder()
            .configure(config.meta.backtrack(false))
            .build_from_hir(&Hir::concat(vec![boundary, hir]))
            .map(Box::new)
            .map_err(|e| Error::from_meta(&e))
    }

    fn search(
        &self,
        haystack: &[u8],
        range: Range<usize>,
        anchor: Anchor,
        slots: &mut [Option<NonMaxUsize>],
    ) -> bool {
        assert!(
            range.start <= range.end && range.end <= haystack.len(),
            "range {range:?} is out of bounds for a haystack of length {}",
            haystack.len(),
        );
        let anchored = match anchor {
            Anchor::Unanchored => Anchored::No,
            // An empty range has just one possible start. Avoid the anchored
            // literal prefix path in regex-automata 0.4.19 on empty ranges.
            Anchor::Start if range.is_empty() => Anchored::No,
            Anchor::Start | Anchor::Both => Anchored::Yes,
        };
        let input = Input::new(haystack).range(range).anchored(anchored);
        if anchor == Anchor::Both
            && let Some(all) = &self.matcher.all
        {
            return full_match(all, &input, slots);
        }
        self.search_from(&self.matcher.first, input, slots)
    }

    /// Searches with `first`, the matcher that decides where a match may start.
    fn search_from(
        &self,
        first: &meta::Regex,
        input: Input<'_>,
        slots: &mut [Option<NonMaxUsize>],
    ) -> bool {
        if self.longest_match {
            self.matcher.search_longest(first, input, slots)
        } else {
            search_first(first, input, slots)
        }
    }

    /// Estimates RE2's `ProgramSize`. Each call parses the pattern again.
    #[must_use]
    pub fn program_size(&self) -> usize {
        program_size::estimate(&self.hir(), false)
    }

    /// Estimates RE2's `ReverseProgramSize`. Each call parses the pattern
    /// again.
    #[must_use]
    pub fn reverse_program_size(&self) -> usize {
        program_size::estimate(&self.hir(), true)
    }
}

/// The start is fixed. Even a boolean query must resolve the last possible
/// endpoint before we can decide whether the match covers the entire range.
fn full_match(regex: &meta::Regex, input: &Input<'_>, slots: &mut [Option<NonMaxUsize>]) -> bool {
    if slots.len() < 2 {
        let matched = regex
            .search_half(input)
            .is_some_and(|m| m.offset() == input.end());
        if matched && let Some(start) = slots.first_mut() {
            *start = NonMaxUsize::new(input.start());
        }
        return matched;
    }
    regex.search_slots(input, slots).is_some()
        && slots[1].is_some_and(|end| end.get() == input.end())
}

#[cfg(test)]
mod tests {
    use crate::__re2::Anchor::{Both, Start, Unanchored};
    use crate::__re2::{self, Encoding, Options, SlotBuf};

    #[test]
    fn boolean_search_agrees_with_offsets() {
        for (pattern, text, range, anchor, matched) in [
            ("a|ab", "ab", 0..2, Both, true),
            ("a", "ab", 0..2, Both, false),
            ("a$", "ab", 0..1, Both, false),
            (r"a\B", "ab", 0..1, Both, true),
            ("a+?", "aaa", 0..3, Both, true),
            (r"a\P{Any}?", " a", 1..1, Start, false),
            (r"\B|é", "aéa", 0..4, Unanchored, true),
            (r"\B", "xéx", 0..4, Unanchored, true),
            (r"\d+-", "x12-", 0..4, Unanchored, true),
            (r"\d+-", "x12-", 0..3, Unanchored, false),
        ] {
            let engine = __re2::compile(pattern.as_bytes(), &Options::default()).unwrap();
            let text = text.as_bytes();
            let mut start = SlotBuf::new(1);
            assert_eq!(
                engine.search_slot_buf(text, range.clone(), anchor, &mut start),
                matched
            );
            if matched && anchor == Both {
                assert_eq!(start.get(0), Some(range.start));
            }
            assert_eq!(
                engine.is_match(text, range.clone(), anchor),
                matched,
                "{pattern}"
            );
            assert_eq!(
                engine.search_slot_buf(text, range, anchor, &mut SlotBuf::new(2)),
                matched,
                "{pattern}"
            );
        }
    }

    #[test]
    fn byte_pattern_on_string() {
        let options = Options {
            encoding: Encoding::Latin1,
            ..Options::default()
        };
        let engine = __re2::compile(b"\xa9a|(a)", &options).unwrap();
        let mut slots = SlotBuf::new(4);
        let mut none = SlotBuf::default();
        assert!(
            engine
                .search_str_slot_buf("a", 0..1, Unanchored, &mut none)
                .unwrap()
        );
        assert!(engine.at_boundary.get().is_none());

        // The byte match at 1..3 must not hide the valid start at 2.
        let text = "éa";
        let search = |range, anchor, slots: &mut SlotBuf| {
            engine
                .search_str_slot_buf(text, range, anchor, slots)
                .unwrap()
        };
        assert!(!search(0..3, Start, &mut slots));
        assert!(search(2..3, Both, &mut slots));
        assert!(engine.at_boundary.get().is_none());
        for _ in 0..2 {
            assert!(search(0..3, Unanchored, &mut slots));
            assert_eq!((slots.get(0), slots.get(2)), (Some(2), Some(2)));
            assert!(engine.search_slot_buf(text.as_bytes(), 0..3, Unanchored, &mut slots));
            assert_eq!((slots.get(0), slots.get(2)), (Some(1), None));
        }
        assert!(engine.at_boundary.get().is_some());
        assert!(search(0..3, Unanchored, &mut none));
    }
}
