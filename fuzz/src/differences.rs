// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! Check discrepancies against the rules for known differences.
//!
//! Use the most specific comparison available. For example, retry a string
//! search at the next character boundary. Compare capture ranges even when
//! a rule changes the number of groups.
//!
//! Unicode differences are handled before the search by expanding the
//! reference pattern. For repetitions that can match the empty string,
//! check the leftmost start and validate the reported spans when Go
//! cannot provide an independent result.

use std::ops::Range;

use crate::input::Options;
#[cfg(feature = "libfuzzer")]
use re2_oracle::SetMatchError;
use re2_unicode16::Rules;

pub(crate) use scan::{first_any_byte, go_accepts_name, name_ranges, overflowing_repeats};

#[cfg(feature = "libfuzzer")]
pub(crate) use scan::{Outside, Token, any_bytes};

#[cfg(all(test, feature = "libfuzzer"))]
mod any_byte_tests;
mod loops;
pub use loops::{LoopWitness, nullable_loop_priority};
mod scan;
#[cfg(all(test, feature = "libfuzzer"))]
mod tests;

/// RE2's error for a valid pattern that is too large to compile.
pub const RE2_TOO_LARGE: &str = "pattern too large - compile failed";

/// Returns the line of a `regex` crate error that describes the problem.
#[must_use]
pub fn summary(error: &str) -> &str {
    error
        .lines()
        .find_map(|line| line.strip_prefix("error: "))
        .unwrap_or(error)
}

/// Returns true if the `regex` crate rejected a pattern for its compiled
/// size or for nesting past the default limit. The C ABI reports the size
/// limit with RE2's message.
fn regex_limit(error: &str) -> bool {
    error == RE2_TOO_LARGE
        || error.starts_with("Compiled regex exceeds size limit of ")
        || (error.starts_with("regex parse error:")
            && summary(error) == "exceed the maximum number of nested parentheses/brackets (250)")
}

/// `unassigned_c`: `\p{C}` in ru-re2 is `regex`'s `Other`, which
/// includes unassigned code points. True if the Unicode rewrite
/// replaced a `C` escape. `rules` comes from
/// [`crate::unicode::Unicode16::rules`]. The comparators then use RE2 on the
/// rewritten pattern as the reference (`compare::Subject::reference`).
/// ru-re2 must give exactly its answers, and nothing else is excused.
#[must_use]
pub fn unassigned_c(rules: Rules) -> bool {
    rules.unassigned_c
}

/// `unicode_version`: ru-re2 uses Unicode 16.0.0 classes and case
/// folding. RE2 uses 15.1.0. True if
/// the Unicode rewrite (see [`unassigned_c`]) replaced another
/// Unicode escape or an atom whose case folding changed. Capture names
/// do not belong to this rule. ru-re2 accepts only `[A-Za-z0-9_]` in them, as
/// Go does, so Go's verdict decides.
#[must_use]
pub fn unicode_version(rules: Rules) -> bool {
    rules.unicode_version
}

/// `limits`: ru-re2 uses `regex`'s size and nesting limits. True if
/// a compile disagreement comes from one of the two limits. That means RE2
/// compiled the pattern or rejected it as too large, and ru-re2 either
/// rejected it for a `regex` limit or compiled it.
#[must_use]
pub fn limits(re2: Result<(), &str>, ours: Result<(), &str>) -> bool {
    match (re2, ours) {
        (Ok(()), Err(ours)) => regex_limit(ours),
        (Err(re2), Ok(())) => re2 == RE2_TOO_LARGE,
        (Err(re2), Err(ours)) => re2 == RE2_TOO_LARGE && regex_limit(ours),
        (Ok(()), Ok(())) => false,
    }
}

/// Whether `pattern` has `$`, `\z`, `\b` or `\B` outside a class and
/// outside `\Q...\E`. These assertions look at the text after their
/// position. Under `(?m)`, `$` looks for a newline. The others look for the
/// end of the text or a word character.
#[cfg(feature = "libfuzzer")]
pub(crate) fn looks_ahead(pattern: &str) -> bool {
    any_outside(pattern, |token| {
        matches!(token, Token::Escape(b'z' | b'b' | b'B') | Token::Byte(b'$'))
    })
}

/// Whether `found` is true of some token of `pattern` outside a class and
/// outside `\Q...\E`. The pattern is scanned, not parsed, so this is
/// approximate.
#[cfg(feature = "libfuzzer")]
fn any_outside(pattern: &str, found: impl Fn(Token) -> bool) -> bool {
    Outside::new(pattern).any(|(_, token)| found(token))
}

/// `set_out_of_memory`: ru-re2 sets never run out of memory. True
/// if RE2's `Set::Compile` failed or its `Set::Match` failed with
/// `kOutOfMemory`. When `compiled` is false, the search result `matched`
/// reports `kNotCompiled`.
#[cfg(feature = "libfuzzer")]
#[must_use]
pub fn set_out_of_memory(compiled: bool, matched: &Result<Vec<usize>, SetMatchError>) -> bool {
    let error = if compiled {
        SetMatchError::OutOfMemory
    } else {
        SetMatchError::NotCompiled
    };
    *matched == Err(error)
}

/// How far RE2's `GlobalReplace` loop steps past an empty match
/// (`re2/re2.cc:497-523`). Returns the length of the rune at the start of
/// `text`, decoded as Plan 9's `chartorune` does. That accepts surrogates
/// but rejects overlong forms and values past U+10FFFF. Returns 1 when
/// `text` is too short for the rune or does not start with one.
#[must_use]
pub fn rune_len(text: &[u8]) -> usize {
    let Some(&lead) = text.first() else { return 1 };
    let (len, min) = match lead {
        0xC0..=0xDF => (2, 0x80),
        0xE0..=0xEF => (3, 0x800),
        0xF0..=0xF7 => (4, 0x1_0000),
        _ => return 1,
    };
    let Some(rest) = text.get(1..len) else {
        return 1;
    };
    if rest.iter().any(|&byte| byte & 0xC0 != 0x80) {
        return 1;
    }
    let lead_bits = u32::from(lead) & (0x7F >> len);
    let value = rest.iter().fold(lead_bits, |value, &byte| {
        (value << 6) | u32::from(byte & 0x3F)
    });
    if value < min || value > 0x10_FFFF {
        return 1;
    }
    len
}

/// Checks whether the first discrepancy follows a step over a rune in `text`
/// (`in_text`) that is a step into it in the masked text (`in_masked`). RE2
/// steps over a surrogate after an empty match.
#[must_use]
pub fn loose_utf8_step(text: &[u8], in_text: &[Range<usize>], in_masked: &[Range<usize>]) -> bool {
    // Without a different match, one list is a prefix of the other.
    let first = in_text
        .iter()
        .zip(in_masked)
        .position(|(in_text, in_masked)| in_text != in_masked)
        .unwrap_or(in_text.len().min(in_masked.len()));
    let previous = first.checked_sub(1).map(|i| &in_masked[i]);
    in_masked
        .get(first)
        .is_some_and(|next| steps_into_rune(text, previous, next))
}

/// Whether `next` starts inside the multi-byte rune that follows `previous`.
fn steps_into_rune(text: &[u8], previous: Option<&Range<usize>>, next: &Range<usize>) -> bool {
    let Some(previous) = previous else {
        return false;
    };
    let at = previous.end;
    let len = rune_len(&text[at.min(text.len())..]);
    len > 1 && at < next.start && next.start < at + len
}

/// `latin1_paren_message`: under `latin1`, RE2 ends a `missing )`
/// or `unexpected )` error with the Latin-1 pattern it was given
/// (`re2/parse.cc`, `whole_regexp_`). The oracle decodes those bytes as
/// UTF-8, lossily. ru-re2 ends the error with the pattern's characters.
/// True if `ours` is that error with `pattern`, and `re2` is the same error
/// with the pattern's bytes.
#[must_use]
pub fn latin1_paren_message(
    pattern: &str,
    options: &Options,
    re2: Result<(), &str>,
    ours: &str,
) -> bool {
    options.latin1
        && ["missing ): ", "unexpected ): "].iter().any(|code| {
            let bytes = options.re2_pattern(pattern);
            let theirs = format!("{code}{}", String::from_utf8_lossy(&bytes));
            ours == format!("{code}{pattern}") && re2 == Err(theirs.as_str())
        })
}

/// ru-re2's error for `\C` in both types. It is RE2's message for an
/// unknown escape, and Go gives the same error for `\C`.
pub const ANY_BYTE: &str = r"invalid escape sequence: \C";

/// Checks for [`ANY_BYTE`] at the first active `\C` escape in UTF-8 mode.
/// RE2 must accept the pattern or reject it only for size. Quoted text,
/// literal patterns and Latin-1 searches do not qualify. An earlier error
/// from [`go_error_before`] takes precedence.
#[must_use]
pub fn rejects_any_byte(
    pattern: &str,
    options: &Options,
    re2: Result<(), &str>,
    ours: &str,
) -> bool {
    let re2_accepts = re2.is_ok() || re2 == Err(RE2_TOO_LARGE);
    let first = || first_any_byte(pattern).is_some_and(|at| !go_error_before(pattern, at));
    re2_accepts && ours == ANY_BYTE && !options.literal && !options.latin1 && first()
}

/// Whether `pattern` has an error before byte `at` that ru-re2 shares with
/// Go and RE2 does not have. There are two such errors: a capture name
/// outside `[A-Za-z0-9_]` and a repeat count of 1,000,000,000 or
/// more. ru-re2 reports such an error if it comes first.
#[must_use]
pub fn go_error_before(pattern: &str, at: usize) -> bool {
    let name = name_ranges(pattern)
        .into_iter()
        .any(|name| name.start < at && !go_accepts_name(&pattern[name]));
    name || overflowing_repeats(pattern)
        .first()
        .is_some_and(|&brace| brace < at)
}

/// Checks string matches when RE2 reports an offset inside a UTF-8
/// character. The predicted result skips matches with invalid boundaries
/// and respects the original anchoring.
#[must_use]
pub fn str_char_boundary<'s, T: PartialEq<U> + ?Sized, U>(
    string: bool,
    text: &[u8],
    re2: impl IntoIterator<Item = &'s Option<Range<usize>>>,
    ours: &T,
    predicted: impl FnOnce() -> U,
) -> bool {
    string && inside_character(text, re2) && *ours == predicted()
}

/// Whether one of `spans` starts or ends inside a UTF-8 character of
/// `text`, that is, at a continuation byte.
#[must_use]
pub fn inside_character<'s>(
    text: &[u8],
    spans: impl IntoIterator<Item = &'s Option<Range<usize>>>,
) -> bool {
    let inside = |at: usize| text.get(at).is_some_and(|&byte| byte & 0xC0 == 0x80);
    spans
        .into_iter()
        .flatten()
        .any(|span| inside(span.start) || inside(span.end))
}

/// The length of the loose sequence at the start of `text`, if there is
/// one. A loose sequence is a malformed UTF-8 sequence that RE2 matches as
/// one character. It is one of these, with all its continuation
/// bytes:
///
/// - an overlong three- or four-byte form (`E0 80..9F`, `F0 80..8F`)
/// - a surrogate (`ED A0..BF`)
/// - a value past U+10FFFF (`F4 90..BF`)
///
/// RE2's UTF-8 automaton for the range 80-10FFFF lets these through
/// (`re2/compile.cc:656-700`, `Add_80_10ffff`).
fn loose_len(text: &[u8]) -> Option<usize> {
    let (len, second) = match text.first()? {
        0xE0 => (3, 0x80..=0x9F),
        0xED => (3, 0xA0..=0xBF),
        0xF0 => (4, 0x80..=0x8F),
        0xF4 => (4, 0x90..=0xBF),
        _ => return None,
    };
    let continuation = |at: usize| text.get(at).is_some_and(|&byte| byte & 0xC0 == 0x80);
    let loose = text.get(1).is_some_and(|byte| second.contains(byte)) && (2..len).all(continuation);
    loose.then_some(len)
}

/// The loose sequences of `text`, in order. They cannot overlap, because
/// each starts with a byte that is not a continuation byte.
fn loose_sequences(text: &[u8]) -> impl Iterator<Item = Range<usize>> + '_ {
    (0..text.len()).filter_map(|at| loose_len(&text[at..]).map(|len| at..at + len))
}

/// Checks whether an RE2 byte match consumed a malformed UTF-8 sequence
/// as a single character. A malformed sequence elsewhere in the
/// input cannot explain a discrepancy.
#[must_use]
pub fn loose_utf8<'s>(
    text: &[u8],
    spans: impl IntoIterator<Item = &'s Option<Range<usize>>>,
    string: bool,
) -> bool {
    !string
        && spans.into_iter().flatten().any(|span| {
            text.get(span.clone())
                .is_some_and(|spanned| loose_sequences(spanned).next().is_some())
        })
}

/// The `loose_utf8` prediction. Returns `text` with the first byte of each loose
/// sequence replaced by `FF`, or `None` if `text` has no loose sequence.
/// RE2 on the masked text behaves like a `bytes::Regex` on `text`. Neither
/// matches an `FF` byte or a lone continuation byte except with `\C`, and
/// ru-re2 does not match the first byte of a loose sequence. Positions do
/// not move. This does not apply under Latin-1, whose texts are not UTF-8.
#[must_use]
pub fn mask_loose_utf8(text: &[u8]) -> Option<Vec<u8>> {
    let mut masked: Option<Vec<u8>> = None;
    for sequence in loose_sequences(text) {
        masked.get_or_insert_with(|| text.to_vec())[sequence.start] = 0xFF;
    }
    masked
}
