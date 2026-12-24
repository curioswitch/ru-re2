// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! Options shared by the string and byte builders for regexes and sets.
//!
//! Each builder records its settings in [`Options`]. At build time, the
//! translator reads the RE2 options and `apply_options!` passes the shared settings
//! to the ordinary matcher and the range search configuration.
//!
//! `regex`'s `ignore_whitespace`, `octal`, `crlf`, `line_terminator` and
//! `unicode` have no meaning in RE2, so they are left out. Code that sets
//! them fails to compile instead of silently changing what a pattern means.

use alloc::string::String;

use crate::compile::Config;
use crate::error::Error;
use crate::re2::translate;

/// Flags default to off. Unset limits keep the backend's defaults.
#[derive(Clone, Debug, Default)]
pub(crate) struct Options {
    pub(crate) case_insensitive: bool,
    pub(crate) multi_line: bool,
    pub(crate) dot_matches_new_line: bool,
    pub(crate) size_limit: Option<usize>,
    pub(crate) dfa_size_limit: Option<usize>,
    pub(crate) nest_limit: Option<u32>,
    pub(crate) re2: translate::Options,
}

macro_rules! builder_options {
    () => {
        /// Enables case-insensitive matching (`i`). Off by default.
        pub fn case_insensitive(&mut self, yes: bool) -> &mut Self {
            self.options.case_insensitive = yes;
            self
        }

        /// Allows `^` and `$` to match at line boundaries (`m`). By default
        /// they match only at the start and end of the input, except with
        /// [`posix_syntax`](Self::posix_syntax).
        pub fn multi_line(&mut self, yes: bool) -> &mut Self {
            self.options.multi_line = yes;
            self
        }

        /// Allows `.` to match `\n` (`s`). Off by default.
        /// [`never_nl`](Self::never_nl) takes precedence.
        pub fn dot_matches_new_line(&mut self, yes: bool) -> &mut Self {
            self.options.dot_matches_new_line = yes;
            self
        }

        /// Swaps greedy and lazy repetition (`U`). For example, `a+`
        /// becomes lazy and `a+?` becomes greedy. Off by default.
        pub fn swap_greed(&mut self, yes: bool) -> &mut Self {
            self.options.re2.swap_greed = yes;
            self
        }

        /// Sets an approximate size limit in bytes for each compiled
        /// nondeterministic finite automaton (NFA). The default is 10 MiB.
        ///
        /// For a set, the limit applies to the combined program.
        /// Exceeding the limit returns
        /// [`Error::CompiledTooBig`](crate::Error::CompiledTooBig).
        pub fn size_limit(&mut self, bytes: usize) -> &mut Self {
            self.options.size_limit = Some(bytes);
            self
        }

        /// Sets the approximate capacity of each lazy DFA cache in bytes.
        /// The default is 2 MiB. Concurrent searches can use separate caches.
        pub fn dfa_size_limit(&mut self, bytes: usize) -> &mut Self {
            self.options.dfa_size_limit = Some(bytes);
            self
        }

        /// Limits the nesting depth of the translated pattern's syntax tree.
        /// The default is 250.
        pub fn nest_limit(&mut self, limit: u32) -> &mut Self {
            self.options.nest_limit = Some(limit);
            self
        }

        /// Prevents matches from including `\n`, even when the pattern
        /// contains a literal newline. In Latin-1 mode, `\C` still matches
        /// every byte, including `\n`. Off by default.
        pub fn never_nl(&mut self, yes: bool) -> &mut Self {
            self.options.re2.never_nl = yes;
            self
        }

        /// Treats the entire pattern as literal text. For example, `a.b`
        /// matches only `a.b`. Off by default.
        pub fn literal(&mut self, yes: bool) -> &mut Self {
            self.options.re2.literal = yes;
            self
        }

        /// Makes all groups non-capturing, including named groups. Only
        /// group 0 (the whole match) remains. Off by default.
        pub fn never_capture(&mut self, yes: bool) -> &mut Self {
            self.options.re2.never_capture = yes;
            self
        }

        /// Accepts only POSIX egrep syntax. Off by default.
        ///
        /// Perl and Unicode escapes such as `\d`, `\b`, `\A` and `\pL` and
        /// groups that start with `(?` are errors. There are no lazy
        /// operators, so `a*?` applies `?` to `a*`. `^` and `$` match at line
        /// boundaries.
        ///
        /// [`perl_classes`](Self::perl_classes),
        /// [`word_boundary`](Self::word_boundary) and
        /// [`one_line`](Self::one_line) adjust this syntax.
        pub fn posix_syntax(&mut self, yes: bool) -> &mut Self {
            self.options.re2.posix_syntax = yes;
            self
        }

        /// Allows `\d`, `\s`, `\w`, `\D`, `\S` and `\W` in
        /// [`posix_syntax`](Self::posix_syntax). It has no effect in the
        /// default syntax, which always allows them.
        pub fn perl_classes(&mut self, yes: bool) -> &mut Self {
            self.options.re2.perl_classes = yes;
            self
        }

        /// Allows `\b` and `\B` in [`posix_syntax`](Self::posix_syntax). It
        /// has no effect in the default syntax, which always allows them.
        pub fn word_boundary(&mut self, yes: bool) -> &mut Self {
            self.options.re2.word_boundary = yes;
            self
        }

        /// Makes `^` and `$` match only at the start and end of the input in
        /// [`posix_syntax`](Self::posix_syntax). It has no effect in the
        /// default syntax or with [`multi_line`](Self::multi_line).
        pub fn one_line(&mut self, yes: bool) -> &mut Self {
            self.options.re2.one_line = yes;
            self
        }
    };
}

pub(crate) use builder_options;

/// Applies the shared settings to a regex builder or range search configuration.
macro_rules! apply_options {
    ($options:expr, $target:expr) => {{
        let options = $options;
        let target = $target;
        target.case_insensitive(options.case_insensitive);
        target.multi_line(options.multi_line || options.re2.multi_line());
        target.dot_matches_new_line(options.dot_matches_new_line);
        target.swap_greed(options.re2.swap_greed);
        if let Some(bytes) = options.size_limit {
            target.size_limit(bytes);
        }
        if let Some(bytes) = options.dfa_size_limit {
            target.dfa_size_limit(bytes);
        }
        if let Some(limit) = options.nest_limit {
            target.nest_limit(limit);
        }
    }};
}

pub(crate) use apply_options;

impl Options {
    /// Translates `pattern` from RE2 syntax to `regex` syntax.
    pub(crate) fn translate(&self, pattern: &str) -> Result<String, Error> {
        translate::translate(pattern, self.re2).map_err(Error::Re2)
    }

    /// Returns the parser and matcher configuration. `utf8` is true for a
    /// `Regex` over `&str`.
    pub(crate) fn config(&self, utf8: bool) -> Config {
        let mut config = Config::new(utf8);
        apply_options!(self, &mut config);
        config
    }
}
