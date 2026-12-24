// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! Shared implementation of `RegexSet` and `RegexSetBuilder`. The crate root and
//! `bytes` each load this file with their own types and UTF-8 setting.

use alloc::borrow::Cow;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::fmt;

use regex::Error;

use super::{InnerRegexSet, InnerSetBuilder, SetMatches, Text, UTF8};
use crate::error;
#[cfg(feature = "__ru_re2_internal_ffi__")]
use crate::ffi::Anchor;
use crate::options::{Options, apply_options, builder_options};

/// A set of RE2 patterns that can be searched in a single pass.
///
/// Use [`is_match`](Self::is_match) to check whether any pattern
/// matches or [`matches`](Self::matches) to get the indices of
/// all matching patterns. Indices start at zero and follow the order
/// of [`patterns`](Self::patterns).
///
/// To find positions or capture groups, compile the matching pattern
/// as a single `Regex` and search the input again.
///
/// For a library that takes a `regex` type, use [`AsRef`] to borrow the
/// underlying value or [`From`] to take it. That value has the translated
/// patterns.
#[derive(Clone)]
pub struct RegexSet {
    inner: InnerRegexSet,
    /// The patterns as given, in RE2 syntax.
    patterns: Arc<Vec<String>>,
}

impl RegexSet {
    /// Compiles a set of RE2 patterns with the default options.
    ///
    /// # Errors
    ///
    /// Returns an error if a pattern is invalid or the set exceeds a
    /// compilation limit.
    pub fn new<I, S>(exprs: I) -> Result<Self, Error>
    where
        S: AsRef<str>,
        I: IntoIterator<Item = S>,
    {
        RegexSetBuilder::new(exprs).build()
    }

    /// Creates a set with no patterns. It matches nothing.
    #[must_use]
    pub fn empty() -> Self {
        Self {
            inner: InnerRegexSet::empty(),
            patterns: Arc::default(),
        }
    }

    /// Returns the original RE2 patterns in insertion order.
    #[must_use]
    pub fn patterns(&self) -> &[String] {
        &self.patterns
    }

    /// Returns whether any pattern matches anywhere in `haystack`.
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

    /// Returns which patterns match anywhere in `haystack`.
    #[inline]
    #[must_use]
    pub fn matches(&self, haystack: &Text) -> SetMatches {
        self.inner.matches(haystack)
    }

    /// Like [`matches`](Self::matches), starting at the byte offset `start`.
    /// Assertions can see the text before `start`.
    ///
    /// # Panics
    /// Panics if `start` exceeds the length of the input by more than one.
    #[inline]
    #[must_use]
    pub fn matches_at(&self, haystack: &Text, start: usize) -> SetMatches {
        self.inner.matches_at(haystack, start)
    }

    /// Returns the number of patterns.
    #[inline]
    #[must_use]
    pub fn len(&self) -> usize {
        self.inner.len()
    }

    /// Returns whether the set has no patterns.
    #[inline]
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.inner.is_empty()
    }

    /// Hidden in `regex` too, for backward compatibility.
    #[doc(hidden)]
    pub fn matches_read_at(&self, matches: &mut [bool], haystack: &Text, start: usize) -> bool {
        self.inner.matches_read_at(matches, haystack, start)
    }

    /// `regex`'s alias of `matches_read_at`, hidden for backward compatibility.
    #[doc(hidden)]
    pub fn read_matches_at(&self, matches: &mut [bool], haystack: &Text, start: usize) -> bool {
        self.matches_read_at(matches, haystack, start)
    }
}

impl Default for RegexSet {
    fn default() -> Self {
        Self::empty()
    }
}

impl AsRef<InnerRegexSet> for RegexSet {
    fn as_ref(&self) -> &InnerRegexSet {
        &self.inner
    }
}

impl From<RegexSet> for InnerRegexSet {
    fn from(set: RegexSet) -> Self {
        set.inner
    }
}

/// Shows the original RE2 patterns.
impl fmt::Debug for RegexSet {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "RegexSet({:?})", self.patterns())
    }
}

/// Configures a [`RegexSet`] before compilation.
///
/// Pass patterns to [`new`](Self::new) or [`add`](Self::add) them
/// individually. All patterns share the same options.
#[derive(Clone, Debug)]
pub struct RegexSetBuilder {
    // A successful build shares this snapshot until the next add.
    patterns: Arc<Vec<String>>,
    #[cfg(feature = "__ru_re2_internal_ffi__")]
    pub(crate) anchor: Anchor,
    pub(crate) options: Options,
}

impl RegexSetBuilder {
    /// Creates a builder with the given patterns and default options.
    /// [`build`](Self::build) validates these patterns.
    pub fn new<I, S>(patterns: I) -> Self
    where
        S: AsRef<str>,
        I: IntoIterator<Item = S>,
    {
        Self {
            patterns: Arc::new(patterns.into_iter().map(|p| p.as_ref().into()).collect()),
            #[cfg(feature = "__ru_re2_internal_ffi__")]
            anchor: Anchor::Unanchored,
            options: Options::default(),
        }
    }

    /// Validates `pattern` with the current options, adds it to the
    /// set and returns its zero-based index.
    ///
    /// [`build`](Self::build) checks all patterns again with the final
    /// options and applies the size limit to the set as a whole.
    ///
    /// # Errors
    ///
    /// Returns an error and leaves the builder unchanged if `pattern`
    /// is invalid.
    pub fn add(&mut self, pattern: &str) -> Result<usize, Error> {
        Ok(self.add_typed(Cow::Borrowed(pattern))?)
    }

    /// Like [`add`](Self::add), but returns the crate's own error type.
    pub(crate) fn add_typed(&mut self, pattern: Cow<'_, str>) -> Result<usize, error::Error> {
        let translated = self.options.translate(&pattern)?;
        self.options.config(UTF8).parse(&translated)?;
        Arc::make_mut(&mut self.patterns).push(pattern.into_owned());
        Ok(self.patterns.len() - 1)
    }

    builder_options!();

    /// Compiles the set with the current options. Later changes to the
    /// builder leave this set unchanged.
    ///
    /// # Errors
    ///
    /// Returns an error if a pattern is invalid or the set exceeds a
    /// compilation limit.
    pub fn build(&self) -> Result<RegexSet, Error> {
        Ok(RegexSet {
            inner: self.build_typed()?,
            patterns: Arc::clone(&self.patterns),
        })
    }

    /// The bindings only need the matcher and the typed error.
    pub(crate) fn build_typed(&self) -> Result<InnerRegexSet, error::Error> {
        let config = self.options.config(UTF8);
        // A set has one nesting limit for every pattern. Check all
        // inputs at the caller's limit before adding any wrapper.
        let mut extra = 0;
        #[cfg(feature = "__ru_re2_internal_ffi__")]
        if self.anchor != Anchor::Unanchored {
            extra = 2;
        }
        if UTF8 && self.patterns.iter().any(|p| p.contains(r"\B")) {
            extra += crate::compile::EXTRA_NESTING;
        }
        let translated = self
            .patterns
            .iter()
            .map(|pattern| {
                let pattern = self.options.translate(pattern)?;
                let pattern = if extra == 0 {
                    pattern
                } else {
                    config.set_pattern(pattern)?
                };
                #[cfg(feature = "__ru_re2_internal_ffi__")]
                let pattern = self.anchor.wrap(pattern);
                Ok(pattern)
            })
            .collect::<Result<Vec<_>, error::Error>>()?;
        let mut builder = InnerSetBuilder::new(translated);
        apply_options!(&self.options, &mut builder);
        if extra > 0 {
            builder.nest_limit(config.get_nest_limit().saturating_add(extra));
        }
        builder.build().map_err(error::Error::Regex)
    }
}
