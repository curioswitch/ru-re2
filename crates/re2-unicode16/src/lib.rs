// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! Expand Unicode classes and case mappings for comparison with RE2.
//!
//! The compatibility tests use [`rewrite`] to isolate two differences
//! from RE2's Unicode 15.1 tables. The `C` category includes unassigned
//! code points in ru-re2, and Unicode 16 changed some categories and case
//! mappings. The tests compare ru-re2 on the original pattern with RE2
//! on the expanded pattern.
//!
//! The scanner parses RE2 tokens independently of the ru-re2 translator.
//! It preserves grouping, capture numbering, repetition and flag scopes.
//!
//! - Unicode properties expand to explicit ranges. Inside an existing
//!   bracket expression the scanner inserts the ranges directly.
//! - In case-insensitive mode, the scanner folds a class before taking
//!   its complement and expands literals and ranges whose mappings changed.
//!   RE2 can fold the result again without adding characters.
//! - When a literal pattern needs expansion, the scanner escapes its
//!   metacharacters and clears the `literal` option.

use std::fmt;
use std::ops::RangeInclusive;

mod class;
mod escape;
mod groups;
mod scan;
mod set;

/// Options shared by the original and rewritten searches.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[allow(clippy::struct_excessive_bools, reason = "mirrors RE2::Options")]
pub struct Options {
    /// Enables case-insensitive matching.
    pub case_insensitive: bool,
    /// Allows `.` to match `\n`.
    pub dot_nl: bool,
    pub never_nl: bool,
    pub never_capture: bool,
    pub literal: bool,
}

/// The rules for known differences that a rewrite applies.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rules {
    /// The rewrite expanded a `C` category escape, such as `\p{C}` or `\PC`.
    pub unassigned_c: bool,
    /// The rewrite expanded another Unicode property or a case mapping
    /// that changed in Unicode 16.
    pub unicode_version: bool,
}

impl Rules {
    /// Returns `true` if neither Unicode rule applied.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        !self.unassigned_c && !self.unicode_version
    }
}

/// The pattern and options to pass to RE2, with the rules used to generate them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rewritten {
    pub pattern: String,
    /// Expansion of a literal pattern clears `literal`.
    pub options: Options,
    pub rules: Rules,
    identity: bool,
}

impl Rewritten {
    /// Returns `true` if the pattern and options are unchanged, even if a
    /// substitution produced identical text.
    #[must_use]
    pub fn is_identity(&self) -> bool {
        self.identity
    }
}

/// An error encountered while scanning the original pattern.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error {
    message: String,
    offset: usize,
}

impl Error {
    pub(crate) fn new(message: impl Into<String>, offset: usize) -> Self {
        Self {
            message: message.into(),
            offset,
        }
    }

    /// Returns the diagnostic without the offset.
    #[must_use]
    pub fn message(&self) -> &str {
        &self.message
    }

    /// Returns the byte offset of the error in the original pattern.
    #[must_use]
    pub fn offset(&self) -> usize {
        self.offset
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} at offset {}", self.message, self.offset)
    }
}

impl std::error::Error for Error {}

/// Expands Unicode properties and case mappings for comparison with RE2.
///
/// # Errors
///
/// Returns an error if the scanner cannot parse a token. RE2 still
/// validates the result, including repetition syntax.
pub fn rewrite(pattern: &str, options: &Options) -> Result<Rewritten, Error> {
    let (rewritten, rules) = if options.literal {
        scan::literal(pattern, options.case_insensitive)
    } else {
        scan::pattern(pattern, options.case_insensitive)?
    };
    let unchanged = rewritten == pattern;
    if rules.is_empty() || (!options.literal && unchanged) {
        return Ok(Rewritten {
            pattern: if unchanged {
                rewritten
            } else {
                pattern.to_owned()
            },
            options: *options,
            rules,
            identity: true,
        });
    }
    Ok(Rewritten {
        pattern: rewritten,
        options: Options {
            literal: false,
            ..*options
        },
        rules,
        identity: false,
    })
}

/// Lists the general categories, scripts and `Any` property accepted by RE2.
pub fn unicode_group_names() -> impl Iterator<Item = &'static str> {
    groups::UNICODE_GROUPS.iter().copied().chain(["Any"])
}

/// The code points whose Unicode groups or case folding differ between RE2
/// and ru-re2.
pub fn unicode_changes() -> impl Iterator<Item = RangeInclusive<u32>> {
    set::UNICODE_CHANGES.iter().map(|&(lo, hi)| lo..=hi)
}

/// Returns inclusive ranges for `name` before case folding, or `None`
/// for an unknown property. The ranges for `C`, `Cs` and `Any` include
/// surrogates so the result can be compared directly with RE2.
#[must_use]
pub fn unicode_group(name: &str) -> Option<Vec<RangeInclusive<u32>>> {
    let ranges = set::group(name).ok()?;
    Some(ranges.into_iter().map(|(lo, hi)| lo..=hi).collect())
}

/// The Unicode 16.0.0 simple case folding orbit of `c`, as ru-re2 folds.
#[must_use]
pub fn fold_orbit(c: u32) -> Vec<RangeInclusive<u32>> {
    set::orbit(c).into_iter().map(|(lo, hi)| lo..=hi).collect()
}
