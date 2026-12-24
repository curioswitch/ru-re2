// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! Shared implementation of `Regex` and `RegexBuilder`. The crate root and
//! `bytes` each load this file with their own types and UTF-8 setting.

use alloc::string::String;
use alloc::sync::Arc;
use core::fmt;
use core::iter::FusedIterator;

use regex::Error;

use super::{
    CaptureLocations, InnerBuilder, InnerCaptureNames, InnerRegex, Match, Matches, Split, SplitN,
    Text, UTF8, longest,
};
use crate::error;
use crate::options::{Options, apply_options, builder_options};
use crate::re2::group_name::decode;
use crate::step::Stepper;

/// A compiled regular expression in RE2 syntax.
///
/// Use [`is_match`](Self::is_match) to test for a match,
/// [`find`](Self::find) to locate it, or
/// [`captures`](Self::captures) to extract groups. Replacements use
/// [RE2 template syntax](Self::replace_all).
///
/// For a library that takes a `regex` type, use [`AsRef`] to borrow the
/// underlying value or [`From`] to take it. That value has a translated
/// pattern, which can also differ in its capture names, and uses `regex`'s
/// template syntax.
#[derive(Clone)]
pub struct Regex {
    inner: InnerRegex,
    /// The original RE2 pattern, which can differ from the translation.
    pattern: Arc<str>,
    latin1: bool,
}

impl Regex {
    /// Compiles an RE2 pattern with the default options.
    ///
    /// For custom options, use [`RegexBuilder`].
    ///
    /// # Errors
    ///
    /// Returns an error if the pattern is invalid or exceeds a
    /// compilation limit.
    pub fn new(re: &str) -> Result<Self, Error> {
        RegexBuilder::new(re).build()
    }

    /// Returns the original RE2 pattern, before translation.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.pattern
    }

    /// Returns the names of the capture groups. Group 0 and other groups
    /// without a name are `None`. Several groups can have the same name.
    #[must_use]
    pub fn capture_names(&self) -> CaptureNames<'_> {
        CaptureNames(self.inner.capture_names())
    }

    /// Returns whether the pattern matches anywhere in `haystack`.
    #[inline]
    #[must_use]
    pub fn is_match(&self, haystack: &Text) -> bool {
        self.inner.is_match(haystack)
    }

    /// Like [`is_match`](Self::is_match), starting at the byte offset `start`.
    /// Assertions can see the text before `start`.
    ///
    /// # Panics
    /// Panics if `start` exceeds the length of the input by more than one.
    #[inline]
    #[must_use]
    pub fn is_match_at(&self, haystack: &Text, start: usize) -> bool {
        self.inner.is_match_at(haystack, start)
    }

    /// Returns the first match.
    #[inline]
    #[must_use]
    pub fn find<'h>(&self, haystack: &'h Text) -> Option<Match<'h>> {
        self.inner.find(haystack)
    }

    /// Like [`find`](Self::find), starting at the byte offset `start`.
    /// Assertions can see the text before `start`.
    ///
    /// # Panics
    /// Panics if `start` exceeds the length of the input by more than one.
    #[inline]
    #[must_use]
    pub fn find_at<'h>(&self, haystack: &'h Text, start: usize) -> Option<Match<'h>> {
        self.inner.find_at(haystack, start)
    }

    /// Iterates over non-overlapping matches.
    #[inline]
    #[must_use]
    pub fn find_iter<'r, 'h>(&'r self, haystack: &'h Text) -> Matches<'r, 'h> {
        super::find_iter(self, haystack)
    }

    /// Returns the byte offset where the search finds that there is a match.
    /// It can be before the end of the match that [`find`](Self::find) returns,
    /// and can change between releases.
    #[inline]
    #[must_use]
    pub fn shortest_match(&self, haystack: &Text) -> Option<usize> {
        self.inner.shortest_match(haystack)
    }

    /// Like [`shortest_match`](Self::shortest_match), starting at the byte
    /// offset `start`. Assertions can see the text before `start`.
    ///
    /// # Panics
    /// Panics if `start` exceeds the length of the input by more than one.
    #[inline]
    #[must_use]
    pub fn shortest_match_at(&self, haystack: &Text, start: usize) -> Option<usize> {
        self.inner.shortest_match_at(haystack, start)
    }

    /// Returns the text between matches.
    #[inline]
    #[must_use]
    pub fn split<'r, 'h>(&'r self, haystack: &'h Text) -> Split<'r, 'h> {
        super::split(self, haystack)
    }

    /// Like [`split`](Self::split), but returns at most `limit` parts. The
    /// last part is the rest of the input.
    #[inline]
    #[must_use]
    pub fn splitn<'r, 'h>(&'r self, haystack: &'h Text, limit: usize) -> SplitN<'r, 'h> {
        super::splitn(self, haystack, limit)
    }

    /// Creates storage for [`captures_read`](Self::captures_read).
    #[inline]
    #[must_use]
    pub fn capture_locations(&self) -> CaptureLocations {
        self.inner.capture_locations()
    }

    /// Like [`captures`](Self::captures), but writes the offsets of the groups
    /// to `locs` and returns the whole match. This avoids an allocation for
    /// each search.
    ///
    /// # Panics
    /// Can panic if `locs` is from another pattern.
    #[inline]
    pub fn captures_read<'h>(
        &self,
        locs: &mut CaptureLocations,
        haystack: &'h Text,
    ) -> Option<Match<'h>> {
        self.inner.captures_read(locs, haystack)
    }

    /// Like [`captures_read`](Self::captures_read), starting at the byte
    /// offset `start`. Assertions can see the text before `start`.
    ///
    /// # Panics
    /// Panics if `start` exceeds the length of the input by more than one. Can
    /// panic if `locs` is from another pattern.
    #[inline]
    pub fn captures_read_at<'h>(
        &self,
        locs: &mut CaptureLocations,
        haystack: &'h Text,
        start: usize,
    ) -> Option<Match<'h>> {
        self.inner.captures_read_at(locs, haystack, start)
    }

    /// Returns the number of capture groups, including group 0.
    #[inline]
    #[must_use]
    pub fn captures_len(&self) -> usize {
        self.inner.captures_len()
    }

    /// Returns the number of groups, including group 0, that participate in
    /// every match, or `None` if it depends on the match. It is also `None`
    /// if the pattern has a group under `{0}`, as in `(a){0}`.
    #[inline]
    #[must_use]
    pub fn static_captures_len(&self) -> Option<usize> {
        self.inner.static_captures_len()
    }

    /// `regex`'s alias of `capture_locations`, hidden for backward compatibility.
    #[doc(hidden)]
    #[must_use]
    pub fn locations(&self) -> CaptureLocations {
        self.capture_locations()
    }

    /// `regex`'s alias of `captures_read_at`, hidden for backward compatibility.
    #[doc(hidden)]
    pub fn read_captures_at<'h>(
        &self,
        locs: &mut CaptureLocations,
        haystack: &'h Text,
        start: usize,
    ) -> Option<Match<'h>> {
        self.captures_read_at(locs, haystack, start)
    }

    pub(super) fn stepper(&self) -> Stepper {
        Stepper::new(self.steps_as_regex())
    }

    /// Whether `regex` steps past an empty match as RE2 does.
    pub(super) fn steps_as_regex(&self) -> bool {
        UTF8 || self.latin1
    }

    /// Whether the first match from `at` starts there.
    pub(super) fn matches_at(&self, haystack: &Text, at: usize) -> bool {
        self.find_at(haystack, at).is_some_and(|m| m.start() == at)
    }
}

/// The names of the capture groups, from [`Regex::capture_names`].
#[derive(Clone, Debug)]
pub struct CaptureNames<'r>(InnerCaptureNames<'r>);

impl<'r> Iterator for CaptureNames<'r> {
    type Item = Option<&'r str>;

    fn next(&mut self) -> Option<Self::Item> {
        self.0.next().map(|name| name.map(decode))
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        self.0.size_hint()
    }
}

impl ExactSizeIterator for CaptureNames<'_> {}

impl FusedIterator for CaptureNames<'_> {}

impl AsRef<InnerRegex> for Regex {
    fn as_ref(&self) -> &InnerRegex {
        &self.inner
    }
}

impl From<Regex> for InnerRegex {
    fn from(regex: Regex) -> Self {
        regex.inner
    }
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

/// Configures a [`Regex`] before compilation.
///
/// Start with [`new`](Self::new), set options such as
/// [`case_insensitive`](Self::case_insensitive), then call
/// [`build`](Self::build).
#[derive(Clone, Debug)]
pub struct RegexBuilder {
    pub(crate) pattern: Arc<str>,
    pub(crate) options: Options,
}

impl RegexBuilder {
    /// Creates a builder for `pattern` with the default options.
    /// [`build`](Self::build) validates the pattern.
    #[must_use]
    pub fn new(pattern: &str) -> Self {
        Self {
            pattern: pattern.into(),
            options: Options::default(),
        }
    }

    builder_options!();

    /// Compiles the pattern with the current options.
    ///
    /// Reuse the result across searches.
    ///
    /// # Errors
    ///
    /// Returns an error if the pattern is invalid or exceeds a
    /// compilation limit.
    pub fn build(&self) -> Result<Regex, Error> {
        Ok(self.build_typed()?)
    }

    pub(crate) fn build_typed(&self) -> Result<Regex, error::Error> {
        let source = self.options.translate(&self.pattern)?;
        let (ordinary, limit) = self.options.config(UTF8).ordinary(source)?;
        let mut builder = InnerBuilder::new(&ordinary);
        apply_options!(&self.options, &mut builder);
        builder.nest_limit(limit);
        let inner = builder.build().map_err(|error| {
            // This has only the message of a parse error. Parse again to get
            // the kind.
            let mut config = self.options.config(UTF8);
            config.nest_limit(limit);
            match config.parse(&ordinary) {
                Err(error) => error.into(),
                Ok(_) => error::Error::Regex(error),
            }
        })?;
        Ok(Regex {
            inner,
            pattern: Arc::clone(&self.pattern),
            latin1: self.options.re2.latin1,
        })
    }

    /// Compiles the pattern for leftmost-longest matching, like RE2's
    /// `longest_match`. All the options of this builder apply.
    ///
    /// The result usually needs a second matcher, and the size limits apply
    /// to each of them.
    ///
    /// # Errors
    ///
    /// Returns an error if the pattern is invalid or exceeds a
    /// compilation limit.
    pub fn build_longest(&self) -> Result<longest::Regex, Error> {
        Ok(self.build_longest_typed()?)
    }

    pub(crate) fn build_longest_typed(&self) -> Result<longest::Regex, error::Error> {
        longest::Regex::compile(Arc::clone(&self.pattern), &self.options)
    }
}
