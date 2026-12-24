// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

// Includes work from:
//
// Copyright (c) 2014 The Rust Project Developers
// Licensed under the MIT license that can be found in the NOTICE.txt file.

//! Pattern translation and search settings shared by the Rust API and ru-re2's bindings.

use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use core::mem;

use regex_automata::util::prefilter::Prefilter;
use regex_automata::util::syntax;
use regex_automata::{MatchKind, meta};
use regex_syntax::hir::{Hir, HirKind, Look};

use crate::error::Error;

mod search_pattern;

pub(crate) use search_pattern::EXTRA_NESTING;

const DEFAULT_CACHE: usize = 2 * (1 << 20);

/// The parser and `meta::Regex` settings that `regex` uses for one pattern.
///
/// The defaults and setters copy `regex`'s private builder in `builders.rs`
/// (`Builder::default`, `build_one_string`, `build_one_bytes`). They are the
/// same in regex 1.13.1 and 1.13.2. Check them when upgrading regex.
pub(crate) struct Config {
    pub(crate) meta: meta::Config,
    pub(crate) syntax: syntax::Config,
}

impl Config {
    /// `regex`'s defaults for a `Regex` over `&str` (`utf8` is true) or over
    /// `&[u8]` (`utf8` is false).
    pub(crate) fn new(utf8: bool) -> Self {
        let meta = meta::Config::new()
            .nfa_size_limit(Some(10 * (1 << 20)))
            .hybrid_cache_capacity(DEFAULT_CACHE)
            .match_kind(MatchKind::LeftmostFirst)
            .utf8_empty(utf8);
        let syntax = syntax::Config::default().utf8(utf8);
        Self { meta, syntax }
    }

    pub(crate) fn case_insensitive(&mut self, yes: bool) {
        self.syntax = self.syntax.case_insensitive(yes);
    }

    pub(crate) fn multi_line(&mut self, yes: bool) {
        self.syntax = self.syntax.multi_line(yes);
    }

    pub(crate) fn dot_matches_new_line(&mut self, yes: bool) {
        self.syntax = self.syntax.dot_matches_new_line(yes);
    }

    pub(crate) fn swap_greed(&mut self, yes: bool) {
        self.syntax = self.syntax.swap_greed(yes);
    }

    pub(crate) fn size_limit(&mut self, bytes: usize) {
        self.meta = mem::take(&mut self.meta).nfa_size_limit(Some(bytes));
    }

    pub(crate) fn dfa_size_limit(&mut self, bytes: usize) {
        self.meta = mem::take(&mut self.meta).hybrid_cache_capacity(bytes);
    }

    pub(crate) fn nest_limit(&mut self, limit: u32) {
        self.syntax = self.syntax.nest_limit(limit);
    }

    /// The parser's nesting limit: the one that was set, or `regex`'s default.
    pub(crate) fn get_nest_limit(&self) -> u32 {
        self.syntax.get_nest_limit()
    }

    /// Parses a translated pattern as `regex` does. Errors have the message
    /// `regex` reports.
    pub(crate) fn parse(&self, pattern: &str) -> Result<Hir, Box<regex_syntax::Error>> {
        syntax::parse_with(pattern, &self.syntax).map_err(Box::new)
    }

    pub(crate) fn parse_search(&mut self, source: &str) -> Result<(Hir, Option<String>), Error> {
        let mut hir = self.parse(source)?;
        let search = search_pattern::lower(source, &hir, self.syntax)?;
        if let Some(pattern) = &search {
            self.nest_limit(self.get_nest_limit().saturating_add(EXTRA_NESTING));
            hir = self.parse(pattern)?;
        }
        Ok((hir, search))
    }

    /// Produce the expression passed to the Rust regex builder and the
    /// nesting limit needed for generated syntax.
    pub(crate) fn ordinary(mut self, source: String) -> Result<(String, u32), Error> {
        // regex parses the result and reports the same errors, so parse it
        // here only if it might have to change.
        if !self.has_small_cache() && !search_pattern::may_lower(&source) {
            return Ok((source, self.get_nest_limit()));
        }
        let (hir, search) = self.parse_search(&source)?;
        let pattern = search.unwrap_or(source);
        let limit = self.get_nest_limit();
        if !self.may_panic_in_reverse_inner(&hir) {
            return Ok((pattern, limit));
        }
        // regex::RegexBuilder cannot disable the full DFA. A character
        // after the absolute end is impossible, so this prefix matches
        // only empty. Its variable width and universal class rule out
        // ReverseInner.
        let prefix = if self.syntax.get_utf8() {
            r"(?s:\z.)?"
        } else {
            r"(?s-u:\z.)?"
        };
        Ok((format!("{prefix}(?:{pattern})"), limit.saturating_add(4)))
    }

    /// `regex-automata` 0.4.19 can choose `ReverseInner` without a reverse DFA
    /// when another crate enables `dfa-build` and the lazy cache is too small.
    /// Searches then panic. How small depends on the pattern, so this covers
    /// every cache below the default. Absolute anchors and fast prefix filters
    /// take precedence over `ReverseInner`.
    fn may_panic_in_reverse_inner(&self, hir: &Hir) -> bool {
        let props = hir.properties();
        let mut inner = hir;
        while let HirKind::Capture(group) = inner.kind() {
            inner = &group.sub;
        }
        self.has_small_cache()
            && matches!(inner.kind(), HirKind::Concat(_))
            && !props.look_set_prefix().contains(Look::Start)
            && !props.look_set_suffix().contains(Look::End)
            && !Prefilter::from_hir_prefix(self.meta.get_match_kind(), hir)
                .is_some_and(|prefix| prefix.is_fast())
    }

    fn has_small_cache(&self) -> bool {
        self.meta.get_dfa() && self.meta.get_hybrid_cache_capacity() < DEFAULT_CACHE
    }

    /// Sets do not report captures. Only the string boundary rule applies.
    pub(crate) fn set_pattern(&self, pattern: String) -> Result<String, Error> {
        let hir = self.parse(&pattern)?;
        if self.syntax.get_utf8() && hir.properties().look_set().contains(Look::WordAsciiNegate) {
            return Ok(search_pattern::lower(&pattern, &hir, self.syntax)?.unwrap_or(pattern));
        }
        Ok(pattern)
    }
}
