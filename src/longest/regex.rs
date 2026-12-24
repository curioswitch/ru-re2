// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! `Regex` and its search, split and replacement methods.

use alloc::borrow::Cow;
use alloc::string::String;
use alloc::sync::Arc;
use core::fmt;
use core::iter::FusedIterator;

use regex::Error;
use regex_automata::util::captures::Captures as Groups;
use regex_automata::util::primitives::PatternID;
use regex_automata::{Anchored, Input, Match as Found};

use super::replacer::{Replacer, splice};
use super::{
    CaptureLocations, CaptureMatches, Captures, Match, Matches, RegexBuilder, Split, SplitN, Text,
    UTF8,
};
use crate::error;
use crate::matcher::Matcher;
use crate::options::Options;
use crate::re2::group_name::decode;
use crate::rewrite::{Replacement, translate};
use crate::step::Stepper;

/// A compiled RE2 pattern that finds the leftmost-longest match.
///
/// The methods work like those of the leftmost-first `Regex` in the parent
/// module, but this type has no underlying `regex` value.
#[derive(Clone)]
pub struct Regex {
    matcher: Matcher,
    /// The original RE2 pattern, which can differ from the translation.
    pattern: Arc<str>,
    latin1: bool,
}

impl Regex {
    /// Compiles an RE2 pattern with the default options.
    ///
    /// For custom options, use [`RegexBuilder::build_longest`].
    ///
    /// # Errors
    ///
    /// Returns an error if the pattern is invalid or exceeds a
    /// compilation limit.
    pub fn new(re: &str) -> Result<Self, Error> {
        RegexBuilder::new(re).build_longest()
    }

    pub(crate) fn compile(pattern: Arc<str>, options: &Options) -> Result<Self, error::Error> {
        let source = options.translate(&pattern)?;
        let mut config = options.config(UTF8);
        let (hir, _) = config.parse_search(&source)?;
        let matcher = Matcher::new(&hir, config.meta)?;
        Ok(Self {
            matcher,
            pattern,
            latin1: options.re2.latin1,
        })
    }

    /// Returns the original RE2 pattern.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.pattern
    }

    /// Returns whether the pattern matches anywhere in `haystack`.
    #[must_use]
    pub fn is_match(&self, haystack: &Text) -> bool {
        self.is_match_at(haystack, 0)
    }

    /// Like [`is_match`](Self::is_match), starting at the byte offset `start`.
    /// Assertions can see the text before `start`.
    ///
    /// # Panics
    /// Panics if `start` exceeds the length of the input by more than one.
    #[must_use]
    pub fn is_match_at(&self, haystack: &Text, start: usize) -> bool {
        self.matcher.first.is_match(input(haystack, start))
    }

    /// Returns the first match.
    #[must_use]
    pub fn find<'h>(&self, haystack: &'h Text) -> Option<Match<'h>> {
        self.find_at(haystack, 0)
    }

    /// Like [`find`](Self::find), starting at the byte offset `start`.
    /// Assertions can see the text before `start`.
    ///
    /// # Panics
    /// Panics if `start` exceeds the length of the input by more than one.
    #[must_use]
    pub fn find_at<'h>(&self, haystack: &'h Text, start: usize) -> Option<Match<'h>> {
        let found = self.search(input(haystack, start))?;
        Some(Match::new(haystack, found.span()))
    }

    /// Iterates over non-overlapping matches.
    #[must_use]
    pub fn find_iter<'r, 'h>(&'r self, haystack: &'h Text) -> Matches<'r, 'h> {
        Matches::new(self, haystack)
    }

    /// Returns the first match and its capture groups.
    #[must_use]
    pub fn captures<'h>(&self, haystack: &'h Text) -> Option<Captures<'h>> {
        self.captures_at(haystack, 0)
    }

    /// Like [`captures`](Self::captures), starting at the byte offset `start`.
    /// Assertions can see the text before `start`.
    ///
    /// # Panics
    /// Panics if `start` exceeds the length of the input by more than one.
    #[must_use]
    pub fn captures_at<'h>(&self, haystack: &'h Text, start: usize) -> Option<Captures<'h>> {
        let mut groups = self.groups();
        self.search_groups(input(haystack, start), &mut groups)
            .then(|| Captures::new(haystack, groups, self.static_captures_len()))
    }

    /// Iterates over non-overlapping matches and their capture groups.
    #[must_use]
    pub fn captures_iter<'r, 'h>(&'r self, haystack: &'h Text) -> CaptureMatches<'r, 'h> {
        CaptureMatches::new(self, haystack)
    }

    /// Creates storage for [`captures_read`](Self::captures_read).
    #[must_use]
    pub fn capture_locations(&self) -> CaptureLocations {
        CaptureLocations(self.groups())
    }

    /// Like [`captures`](Self::captures), but writes the offsets of the groups
    /// to `locs` and returns the whole match. This avoids an allocation for
    /// each search.
    pub fn captures_read<'h>(
        &self,
        locs: &mut CaptureLocations,
        haystack: &'h Text,
    ) -> Option<Match<'h>> {
        self.captures_read_at(locs, haystack, 0)
    }

    /// Like [`captures_read`](Self::captures_read), starting at the byte
    /// offset `start`. Assertions can see the text before `start`. If `locs` is
    /// from another pattern, its contents are unspecified.
    ///
    /// # Panics
    /// Panics if `start` exceeds the length of the input by more than one.
    pub fn captures_read_at<'h>(
        &self,
        locs: &mut CaptureLocations,
        haystack: &'h Text,
        start: usize,
    ) -> Option<Match<'h>> {
        self.search_groups(input(haystack, start), &mut locs.0);
        Some(Match::new(haystack, locs.0.get_match()?.span()))
    }

    /// Returns the text between matches.
    #[must_use]
    pub fn split<'r, 'h>(&'r self, haystack: &'h Text) -> Split<'r, 'h> {
        Split::new(self.find_iter(haystack), haystack)
    }

    /// Like [`split`](Self::split), but returns at most `limit` parts. The
    /// last part is the rest of the input.
    #[must_use]
    pub fn splitn<'r, 'h>(&'r self, haystack: &'h Text, limit: usize) -> SplitN<'r, 'h> {
        SplitN::new(self.split(haystack), limit)
    }

    /// Replaces the first match. See [`replace_all`](Self::replace_all) for template syntax.
    pub fn replace<'h, R: Replacer>(&self, haystack: &'h Text, rep: R) -> Cow<'h, Text> {
        self.replacen(haystack, 1, rep)
    }

    /// Replaces every non-overlapping match.
    ///
    /// In a template, `\0` inserts the whole match, `\1` through `\9` insert
    /// individual groups, and `\\` inserts a backslash. Each reference uses
    /// one digit. Unmatched groups contribute nothing. Dollar signs are literal.
    ///
    /// An invalid escape or a reference to a nonexistent group leaves the
    /// input unchanged. Use [`NoExpand`](crate::NoExpand) or
    /// [`bytes::NoExpand`](crate::bytes::NoExpand) to insert arbitrary text
    /// literally. A callback receives [`Captures`] and returns literal
    /// replacement text.
    pub fn replace_all<'h, R: Replacer>(&self, haystack: &'h Text, rep: R) -> Cow<'h, Text> {
        self.replacen(haystack, 0, rep)
    }

    /// Replaces at most `limit` matches, or all matches if `limit` is zero.
    /// See [`replace_all`](Self::replace_all) for template syntax.
    pub fn replacen<'h, R: Replacer>(
        &self,
        haystack: &'h Text,
        limit: usize,
        mut rep: R,
    ) -> Cow<'h, Text> {
        let literal = |text: &Text| {
            let matches = self.find_iter(haystack).map(|m| (m.range(), ()));
            splice(haystack, limit, matches, |(), dst| super::append(dst, text))
        };
        let captures = || {
            self.captures_iter(haystack)
                .map(|caps| (caps.get_match().range(), caps))
        };
        if let Some(template) = rep.template() {
            return match translate(template, self.captures_len() - 1) {
                Some(Replacement::Literal(text)) => literal(super::text(&text)),
                Some(Replacement::Expand(text)) => {
                    splice(haystack, limit, captures(), |caps, dst| {
                        caps.interpolate(super::text(&text), dst);
                    })
                }
                None => Cow::Borrowed(haystack),
            };
        }
        if let Some(text) = rep.no_expansion() {
            return literal(&text);
        }
        splice(haystack, limit, captures(), |caps, dst| {
            rep.replace_append(caps, dst);
        })
    }

    /// Returns the names of the capture groups. Group 0 and other groups
    /// without a name are `None`. Several groups can have the same name.
    pub fn capture_names(&self) -> impl ExactSizeIterator<Item = Option<&str>> + FusedIterator {
        self.matcher
            .first
            .group_info()
            .pattern_names(PatternID::ZERO)
            .map(|name| name.map(decode))
    }

    /// Returns the number of capture groups, including group 0.
    #[must_use]
    pub fn captures_len(&self) -> usize {
        self.matcher.first.group_info().group_len(PatternID::ZERO)
    }

    /// Returns the number of groups, including group 0, that participate in
    /// every match, or `None` if it depends on the match. It is also `None`
    /// if the pattern has a group under `{0}`, as in `(a){0}`.
    #[must_use]
    pub fn static_captures_len(&self) -> Option<usize> {
        self.matcher.first.static_captures_len()
    }

    pub(super) fn stepper(&self) -> Stepper {
        Stepper::new(UTF8 || self.latin1)
    }

    pub(super) fn matches_at(&self, haystack: &Text, at: usize) -> bool {
        let input = input(haystack, at).anchored(Anchored::Yes);
        self.matcher.first.is_match(input)
    }

    pub(super) fn groups(&self) -> Groups {
        self.matcher.first.create_captures()
    }

    pub(super) fn search(&self, input: Input<'_>) -> Option<Found> {
        let mut slots = [None; 2];
        let first = &self.matcher.first;
        if !self.matcher.search_longest(first, input, &mut slots) {
            return None;
        }
        let [start, end] = slots.map(|slot| slot.expect("the range of a match").get());
        Some(Found::must(0, start..end))
    }

    /// Without a match, `groups` has none either.
    pub(super) fn search_groups(&self, input: Input<'_>, groups: &mut Groups) -> bool {
        let first = &self.matcher.first;
        let slots = groups.slots_mut();
        let found = self.matcher.search_longest(first, input, slots);
        groups.set_pattern(found.then_some(PatternID::ZERO));
        found
    }
}

fn input(haystack: &Text, start: usize) -> Input<'_> {
    Input::new(haystack).span(start..haystack.len())
}

/// Shows the RE2 pattern.
impl fmt::Display for Regex {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Shows the original RE2 pattern.
impl fmt::Debug for Regex {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Regex").field(&self.as_str()).finish()
    }
}

impl core::str::FromStr for Regex {
    type Err = Error;

    fn from_str(s: &str) -> Result<Self, Error> {
        Self::new(s)
    }
}

impl TryFrom<&str> for Regex {
    type Error = Error;

    fn try_from(s: &str) -> Result<Self, Error> {
        Self::new(s)
    }
}

impl TryFrom<String> for Regex {
    type Error = Error;

    fn try_from(s: String) -> Result<Self, Error> {
        Self::new(&s)
    }
}
