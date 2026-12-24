// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! Compare captures and match sequences against the selected RE2 pattern.
//!
//! [`Subject`] checks discrepancies against Go and the rules in
//! [`crate::differences`]. The helpers here reproduce RE2's iteration, UTF-8
//! boundary checks and searches on malformed input.

use std::ops::Range;

use crate::api::{BytesApi, Spans};
use crate::differences::{self, rune_len};
use crate::input::{self, Options};
use crate::oracle::{Context, re2_anchor};
use re2_oracle::{Anchor, Regex};

mod subject;
#[cfg(test)]
mod tests;

pub use subject::{Reference, Subject};

/// Returns RE2's matches in `text` as its `GlobalReplace` loop finds them
/// (`re2/re2.cc:484-524`). Each search starts where the last match ended,
/// with all of `text` as context. An empty match at the end of the last
/// match is skipped by stepping one rune, or one byte under Latin-1. Each
/// entry has all groups.
///
/// # Panics
///
/// Never panics, because RE2 sets group 0 on a match.
#[must_use]
pub fn re2_matches(re2: &Regex, text: &[u8], latin1: bool) -> Vec<Spans> {
    let search = |at| re2.match_spans(text, at, text.len(), Anchor::Unanchored);
    iterate(text, search, step(latin1))
}

/// Returns how far RE2's `GlobalReplace` steps past an empty match at the
/// end of the previous match. It steps one character, or one byte under
/// Latin-1.
pub(crate) fn step(latin1: bool) -> fn(&[u8]) -> usize {
    if latin1 { |_| 1 } else { rune_len }
}

/// Returns the matches of `GlobalReplace`'s loop over `text`. `search(at)`
/// is the unanchored search from `at` to the end. `step(rest)` returns how
/// far to step past an empty match at the end of the last match, where
/// `rest` is the text from that position.
pub(crate) fn iterate(
    text: &[u8],
    mut search: impl FnMut(usize) -> Option<Spans>,
    step: impl Fn(&[u8]) -> usize,
) -> Vec<Spans> {
    let mut matches = Vec::new();
    let (mut at, mut last_end) = (0, None);
    while at <= text.len() {
        let Some(spans) = search(at) else {
            break;
        };
        let whole = spans[0].as_ref().expect("group 0 is set on a match");
        if whole.is_empty() && Some(whole.start) == last_end {
            at += step(&text[at..]);
            continue;
        }
        at = whole.end;
        last_end = Some(at);
        matches.push(spans);
    }
    matches
}

/// The `str_char_boundary` prediction: the answer of a `&str` regex
/// to RE2's search of `range` of `text`.
///
/// - If all of RE2's positions are on character boundaries, this is RE2's
///   answer.
/// - Otherwise the search continues from one byte past the start of the
///   match, as `regex` continues past an empty match inside a character.
///
/// # Panics
///
/// Never panics, because RE2 sets group 0 on a match.
#[must_use]
pub fn on_boundaries(re2: &Regex, text: &[u8], range: Range<usize>) -> Option<Spans> {
    let mut start = range.start;
    while start <= range.end {
        let spans = re2.match_spans(text, start, range.end, Anchor::Unanchored)?;
        if !differences::inside_character(text, &spans) {
            return Some(spans);
        }
        start = spans[0].as_ref().expect("group 0 is set on a match").start + 1;
    }
    None
}

/// The `str_char_boundary` prediction for iterating. It returns RE2's
/// matches in `text` as [`re2_matches`] finds them, with each search continued as
/// [`on_boundaries`] does.
#[must_use]
pub fn matches_on_boundaries(re2: &Regex, text: &[u8]) -> Vec<Spans> {
    iterate(
        text,
        |at| on_boundaries(re2, text, at..text.len()),
        rune_len,
    )
}

/// Returns the whole-match span of each match.
///
/// # Panics
///
/// Panics if group 0 of a match is unset.
#[must_use]
pub fn whole(matches: &[Spans]) -> Vec<Range<usize>> {
    matches
        .iter()
        .map(|spans| spans[0].clone().expect("group 0 is set on a match"))
        .collect()
}

/// The number of spans to compare in each match, including the whole match.
/// Returns `None` if the numbers of groups are not as expected. They are the
/// same, except that ru-re2 has none with `never_capture`.
#[must_use]
pub fn same_groups(re2: usize, ours: usize, options: &Options) -> Option<usize> {
    let expected = if options.never_capture { 0 } else { re2 };
    (ours == expected).then_some(ours + 1)
}

/// Cuts `spans` to `width` spans.
#[must_use]
pub fn groups(spans: Option<Spans>, width: usize) -> Option<Spans> {
    spans.map(|mut spans| {
        spans.truncate(width);
        spans
    })
}

/// Cuts each of `matches` to `width` spans.
#[must_use]
pub fn cut(mut matches: Vec<Spans>, width: usize) -> Vec<Spans> {
    for spans in &mut matches {
        spans.truncate(width);
    }
    matches
}

/// Cuts `spans` to at most `submatches` spans.
#[must_use]
pub fn truncate<T>(spans: Option<&[T]>, submatches: usize) -> Option<&[T]> {
    spans.map(|spans| &spans[..submatches.min(spans.len())])
}

/// Masks malformed UTF-8 sequences that RE2 can consume as characters.
/// Returns `None` for Latin-1 or when no masking is needed.
///
/// Verify that masking preserves all ru-re2 matches. RE2 may change a
/// match only if it consumed a masked sequence, or if its iterator
/// stepped over a surrogate after an empty match.
pub fn loose_utf8_text(
    context: &Context<'_>,
    re2: &Regex,
    ours: &dyn BytesApi,
    searches: &[(Range<usize>, input::Anchor)],
) -> Option<Vec<u8>> {
    let text = context.text;
    if context.options.latin1 {
        return None;
    }
    let masked = differences::mask_loose_utf8(text)?;
    let whole_text = (0..text.len(), input::Anchor::Unanchored);
    for (range, anchor) in searches.iter().chain([&whole_text]) {
        let search = |text: &[u8]| ours.captures_range(text, range.clone(), *anchor);
        let (in_text, in_masked) = (search(text), search(&masked));
        if in_text != in_masked {
            context.disagree("loose_utf8 masked (ours)", &in_text, &in_masked);
        }
        let search =
            |text: &[u8]| re2.match_spans(text, range.start, range.end, re2_anchor(*anchor));
        let (in_text, in_masked) = (search(text), search(&masked));
        if in_text != in_masked && !differences::loose_utf8(text, in_text.iter().flatten(), false) {
            context.disagree("loose_utf8 masked (RE2)", &in_text, &in_masked);
        }
    }
    let (in_text, in_masked) = (ours.captures_iter(text), ours.captures_iter(&masked));
    if in_text != in_masked {
        context.disagree("loose_utf8 masked iterating (ours)", &in_text, &in_masked);
    }
    let (in_text, in_masked) = (
        re2_matches(re2, text, false),
        re2_matches(re2, &masked, false),
    );
    if !loose_iteration(text, &in_text, &in_masked) {
        context.disagree("loose_utf8 masked iterating (RE2)", &in_text, &in_masked);
    }
    Some(masked)
}

/// Whether RE2's matches when iterating over `text` (`in_text`) and over its
/// masked form (`in_masked`) are the same, or first differ at a loose
/// sequence. That means either RE2's match in `text` holds a loose sequence,
/// or RE2 stepped over a rune in `text` that it steps into in the masked text.
fn loose_iteration(text: &[u8], in_text: &[Spans], in_masked: &[Spans]) -> bool {
    if in_text == in_masked {
        return true;
    }
    let first = in_text
        .iter()
        .zip(in_masked)
        .position(|(in_text, in_masked)| in_text != in_masked)
        .unwrap_or(in_text.len().min(in_masked.len()));
    in_text
        .get(first)
        .is_some_and(|spans| differences::loose_utf8(text, spans, false))
        || differences::loose_utf8_step(text, &whole(in_text), &whole(in_masked))
}
