// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! Select the RE2 pattern used to check Unicode behavior.
//!
//! After compilation and size checks, `re2-unicode16` expands properties
//! and case mappings that depend on the Unicode tables. Compare each
//! search with RE2 on that expansion, even if the original pattern already
//! agrees with ru-re2. Otherwise both engines could use the same outdated
//! tables without a test failure.
//!
//! The rewrite preserves capture names. Compilation checks handle invalid
//! names separately.

use std::cell::OnceCell;

pub use re2_unicode16::Rules;

use crate::go::tables::reads_tables;
use crate::input::Options;
use crate::oracle::re2_options;
use re2_oracle::Regex;

/// The rewrite of one pattern under its options. It is computed once, on
/// first use.
pub struct Unicode16<'a> {
    pattern: &'a str,
    options: Options,
    /// The rules the rewrite applies, and the RE2 regex compiled from the
    /// rewrite, if any rule applies.
    rewrite: OnceCell<(Rules, Option<Regex>)>,
}

impl<'a> Unicode16<'a> {
    /// Creates the oracle for `pattern` with `options`. Nothing is computed
    /// yet.
    #[must_use]
    pub fn new(pattern: &'a str, options: &Options) -> Self {
        Self {
            pattern,
            options: *options,
            rewrite: OnceCell::new(),
        }
    }

    /// Returns the original pattern, which RE2, ru-re2 and Go compile.
    #[must_use]
    pub fn pattern(&self) -> &'a str {
        self.pattern
    }

    /// Returns the options.
    #[must_use]
    pub fn options(&self) -> &Options {
        &self.options
    }

    /// Returns the rules that the rewrite applies. This computes the rewrite
    /// (see [`regex`](Self::regex)).
    pub fn rules(&self) -> Rules {
        self.rewrite.get_or_init(|| self.compile()).0
    }

    /// Returns the RE2 regex compiled from the rewrite, if the rewrite
    /// applies a rule. In that case the rewrite is not the original
    /// pattern with the original options. Returns `None` when no rule
    /// applies. Then RE2's answer on the original is the only one that
    /// ru-re2 may give.
    ///
    /// # Panics
    ///
    /// Panics in these cases:
    ///
    /// - The rewriter rejects a pattern that RE2 compiled. That is a bug in
    ///   the rewriter.
    /// - RE2 rejects the rewrite, or cannot build its reverse program.
    ///   Without the reverse program RE2 may miss matches.
    ///
    /// In both cases the oracle cannot say what ru-re2 should answer, so the
    /// input is not excused. A rewrite that is too large also fails here
    /// instead of skipping the input. The targets' guard on the original's
    /// program sizes (`oracle::too_large`, 9999 instructions) keeps rewrites
    /// far below RE2's limits. The rewrite of `\pC` grows the most, about 17
    /// times. The guard lets `\pC{140}` through, with 9804 and 9944
    /// instructions (forward and reverse). Its rewrite takes 169964 and
    /// 172204. RE2 still builds both programs of the rewrite of `\pC{200}`,
    /// with 242804 and 246004 instructions.
    pub fn regex(&self) -> Option<&Regex> {
        self.rewrite.get_or_init(|| self.compile()).1.as_ref()
    }

    fn compile(&self) -> (Rules, Option<Regex>) {
        // Only Unicode properties or folding can change. In Latin-1 both
        // engines agree throughout the encoding's range.
        if self.options.latin1 || !reads_tables(self.pattern, &self.options) {
            return (Rules::default(), None);
        }
        let options = self.options.into();
        let pattern = self.pattern;
        let rewritten = re2_unicode16::rewrite(pattern, &options).unwrap_or_else(|error| {
            panic!(
                "re2-unicode16 rejects a pattern RE2 compiles: {error}\tpattern={pattern:?}\toptions={:?}",
                self.options,
            )
        });
        if rewritten.is_identity() {
            return (rewritten.rules, None);
        }
        // An expanded literal pattern is not literal. No other option changes.
        let options = Options {
            literal: rewritten.options.literal,
            ..self.options
        };
        let compiled = Regex::with_options(rewritten.pattern.as_bytes(), &re2_options(&options));
        let error = match compiled {
            Ok(regex) if regex.program_size() >= 0 && regex.reverse_program_size() >= 0 => {
                return (rewritten.rules, Some(regex));
            }
            Ok(_) => "the reverse program does not compile".to_owned(),
            Err(error) => error.message().to_owned(),
        };
        panic!(
            "RE2 rejects the rewrite: {error}\tpattern={pattern:?}\toptions={:?}\trewritten={rewritten:?}",
            self.options,
        )
    }
}

#[cfg(test)]
mod tests;
