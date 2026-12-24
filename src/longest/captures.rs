// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

// Includes work from:
//
// Copyright (c) 2014 The Rust Project Developers
// Licensed under the MIT license that can be found in the NOTICE.txt file.

//! Matches and capture groups of a leftmost-longest search, and the iterators
//! over them.

use core::fmt;
use core::iter::FusedIterator;
use core::ops::{Index, Range};

use regex_automata::util::captures::Captures as Groups;
use regex_automata::util::iter::Searcher;
use regex_automata::util::primitives::PatternID;
use regex_automata::{Input, Span};

use super::{Buffer, DEBUG_FIELD, Regex, Text, debug};
use crate::re2::group_name::{decode, encode};
use crate::rewrite::{Replacement, translate};
use crate::step::Stepper;

/// The position and text of one match or capture group.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Match<'h> {
    haystack: &'h Text,
    start: usize,
    end: usize,
}

impl<'h> Match<'h> {
    pub(super) fn new(haystack: &'h Text, span: Span) -> Self {
        Self {
            haystack,
            start: span.start,
            end: span.end,
        }
    }

    pub(super) fn text(&self) -> &'h Text {
        &self.haystack[self.range()]
    }

    /// Returns the byte offset where the match starts.
    #[must_use]
    pub fn start(&self) -> usize {
        self.start
    }

    /// Returns the byte offset where the match ends.
    #[must_use]
    pub fn end(&self) -> usize {
        self.end
    }

    /// Returns whether the match has no text.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.start == self.end
    }

    /// Returns the length in bytes.
    #[must_use]
    pub fn len(&self) -> usize {
        self.end - self.start
    }

    /// Returns the byte range of the match.
    #[must_use]
    pub fn range(&self) -> Range<usize> {
        self.start..self.end
    }
}

impl fmt::Debug for Match<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Match")
            .field("start", &self.start)
            .field("end", &self.end)
            .field(DEBUG_FIELD, &debug(self.text()))
            .finish()
    }
}

impl<'h> From<Match<'h>> for &'h Text {
    fn from(m: Match<'h>) -> Self {
        m.text()
    }
}

impl From<Match<'_>> for Range<usize> {
    fn from(m: Match<'_>) -> Self {
        m.range()
    }
}

/// The capture groups of one match. Group 0 is the whole match.
///
/// Indexing by a number or a name returns the text of a group. It panics if
/// the group does not exist or did not participate in the match.
pub struct Captures<'h> {
    haystack: &'h Text,
    groups: Groups,
    static_len: Option<usize>,
}

impl<'h> Captures<'h> {
    pub(super) fn new(haystack: &'h Text, groups: Groups, static_len: Option<usize>) -> Self {
        Self {
            haystack,
            groups,
            static_len,
        }
    }

    /// Returns a group by index, or `None` if it does not exist or did not
    /// participate in the match.
    #[must_use]
    pub fn get(&self, i: usize) -> Option<Match<'h>> {
        let span = self.groups.get_group(i)?;
        Some(Match::new(self.haystack, span))
    }

    /// Returns the whole match, which is group 0.
    ///
    /// # Panics
    ///
    /// Never, because `Captures` always has a match.
    #[must_use]
    pub fn get_match(&self) -> Match<'h> {
        self.get(0).expect("group 0 always participates")
    }

    /// Returns a group by name, or `None` if it does not exist or did not
    /// participate in the match. A name that several groups share refers to
    /// the leftmost one.
    #[must_use]
    pub fn name(&self, name: &str) -> Option<Match<'h>> {
        let span = self.groups.get_group_by_name(&encode(name))?;
        Some(Match::new(self.haystack, span))
    }

    /// Returns the text of the whole match and of its `N` groups.
    ///
    /// # Panics
    ///
    /// Panics unless every match of the pattern has exactly `N` groups. See
    /// [`Regex::static_captures_len`].
    #[must_use]
    pub fn extract<const N: usize>(&self) -> (&'h Text, [&'h Text; N]) {
        let len = self
            .static_len
            .expect("number of capture groups can vary in a match")
            - 1;
        assert_eq!(N, len, "asked for {N} groups, but must ask for {len}");
        super::extract(&self.groups, self.haystack)
    }

    /// Appends a template with the syntax of [`Regex::replace_all`].
    /// An invalid template leaves `dst` unchanged.
    pub fn expand(&self, template: &Text, dst: &mut Buffer) {
        match translate(template, self.len() - 1) {
            Some(Replacement::Literal(text)) => super::append(dst, super::text(&text)),
            Some(Replacement::Expand(text)) => self.interpolate(super::text(&text), dst),
            None => {}
        }
    }

    /// Appends a template that is already in the syntax of `regex`.
    pub(super) fn interpolate(&self, template: &Text, dst: &mut Buffer) {
        super::interpolate(&self.groups, self.haystack, template, dst);
    }

    /// Iterates over all groups, starting with the whole match. Groups that
    /// did not participate are `None`.
    pub fn iter(&self) -> impl ExactSizeIterator<Item = Option<Match<'h>>> + FusedIterator {
        let haystack = self.haystack;
        let groups = self.groups.iter();
        groups.map(move |span| Some(Match::new(haystack, span?)))
    }

    /// Returns the number of groups, including group 0 and groups that did
    /// not participate.
    #[must_use]
    #[allow(clippy::len_without_is_empty)] // There is always group 0.
    pub fn len(&self) -> usize {
        self.groups.group_len()
    }
}

impl Index<usize> for Captures<'_> {
    type Output = Text;

    fn index(&self, i: usize) -> &Text {
        self.get(i)
            .unwrap_or_else(|| panic!("no group at index '{i}'"))
            .text()
    }
}

impl Index<&str> for Captures<'_> {
    type Output = Text;

    fn index(&self, name: &str) -> &Text {
        self.name(name)
            .unwrap_or_else(|| panic!("no group named '{name}'"))
            .text()
    }
}

/// Shows the index, name, range and text of each group.
impl fmt::Debug for Captures<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Captures").field(&DebugGroups(self)).finish()
    }
}

struct DebugGroups<'a>(&'a Captures<'a>);

impl fmt::Debug for DebugGroups<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let names = self.0.groups.group_info().pattern_names(PatternID::ZERO);
        let mut map = f.debug_map();
        for (i, (name, group)) in names.zip(self.0.iter()).enumerate() {
            match name.map(decode) {
                Some(name) => map.key(&format_args!("{i}/{name:?}")),
                None => map.key(&i),
            };
            match group {
                Some(m) => map.value(&format_args!(
                    "{}..{}/{:?}",
                    m.start,
                    m.end,
                    debug(m.text())
                )),
                None => map.value(&None::<()>),
            };
        }
        map.finish()
    }
}

/// Reusable storage for the offsets of capture groups. Create it with
/// [`Regex::capture_locations`] and fill it with [`Regex::captures_read`].
#[derive(Clone, Debug)]
pub struct CaptureLocations(pub(super) Groups);

impl CaptureLocations {
    /// Returns the start and end of a group in the last match, or `None` if
    /// the group does not exist or did not participate.
    #[must_use]
    pub fn get(&self, i: usize) -> Option<(usize, usize)> {
        let span = self.0.get_group(i)?;
        Some((span.start, span.end))
    }

    /// Returns the number of groups, including group 0, even before a match.
    #[must_use]
    #[allow(clippy::len_without_is_empty)] // There is always group 0.
    pub fn len(&self) -> usize {
        self.0.group_info().group_len(PatternID::ZERO)
    }
}

/// Non-overlapping matches from [`Regex::find_iter`].
#[derive(Debug)]
pub struct Matches<'r, 'h> {
    regex: &'r Regex,
    haystack: &'h Text,
    searcher: Searcher<'h>,
    stepper: Stepper,
}

impl<'r, 'h> Matches<'r, 'h> {
    pub(super) fn new(regex: &'r Regex, haystack: &'h Text) -> Self {
        Self {
            regex,
            haystack,
            searcher: Searcher::new(Input::new(haystack)),
            stepper: regex.stepper(),
        }
    }
}

impl<'h> Iterator for Matches<'_, 'h> {
    type Item = Match<'h>;

    fn next(&mut self) -> Option<Match<'h>> {
        loop {
            let m = self
                .searcher
                .advance(|input| Ok(self.regex.search(input.clone())))?;
            let matches_at = |at| self.regex.matches_at(self.haystack, at);
            if (self.stepper).keeps(self.haystack.as_ref(), (m.start(), m.end()), matches_at) {
                return Some(Match::new(self.haystack, m.span()));
            }
        }
    }
}

impl FusedIterator for Matches<'_, '_> {}

/// Non-overlapping matches from [`Regex::captures_iter`].
#[derive(Debug)]
pub struct CaptureMatches<'r, 'h> {
    regex: &'r Regex,
    haystack: &'h Text,
    searcher: Searcher<'h>,
    stepper: Stepper,
    groups: Groups,
}

impl<'r, 'h> CaptureMatches<'r, 'h> {
    pub(super) fn new(regex: &'r Regex, haystack: &'h Text) -> Self {
        Self {
            regex,
            haystack,
            searcher: Searcher::new(Input::new(haystack)),
            stepper: regex.stepper(),
            groups: regex.groups(),
        }
    }
}

impl<'h> Iterator for CaptureMatches<'_, 'h> {
    type Item = Captures<'h>;

    fn next(&mut self) -> Option<Captures<'h>> {
        loop {
            let m = self.searcher.advance(|input| {
                self.regex.search_groups(input.clone(), &mut self.groups);
                Ok(self.groups.get_match())
            })?;
            let matches_at = |at| self.regex.matches_at(self.haystack, at);
            if (self.stepper).keeps(self.haystack.as_ref(), (m.start(), m.end()), matches_at) {
                break;
            }
        }
        let groups = self.groups.clone();
        let static_len = self.regex.static_captures_len();
        Some(Captures::new(self.haystack, groups, static_len))
    }
}

impl FusedIterator for CaptureMatches<'_, '_> {}
