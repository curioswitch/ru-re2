// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! The iterator over matches in a byte slice.

use core::iter::FusedIterator;

use regex::bytes::Matches as InnerMatches;

use super::{Match, Regex};
use crate::step::Stepper;

/// Non-overlapping matches from [`Regex::find_iter`].
#[derive(Debug)]
pub struct Matches<'r, 'h> {
    inner: InnerMatches<'r, 'h>,
    regex: &'r Regex,
    haystack: &'h [u8],
    stepper: Stepper,
}

impl<'r, 'h> Matches<'r, 'h> {
    pub(super) fn new(regex: &'r Regex, haystack: &'h [u8]) -> Self {
        Self {
            inner: regex.as_ref().find_iter(haystack),
            regex,
            haystack,
            stepper: regex.stepper(),
        }
    }
}

impl<'h> Iterator for Matches<'_, 'h> {
    type Item = Match<'h>;

    #[inline]
    fn next(&mut self) -> Option<Match<'h>> {
        loop {
            let m = self.inner.next()?;
            let matches_at = |at| self.regex.matches_at(self.haystack, at);
            if self
                .stepper
                .keeps(self.haystack, (m.start(), m.end()), matches_at)
            {
                return Some(m);
            }
        }
    }

    #[inline]
    fn count(self) -> usize {
        // `regex` counts faster than it finds matches. A pattern that matches
        // empty inside a character also matches the empty text. There, every
        // assertion holds except `\b`, which never holds inside a character.
        if self.regex.steps_as_regex() || !self.regex.is_match(b"") || self.haystack.is_ascii() {
            return self.inner.count();
        }
        self.fold(0, |count, _| count + 1)
    }
}

impl FusedIterator for Matches<'_, '_> {}
