// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! Leftmost-longest search, shared by the `longest` modules and the bindings.
//!
//! `regex` has no setting for it, so this uses `regex-automata` directly.

use regex_automata::util::primitives::NonMaxUsize;
use regex_automata::{Anchored, Input, MatchKind, meta};
use regex_syntax::hir::{Hir, Look};

use crate::error::Error;

/// Two matchers for one pattern.
#[derive(Clone, Debug)]
pub(crate) struct Matcher {
    /// Finds the leftmost-first match.
    pub(crate) first: meta::Regex,
    /// Finds the last endpoint when the start is fixed. It is `None` if every
    /// match ends at the end of the input.
    pub(crate) all: Option<meta::Regex>,
}

impl Matcher {
    pub(crate) fn new(hir: &Hir, config: meta::Config) -> Result<Self, Error> {
        // Stay on the lazy DFA even if a downstream dependency enables
        // dfa-build. See Config::ordinary.
        let mut builder = meta::Builder::new();
        builder.configure(config.dfa(false));
        let first = builder
            .build_from_hir(hir)
            .map_err(|e| Error::from_meta(&e))?;
        // LeftmostFirst would discard the second branch of a|ab on "ab".
        let all = if hir.properties().look_set_suffix().contains(Look::End) {
            None
        } else {
            let config = meta::Config::new()
                .match_kind(MatchKind::All)
                .auto_prefilter(false);
            Some(
                builder
                    .configure(config)
                    .build_from_hir(hir)
                    .map_err(|e| Error::from_meta(&e))?,
            )
        };
        Ok(Self { first, all })
    }

    /// Finds the leftmost-longest match. `first` decides where a match may
    /// start. It is `self.first` or a stricter leftmost-first matcher.
    ///
    /// The leftmost-longest match starts at the same position, because both
    /// kinds take the first position where the pattern matches. From that
    /// fixed start, the last matching endpoint of `all` is the longest.
    /// Without `all`, every match ends at the end of the input and the first
    /// one is already the longest.
    pub(crate) fn search_longest(
        &self,
        first: &meta::Regex,
        input: Input<'_>,
        slots: &mut [Option<NonMaxUsize>],
    ) -> bool {
        let all = match &self.all {
            // The start alone does not depend on the kind of match.
            Some(all) if slots.len() > 1 => all,
            _ => return search_first(first, input, slots),
        };
        let start = if input.get_anchored().is_anchored() {
            input.start()
        } else {
            let mut start = [None];
            if !search_first(first, input.clone(), &mut start) {
                return false;
            }
            start[0].expect("the start of a match").get()
        };
        let range = start..input.end();
        let input = input.range(range).anchored(Anchored::Yes);
        all.search_slots(&input, slots).is_some()
    }
}

/// Only a boolean search may stop before resolving the full match.
pub(crate) fn search_first(
    regex: &meta::Regex,
    input: Input<'_>,
    slots: &mut [Option<NonMaxUsize>],
) -> bool {
    if slots.is_empty() {
        regex.is_match(input)
    } else {
        regex.search_slots(&input, slots).is_some()
    }
}
