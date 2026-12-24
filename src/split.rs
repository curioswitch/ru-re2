// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! `Split` and `SplitN`. Each module with its own `Matches` type loads this
//! file.

use core::iter::FusedIterator;

use super::{Matches, Text};

/// The text between matches, from [`Regex::split`](super::Regex::split).
#[derive(Debug)]
pub struct Split<'r, 'h> {
    matches: Matches<'r, 'h>,
    haystack: &'h Text,
    /// Where the next part starts, or `None` after the last part.
    last: Option<usize>,
}

impl<'r, 'h> Split<'r, 'h> {
    pub(super) fn new(matches: Matches<'r, 'h>, haystack: &'h Text) -> Self {
        Self {
            matches,
            haystack,
            last: Some(0),
        }
    }

    fn rest(&mut self) -> Option<&'h Text> {
        Some(&self.haystack[self.last.take()?..])
    }
}

impl<'h> Iterator for Split<'_, 'h> {
    type Item = &'h Text;

    #[inline]
    fn next(&mut self) -> Option<&'h Text> {
        let last = self.last?;
        let Some(m) = self.matches.next() else {
            return self.rest();
        };
        self.last = Some(m.end());
        Some(&self.haystack[last..m.start()])
    }
}

impl FusedIterator for Split<'_, '_> {}

/// At most a given number of parts, from [`Regex::splitn`](super::Regex::splitn).
#[derive(Debug)]
pub struct SplitN<'r, 'h> {
    split: Split<'r, 'h>,
    limit: usize,
}

impl<'r, 'h> SplitN<'r, 'h> {
    pub(super) fn new(split: Split<'r, 'h>, limit: usize) -> Self {
        Self { split, limit }
    }
}

impl<'h> Iterator for SplitN<'_, 'h> {
    type Item = &'h Text;

    fn next(&mut self) -> Option<&'h Text> {
        self.limit = self.limit.checked_sub(1)?;
        if self.limit == 0 {
            self.split.rest()
        } else {
            self.split.next()
        }
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        (0, Some(self.limit))
    }
}

impl FusedIterator for SplitN<'_, '_> {}
