// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! Use Go's `regexp` to check discrepancies with RE2.
//!
//! For compilation, [`go_verdict_rule`] restricts which differences Go can
//! explain. For searches, [`Go`] skips comparisons that depend on unsupported
//! options, missing context or a different Unicode version.
//!
//! In Latin-1 mode, [`go_pattern`] lets Go check syntax without interpreting
//! the input bytes as UTF-8. Go cannot validate Latin-1 matches. With
//! `never_capture`, only the whole match is comparable.

use std::borrow::Cow;
use std::cell::OnceCell;
use std::ops::Range;

use go_oracle::{Abstain, Regex, Rejection};

use crate::api::Spans;
use crate::differences::{
    ANY_BYTE, RE2_TOO_LARGE, any_bytes, first_any_byte, go_accepts_name, name_ranges,
    overflowing_repeats,
};
use crate::input::{Anchor, Options};
use crate::oracle::re2_options;

pub mod tables;
#[cfg(test)]
mod tests;

/// Map the options supported by Go. Leave `never_nl` disabled so Go
/// can still check syntax and search inputs without newlines.
#[must_use]
pub fn go_options(options: &Options) -> go_oracle::Options {
    go_oracle::Options {
        case_insensitive: options.case_insensitive,
        dot_nl: options.dot_nl,
        never_nl: false,
        literal: options.literal,
        never_capture: options.never_capture,
    }
}

#[must_use]
pub fn go_anchor(anchor: Anchor) -> go_oracle::Anchor {
    match anchor {
        Anchor::Unanchored => go_oracle::Anchor::Unanchored,
        Anchor::Start => go_oracle::Anchor::Start,
        Anchor::Both => go_oracle::Anchor::Both,
    }
}

/// For Latin-1 syntax checks, replace each active `\C` escape with `.`.
/// Both are single atoms, so this preserves the scope of any quantifier.
#[must_use]
pub fn go_pattern<'p>(pattern: &'p str, options: &Options) -> Cow<'p, str> {
    if !options.latin1 || options.literal || !pattern.contains(r"\C") {
        return Cow::Borrowed(pattern);
    }
    let mut go = String::new();
    let mut last = 0;
    for at in any_bytes(pattern) {
        go.push_str(&pattern[last..at]);
        go.push('.');
        last = at + 2;
    }
    if last == 0 {
        return Cow::Borrowed(pattern);
    }
    go.push_str(&pattern[last..]);
    Cow::Owned(go)
}

/// Accept the RE2 compilation result, including its error message on
/// failure. A different result must match Go and have a documented
/// reason from [`go_verdict_rule`].
///
/// Go does not check `posix_syntax`. Of the rules that depend on its verdict,
/// only `repeat_count_overflow` applies there, and the pattern determines the
/// whole message.
#[must_use]
pub fn verdict_accepted(
    (pattern, options): (&str, &Options),
    re2: Result<(), &str>,
    ours: Result<(), &str>,
    go: impl FnOnce() -> Result<(), String>,
) -> bool {
    if re2 == ours {
        return true;
    }
    let rule = go_verdict_rule(pattern, options, re2, ours);
    if options.posix_syntax {
        // The rule is `limits` if RE2 reads the count as text and then runs
        // out of memory.
        return rule.is_some() && ours.err() == first_overflow(pattern).as_deref();
    }
    rule.is_some() && go().as_ref().map_err(String::as_str).copied() == ours
}

/// Identifies compilation differences eligible for comparison with Go.
///
/// These include RE2 size failures (`limits`), invalid capture names
/// (`capture_names`), `\C` escapes (`rejects_any_byte`) and overflowing
/// repeat counts (`repeat_count_overflow`).
///
/// For syntax errors, [`re2_rejects_before`] checks the preceding text.
/// For example, RE2 rejects `\p{greek}` before reaching `\C` in
/// `\p{greek}\C`. Accepting Go's later error would hide that difference.
#[must_use]
pub fn go_verdict_rule(
    pattern: &str,
    options: &Options,
    re2: Result<(), &str>,
    ours: Result<(), &str>,
) -> Option<&'static str> {
    if options.latin1 && ours == Err(ANY_BYTE) {
        // Both engines must accept `\C` in Latin-1 mode.
        return None;
    }
    if re2 == Err(RE2_TOO_LARGE) {
        return Some("limits");
    }
    let Err(ours) = ours else {
        return None;
    };
    if options.literal {
        return None;
    }
    let (rule, construct) = if ours == ANY_BYTE {
        ("rejects_any_byte", first_any_byte(pattern)?)
    } else if ours.starts_with("invalid named capture group: ") {
        let name = name_ranges(pattern)
            .into_iter()
            .find(|name| !go_accepts_name(&pattern[name.clone()]))?;
        // The construct starts at the `(` of the group's `(?P<` or `(?<`.
        (
            "capture_names",
            pattern[..name.start].rfind('(').unwrap_or(name.start),
        )
    } else if ours.starts_with("invalid repetition size: ") {
        (
            "repeat_count_overflow",
            *overflowing_repeats(pattern).first()?,
        )
    } else {
        return None;
    };
    (!re2_rejects_before(pattern, options, re2, construct)).then_some(rule)
}

/// The error for the first overflowing repeat of `pattern`.
fn first_overflow(pattern: &str) -> Option<String> {
    let rest = &pattern[*overflowing_repeats(pattern).first()?..];
    let end = rest.find('}')?;
    Some(format!("invalid repetition size: {}", &rest[..=end]))
}

/// Checks whether RE2 rejects the prefix before `construct` with the
/// same diagnostic. Errors detected only at the end, such as a missing
/// closing parenthesis, quote the entire input and change on truncation.
#[must_use]
pub fn re2_rejects_before(
    pattern: &str,
    options: &Options,
    re2: Result<(), &str>,
    construct: usize,
) -> bool {
    let Err(re2) = re2 else {
        return false;
    };
    let prefix = options.re2_pattern(&pattern[..construct]);
    re2_oracle::Regex::with_options(&prefix, &re2_options(options))
        .is_err_and(|error| error.message() == re2)
}

/// Adds context to an undocumented discrepancy when Go agrees with ru-re2.
#[must_use]
pub fn undocumented(ours: Result<(), &str>, go: &Result<(), String>) -> &'static str {
    if go.as_ref().map_err(String::as_str).copied() == ours {
        "\tGo agrees with ours, but no rule documents this (go::go_verdict_rule)"
    } else {
        ""
    }
}

/// Go's `regexp` for one pattern and its options, compiled on first use.
pub struct Go<'a> {
    pattern: &'a str,
    options: Options,
    regex: OnceCell<Result<Regex, Rejection>>,
    /// Whether the pattern reads Unicode tables ([`tables::reads_tables`]).
    reads_tables: OnceCell<bool>,
    /// Whether every search abstains. The tests of the differences use this.
    silent: bool,
}

impl<'a> Go<'a> {
    #[must_use]
    pub fn new(pattern: &'a str, options: &Options) -> Self {
        Self {
            pattern,
            options: *options,
            regex: OnceCell::new(),
            reads_tables: OnceCell::new(),
            silent: false,
        }
    }

    /// Returns a `Go` whose searches all abstain. The tests of the differences
    /// use it to check what the filters explain without Go.
    #[cfg(test)]
    #[must_use]
    pub(crate) fn silent(pattern: &'a str, options: &Options) -> Self {
        Self {
            silent: true,
            ..Self::new(pattern, options)
        }
    }

    fn compiled(&self) -> &Result<Regex, Rejection> {
        self.regex.get_or_init(|| {
            let pattern = go_pattern(self.pattern, &self.options);
            Regex::with_options(pattern.as_bytes(), &go_options(&self.options))
        })
    }

    /// Returns the compiled matcher only when Go can check this input.
    /// Skip Latin-1, unsupported patterns and Unicode version differences.
    /// Skip `posix_syntax` and `longest_match`, where RE2 is the only
    /// reference and few differences apply.
    /// For `never_nl`, Go can still check inputs without a newline because
    /// excluding newlines does not change which atoms match those inputs.
    fn regex(&self, text: &[u8]) -> Result<&Regex, Abstain> {
        let never_nl = self.options.never_nl && text.contains(&b'\n');
        let unsupported =
            self.options.latin1 || self.options.posix_syntax || self.options.longest_match;
        if self.silent || unsupported || never_nl {
            return Err(Abstain);
        }
        let regex = self.compiled().as_ref().map_err(|_| Abstain)?;
        let reads_tables = *self
            .reads_tables
            .get_or_init(|| tables::reads_tables(self.pattern, &self.options));
        if reads_tables && tables::text_differs(text) {
            return Err(Abstain);
        }
        Ok(regex)
    }

    /// Returns Go's verdict, with a rejection written as RE2's message.
    ///
    /// # Errors
    ///
    /// Returns the message if Go rejects the pattern, or if it cannot check
    /// the pattern's syntax.
    pub fn verdict(&self) -> Result<(), String> {
        if self.options.posix_syntax {
            return Err("Go does not check posix_syntax".to_owned());
        }
        match self.compiled() {
            Ok(_) => Ok(()),
            Err(rejection) => Err(rejection.re2_message()),
        }
    }

    /// Returns Go's answer to RE2's `Match` of `range` of `text` with
    /// `anchor`, with every group that Go reports. Returns `None` if Go
    /// abstains or rejected the pattern.
    #[must_use]
    pub fn search(
        &self,
        text: &[u8],
        range: Range<usize>,
        anchor: Anchor,
    ) -> Option<Option<Spans>> {
        let regex = self.regex(text).ok()?;
        regex
            .match_spans(text, range.start, range.end, go_anchor(anchor))
            .ok()
    }

    /// Returns Go's matches in `text` as RE2's `GlobalReplace` loop finds
    /// them, with every group that Go reports. Returns `None` in the cases
    /// where [`search`](Self::search) does.
    #[must_use]
    pub fn matches(&self, text: &[u8]) -> Option<Vec<Spans>> {
        self.regex(text).ok()?.find_iter(text).ok()
    }
}
