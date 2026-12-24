// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! How the iterators over bytes move past an empty match.

/// Drops the empty matches that `regex` finds only because its iterators over
/// bytes step one byte past an empty match. RE2 steps one UTF-8 character, or
/// one byte in Latin-1 and in malformed UTF-8.
///
/// Dropping them is the same as stepping by characters. Only an empty match
/// can start inside a character, and `regex` goes on to search every position
/// up to the end of that character.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Stepper {
    /// Whether `regex` already steps as RE2 does.
    exact: bool,
    /// The last match that was kept.
    last: Option<(usize, usize)>,
}

impl Stepper {
    /// `exact` is true for `&str` and Latin-1.
    pub(crate) fn new(exact: bool) -> Self {
        Self { exact, last: None }
    }

    /// Whether RE2 also finds `start..end`, the next match from `regex`'s
    /// iterator. `matches_at` returns whether the pattern matches at a
    /// position.
    #[inline]
    pub(crate) fn keeps(
        &mut self,
        haystack: &[u8],
        (start, end): (usize, usize),
        matches_at: impl FnOnce(usize) -> bool,
    ) -> bool {
        if self.exact {
            return true;
        }
        if start == end && self.skips(haystack, start, matches_at) {
            return false;
        }
        self.last = Some((start, end));
        true
    }

    /// Whether `at` is inside the character after the last match, and the
    /// search from the end of that match found an empty match there first.
    /// Without one, the search itself reached `at`, as RE2's does.
    fn skips(&self, haystack: &[u8], at: usize, matches_at: impl FnOnce(usize) -> bool) -> bool {
        let Some((start, end)) = self.last else {
            return false;
        };
        haystack.get(at).is_some_and(|byte| byte & 0xC0 == 0x80)
            && at < end + char_len(&haystack[end..])
            // The search finds an empty match again from its own position.
            && (start == end || matches_at(end))
    }
}

/// The length of the UTF-8 character at the start of `text`, or 1 if there is
/// none.
fn char_len(text: &[u8]) -> usize {
    text[..text.len().min(4)]
        .utf8_chunks()
        .next()
        .and_then(|chunk| chunk.valid().chars().next())
        .map_or(1, char::len_utf8)
}
