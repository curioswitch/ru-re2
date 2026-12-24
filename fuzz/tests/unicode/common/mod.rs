// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! Helpers shared by the tests: compiling with RE2 under the
//! rewriter's options, and comparing a single-code-point pattern's set.

use std::ops::Range;

use re2_unicode16::Options;

pub type Spans = Option<Vec<Option<Range<usize>>>>;

/// A set of code points as sorted, disjoint, non-adjacent inclusive ranges.
pub type Ranges = Vec<(u32, u32)>;

pub const MAX: u32 = 0x10_FFFF;

pub fn re2_options(options: Options) -> re2_oracle::Options {
    re2_oracle::Options {
        case_sensitive: !options.case_insensitive,
        dot_nl: options.dot_nl,
        never_nl: options.never_nl,
        never_capture: options.never_capture,
        literal: options.literal,
        ..re2_oracle::Options::default()
    }
}

/// RE2 on `pattern` under `options`.
pub fn re2(pattern: &str, options: Options) -> Result<re2_oracle::Regex, re2_oracle::Error> {
    re2_oracle::Regex::with_options(pattern.as_bytes(), &re2_options(options))
}

/// RE2 on the rewrite of `pattern`.
///
/// # Panics
///
/// If the rewriter or RE2 rejects it.
pub fn re2_rewrite(pattern: &str, options: Options) -> re2_oracle::Regex {
    let rewritten = re2_unicode16::rewrite(pattern, &options)
        .unwrap_or_else(|error| panic!("rewrite {pattern:?}: {error}"));
    re2(&rewritten.pattern, rewritten.options)
        .unwrap_or_else(|error| panic!("RE2 on the rewrite of {pattern:?}: {}", error.message()))
}

/// RE2's leftmost-first match over all of `text`, with every group.
pub fn re2_find(regex: &re2_oracle::Regex, text: &[u8]) -> Spans {
    regex.match_spans(text, 0, text.len(), re2_oracle::Anchor::Unanchored)
}

/// Sorts and merges ranges into a set.
pub fn normalize(mut ranges: Ranges) -> Ranges {
    ranges.sort_unstable();
    let mut merged: Ranges = Vec::with_capacity(ranges.len());
    for (lo, hi) in ranges {
        match merged.last_mut() {
            Some(last) if lo <= last.1.saturating_add(1) => last.1 = last.1.max(hi),
            _ => merged.push((lo, hi)),
        }
    }
    merged
}

pub fn complement(set: &Ranges) -> Ranges {
    let mut out = Vec::new();
    let mut next = 0;
    for &(lo, hi) in set {
        if next < lo {
            out.push((next, lo - 1));
        }
        next = hi + 1;
    }
    if next <= MAX {
        out.push((next, MAX));
    }
    out
}

pub fn contains(set: &Ranges, c: u32) -> bool {
    let at = set.partition_point(|&(_, hi)| hi < c);
    set.get(at).is_some_and(|&(lo, _)| lo <= c)
}

/// UTF-8 for a code point, surrogates encoded as the three bytes RE2's
/// UTF-8 decoder would give them (`ED A0 80` for U+D800).
fn encode(c: u32, buf: &mut [u8; 4]) -> &[u8] {
    if let Some(scalar) = char::from_u32(c) {
        return scalar.encode_utf8(buf).as_bytes();
    }
    let [_, _, high, low] = c.to_be_bytes();
    buf[..3].copy_from_slice(&[
        0xE0 | (high >> 4),
        0x80 | ((high & 0x0F) << 2) | (low >> 6),
        0x80 | (low & 0x3F),
    ]);
    &buf[..3]
}

/// RE2's `pattern` as `^(?:pattern)+$` and as `pattern`.
pub struct Re2Engine {
    plus: re2_oracle::Regex,
    any: re2_oracle::Regex,
}

impl Re2Engine {
    pub fn new(pattern: &str, options: Options) -> Result<Self, String> {
        // A larger budget than RE2's default, so that the DFA does not give up
        // on texts that hold every code point. It changes no answer.
        let re2_options = re2_oracle::Options {
            max_mem: Some(1 << 30),
            ..re2_options(options)
        };
        let compile = |pattern: &str| {
            re2_oracle::Regex::with_options(pattern.as_bytes(), &re2_options)
                .map_err(|error| error.message().to_owned())
        };
        Ok(Self {
            plus: compile(&format!("^(?:{pattern})+$"))?,
            any: compile(pattern)?,
        })
    }

    fn matches_all(&self, text: &[u8]) -> bool {
        let both = re2_oracle::Anchor::Both;
        text.is_empty()
            || self
                .plus
                .match_submatches(text, 0, text.len(), both, 0)
                .is_some()
    }

    fn matches_any(&self, text: &[u8]) -> bool {
        let unanchored = re2_oracle::Anchor::Unanchored;
        self.any
            .match_submatches(text, 0, text.len(), unanchored, 0)
            .is_some()
    }
}

/// The code points of `universe` (a set) in `set` and not in it, each
/// list as one text, `\n` left out; and whether `\n` is in each.
pub fn split_texts(set: &Ranges, universe: &Ranges) -> (Vec<u8>, Vec<u8>) {
    let (mut inside, mut outside) = (Vec::new(), Vec::new());
    for &(lo, hi) in universe {
        for c in lo..=hi {
            if c != u32::from(b'\n') {
                let text = if contains(set, c) {
                    &mut inside
                } else {
                    &mut outside
                };
                text.extend_from_slice(encode(c, &mut [0; 4]));
            }
        }
    }
    (inside, outside)
}

/// Whether `engine`, a pattern of one code point, matches exactly the code
/// points of `set` among those of `universe`, where `texts` is
/// `split_texts(set, universe)`; `\n` is checked alone, if in `universe`.
pub fn matches_exactly(
    engine: &Re2Engine,
    set: &Ranges,
    universe: &Ranges,
    texts: &(Vec<u8>, Vec<u8>),
) -> bool {
    let newline = u32::from(b'\n');
    if contains(universe, newline) && engine.matches_all(b"\n") != contains(set, newline) {
        return false;
    }
    engine.matches_all(&texts.0) && !engine.matches_any(&texts.1)
}

/// The code points of `universe` where `engine` does not match as `set`
/// says, one by one, for a failure message (at most `limit` of them).
pub fn mismatches(engine: &Re2Engine, set: &Ranges, universe: &Ranges, limit: usize) -> Vec<u32> {
    let mut out = Vec::new();
    for &(lo, hi) in universe {
        for c in lo..=hi {
            if engine.matches_all(encode(c, &mut [0; 4])) != contains(set, c) {
                out.push(c);
                if out.len() == limit {
                    return out;
                }
            }
        }
    }
    out
}
