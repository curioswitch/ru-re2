// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! Replacement methods shared by the string and byte APIs.

use alloc::borrow::Cow;
use core::iter::FusedIterator;
use core::ops::Index;

use super::replacer::{Replacer, splice};
use super::{
    Buffer, InnerCaptureMatches, InnerCaptures, Match, NoExpand, Regex, SubCaptureMatches, Text,
};
use crate::re2::group_name::encode;
use crate::rewrite::{Replacement, translate};
use crate::step::Stepper;

impl Regex {
    /// Returns the first match and its capture groups.
    #[must_use]
    pub fn captures<'h>(&self, haystack: &'h Text) -> Option<Captures<'h>> {
        self.as_ref().captures(haystack).map(Captures)
    }

    /// Like [`captures`](Self::captures), starting at the byte offset `start`.
    /// Assertions can see the text before `start`.
    ///
    /// # Panics
    /// Panics if `start` exceeds the length of the input by more than one.
    #[must_use]
    pub fn captures_at<'h>(&self, haystack: &'h Text, start: usize) -> Option<Captures<'h>> {
        self.as_ref().captures_at(haystack, start).map(Captures)
    }

    /// Iterates over non-overlapping matches and their capture groups.
    #[must_use]
    pub fn captures_iter<'r, 'h>(&'r self, haystack: &'h Text) -> CaptureMatches<'r, 'h> {
        CaptureMatches {
            inner: self.as_ref().captures_iter(haystack),
            regex: self,
            haystack,
            stepper: self.stepper(),
        }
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
    /// input unchanged. Use [`NoExpand`] to insert arbitrary text literally.
    /// A callback receives [`Captures`] and returns literal replacement text.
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
        let captures = || {
            self.captures_iter(haystack)
                .map(|caps| (caps.get_match().range(), caps))
        };
        if let Some(template) = rep.template() {
            return match translate(template, self.captures_len() - 1) {
                Some(Replacement::Literal(text)) => {
                    self.replace_literal(haystack, limit, super::text(&text))
                }
                Some(Replacement::Expand(text)) if self.steps_as_regex() => {
                    self.as_ref().replacen(haystack, limit, super::text(&text))
                }
                Some(Replacement::Expand(text)) => {
                    splice(haystack, limit, captures(), |caps, dst| {
                        caps.0.expand(super::text(&text), dst);
                    })
                }
                None => Cow::Borrowed(haystack),
            };
        }
        if let Some(text) = rep.no_expansion() {
            return self.replace_literal(haystack, limit, &text);
        }

        // Custom replacers receive our Captures so expand() also uses RE2 syntax.
        splice(haystack, limit, captures(), |caps, dst| {
            rep.replace_append(caps, dst);
        })
    }

    fn replace_literal<'h>(&self, haystack: &'h Text, limit: usize, text: &Text) -> Cow<'h, Text> {
        if self.steps_as_regex() {
            return self.as_ref().replacen(haystack, limit, NoExpand(text));
        }
        let matches = self.find_iter(haystack).map(|m| (m.range(), ()));
        splice(haystack, limit, matches, |(), dst| super::append(dst, text))
    }
}

/// The capture groups of one match. Group 0 is the whole match.
///
/// Indexing by a number or a name returns the text of a group. It panics if
/// the group does not exist or did not participate in the match.
#[derive(Debug)]
pub struct Captures<'h>(InnerCaptures<'h>);

/// Borrows the underlying value, which has the translated capture names and
/// uses `regex`'s template syntax.
impl<'h> AsRef<InnerCaptures<'h>> for Captures<'h> {
    fn as_ref(&self) -> &InnerCaptures<'h> {
        &self.0
    }
}

impl<'h> Captures<'h> {
    /// Returns a group by index, or `None` if it does not exist or did not
    /// participate in the match.
    #[inline]
    #[must_use]
    pub fn get(&self, i: usize) -> Option<Match<'h>> {
        self.0.get(i)
    }

    /// Returns the whole match, which is group 0.
    #[inline]
    #[must_use]
    pub fn get_match(&self) -> Match<'h> {
        self.0.get_match()
    }

    /// Returns a group by name, or `None` if it does not exist or did not
    /// participate in the match. A name that several groups share refers to
    /// the leftmost one.
    #[must_use]
    pub fn name(&self, name: &str) -> Option<Match<'h>> {
        self.0.name(&encode(name))
    }

    /// Returns the text of the whole match and of its `N` groups.
    ///
    /// # Panics
    ///
    /// Panics unless every match of the pattern has exactly `N` groups. See
    /// [`Regex::static_captures_len`].
    #[inline]
    #[must_use]
    pub fn extract<const N: usize>(&self) -> (&'h Text, [&'h Text; N]) {
        self.0.extract()
    }

    /// Iterates over all groups, starting with the whole match. Groups that
    /// did not participate are `None`.
    #[inline]
    #[must_use]
    #[allow(clippy::iter_without_into_iter)] // `regex` has no such impl.
    pub fn iter<'c>(&'c self) -> SubCaptureMatches<'c, 'h> {
        self.0.iter()
    }

    /// Returns the number of groups, including group 0 and groups that did
    /// not participate.
    #[inline]
    #[must_use]
    #[allow(clippy::len_without_is_empty)] // There is always group 0.
    pub fn len(&self) -> usize {
        self.0.len()
    }

    /// Appends a template using the same RE2 syntax as [`Regex::replace_all`].
    /// An invalid template leaves `dst` unchanged.
    pub fn expand(&self, template: &Text, dst: &mut Buffer) {
        match translate(template, self.len() - 1) {
            Some(Replacement::Literal(text)) => super::append(dst, super::text(&text)),
            Some(Replacement::Expand(text)) => self.0.expand(super::text(&text), dst),
            None => {}
        }
    }
}

impl Index<usize> for Captures<'_> {
    type Output = Text;

    fn index(&self, i: usize) -> &Text {
        &self.0[i]
    }
}

impl Index<&str> for Captures<'_> {
    type Output = Text;

    fn index(&self, name: &str) -> &Text {
        self.name(name)
            .unwrap_or_else(|| panic!("no group named '{name}'"))
            .into()
    }
}

/// Non-overlapping matches from [`Regex::captures_iter`].
#[derive(Debug)]
pub struct CaptureMatches<'r, 'h> {
    inner: InnerCaptureMatches<'r, 'h>,
    regex: &'r Regex,
    haystack: &'h Text,
    stepper: Stepper,
}

impl<'h> Iterator for CaptureMatches<'_, 'h> {
    type Item = Captures<'h>;

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        loop {
            let caps = Captures(self.inner.next()?);
            let matches_at = |at| self.regex.matches_at(self.haystack, at);
            let m = caps.get_match();
            if self
                .stepper
                .keeps(self.haystack.as_ref(), (m.start(), m.end()), matches_at)
            {
                return Some(caps);
            }
        }
    }
}

impl FusedIterator for CaptureMatches<'_, '_> {}
