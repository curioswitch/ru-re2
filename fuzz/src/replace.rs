// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! Check replacement output when the engines choose different matches.
//!
//! [`Subject::explains`] and [`Subject::explains_iter`] validate the match
//! spans. [`replace_matches`] then expands the template over those spans.
//! The output must match the reconstructed bytes exactly.

use crate::api::Spans;
use crate::compare::Subject;
use crate::input::Anchor;
use re2_oracle::Regex;

#[cfg(test)]
mod tests;

/// Applies RE2's `Rewrite` (`re2/re2.cc:1030-1063`) to `rewrite` for one
/// match whose `spans` are over `text`. `\0` to `\9` give a group's text, or
/// nothing if the group did not take part in the match. `\\` gives a
/// backslash. Returns false and the output so far where RE2's `Rewrite`
/// fails: a group past `spans`, any other escape, or a trailing `\`.
#[must_use]
pub fn rewrite_match(text: &[u8], rewrite: &[u8], spans: &Spans) -> (bool, Vec<u8>) {
    let mut out = Vec::with_capacity(rewrite.len());
    let mut bytes = rewrite.iter();
    while let Some(&byte) = bytes.next() {
        if byte != b'\\' {
            out.push(byte);
            continue;
        }
        match bytes.next() {
            Some(&digit @ b'0'..=b'9') => match spans.get(usize::from(digit - b'0')) {
                Some(Some(span)) => out.extend_from_slice(&text[span.clone()]),
                Some(None) => {}
                None => return (false, out),
            },
            Some(b'\\') => out.push(b'\\'),
            _ => return (false, out),
        }
    }
    (true, out)
}

/// Returns the result and output of RE2's `Extract` for the first match. The
/// output starts as `text`, as in the C++ shim, and stays so without a match.
#[must_use]
pub fn extract(text: &[u8], rewrite: &[u8], first: Option<&Spans>) -> (bool, Vec<u8>) {
    first.map_or_else(
        || (false, text.to_vec()),
        |spans| rewrite_match(text, rewrite, spans),
    )
}

/// RE2's `MaxSubmatch`. If the regex has fewer groups, `Replace`,
/// `GlobalReplace` and `Extract` fail before they search.
#[must_use]
pub fn max_submatch(rewrite: &[u8]) -> usize {
    let mut bytes = rewrite.iter();
    let mut max = 0;
    while let Some(byte) = bytes.next() {
        if *byte == b'\\'
            && let Some(digit @ b'0'..=b'9') = bytes.next()
        {
            max = max.max(usize::from(digit - b'0'));
        }
    }
    max
}

/// Returns `text` with each of `matches` replaced by its [`rewrite_match`].
/// The matches must be in order and must not overlap. With only the first
/// match, this is RE2's `Replace` output. With the matches of the loop, it
/// is the `GlobalReplace` output, which copies the text between them
/// (`re2/re2.cc:472-535`) and ignores a failed rewrite. Returns `None` if the
/// matches are out of order.
#[must_use]
pub fn replace_matches(text: &[u8], rewrite: &[u8], matches: &[Spans]) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len());
    let mut at = 0;
    for spans in matches {
        let whole = spans.first()?.as_ref()?;
        out.extend_from_slice(text.get(at..whole.start)?);
        out.extend(rewrite_match(text, rewrite, spans).1);
        at = whole.end;
    }
    out.extend_from_slice(text.get(at..)?);
    Some(out)
}

/// Validates `rewrite` with RE2 using ru-re2's capture count.
/// If the counts differ, compile a substitute pattern with the requested
/// number of empty groups. Validation depends only on the count.
///
/// # Errors
///
/// Returns RE2's diagnostic for an invalid template.
///
/// # Panics
///
/// Panics if RE2 cannot compile the substitute pattern.
pub fn check_rewrite_string(re2: &Regex, rewrite: &[u8], groups: usize) -> Result<(), String> {
    if re2.number_of_capturing_groups() == groups {
        return re2.check_rewrite_string(rewrite);
    }
    let counted = Regex::new(&"()".repeat(groups)).expect("RE2 compiles empty groups");
    counted.check_rewrite_string(rewrite)
}

/// Combine a literal dollar reference with a numbered reference when
/// both regexes retain the group. RE2 uses one digit per reference.
#[must_use]
pub fn expand_rewrite(name: &str, index: usize, known: bool, groups: usize) -> Option<String> {
    if index > 9 {
        return None;
    }
    let mut rewrite = format!("${{{name}}}");
    if known && index <= groups {
        rewrite.push('\\');
        rewrite.push(char::from(b'0' + u8::try_from(index).ok()?));
    }
    Some(rewrite)
}

impl Subject<'_> {
    /// Checks the first match with [`Self::explains`] and verifies that
    /// expanding `rewrite` at that match reproduces `found` exactly.
    #[must_use]
    pub fn explains_replace(
        &self,
        re2: &Regex,
        rewrite: &[u8],
        found: &[u8],
        (first, width): (&Option<Spans>, usize),
    ) -> bool {
        let search = (0..self.text.len(), Anchor::Unanchored);
        replace_matches(self.text, rewrite, first.as_slice()).as_deref() == Some(found)
            && self.explains(re2, search, width, first.as_ref())
    }

    /// A difference in Extract must be exactly the expansion of an
    /// explained first match. See [`extract`].
    #[must_use]
    pub fn explains_extract(
        &self,
        re2: &Regex,
        rewrite: &[u8],
        found: &(bool, Vec<u8>),
        (first, width): (&Option<Spans>, usize),
    ) -> bool {
        let search = (0..self.text.len(), Anchor::Unanchored);
        extract(self.text, rewrite, first.as_ref()) == *found
            && self.explains(re2, search, width, first.as_ref())
    }

    /// Checks the replacement count and output bytes against `captures`,
    /// then validates the match sequence with [`Self::explains_iter`].
    #[must_use]
    pub fn explains_global_replace(
        &self,
        re2: &Regex,
        rewrite: &[u8],
        (found, count): (&[u8], usize),
        (captures, width): (&[Spans], usize),
    ) -> bool {
        count == captures.len()
            && replace_matches(self.text, rewrite, captures).as_deref() == Some(found)
            && self.explains_iter(re2, width, captures)
    }
}
