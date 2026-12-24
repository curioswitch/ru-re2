// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! `nullable_loop_priority` applies only if a nullable loop participated in
//! the disputed match.

use std::ops::Range;

use regex_automata::nfa::thompson::{
    NFA,
    pikevm::{Cache, PikeVM},
};
use regex_automata::util::captures::Captures;
use regex_automata::{Anchored, Input, MatchKind};
use regex_syntax::ParserBuilder;
use regex_syntax::hir::{Capture, Hir, HirKind};
use ru_re2::bytes::RegexBuilder;

use crate::input::{Anchor, Options};
use crate::{Spans, configure};

/// A plain `PikeVM` with an extra capture around each nullable loop.
/// When Go abstains, RE2 must still agree on the leftmost start and accept
/// the entire span. The marked search checks the captures and makes sure
/// that a loop in an unrelated alternative cannot excuse a different match.
pub struct LoopWitness {
    vm: PikeVM,
    cache: Cache,
    captures: Captures,
    width: usize,
    anchor: Anchor,
}

/// Build a matcher for the replay, if this pattern contains a nullable loop.
/// The extra groups follow all original groups, preserving their numbers.
#[must_use]
pub fn nullable_loop_priority(
    pattern: &str,
    options: &Options,
    anchor: Anchor,
) -> Option<LoopWitness> {
    // The leftmost-longest match does not depend on priority.
    if options.literal || options.longest_match || !pattern.contains(['+', '*', '{']) {
        return None;
    }
    // A consuming, nullable operand needs a group or nested repetition.
    // RE2 allows adjacent operators separated by flags or an empty quote,
    // and any adjacent operators under `posix_syntax`.
    if !(options.posix_syntax || pattern.contains(')') || pattern.contains(r"\Q\E")) {
        return None;
    }
    let mut builder = RegexBuilder::new(pattern);
    let regex = configure!(&mut builder, options, latin1).build().ok()?;
    // The underlying value has the translated pattern. Its nesting was already
    // checked before the compiler inserted any extra groups of its own.
    let hir = ParserBuilder::new()
        .utf8(false)
        .case_insensitive(options.case_insensitive)
        .dot_matches_new_line(options.dot_nl)
        .multi_line(options.multi_line())
        .nest_limit(u32::MAX)
        .build()
        .parse(regex.as_ref().as_str())
        .ok()?;
    let width = regex.captures_len();
    let mut next = u32::try_from(width).ok()?;
    let hir = mark(hir, &mut next);
    if next as usize == width {
        return None;
    }
    let nfa = NFA::compiler()
        .configure(NFA::config().utf8(false))
        .build_from_hir(&hir)
        .ok()?;
    let kind = if anchor == Anchor::Both {
        MatchKind::All
    } else {
        MatchKind::LeftmostFirst
    };
    let vm = PikeVM::builder()
        .configure(PikeVM::config().match_kind(kind))
        .build_from_nfa(nfa)
        .ok()?;
    Some(LoopWitness {
        cache: vm.create_cache(),
        captures: vm.create_captures(),
        vm,
        width,
        anchor,
    })
}

impl LoopWitness {
    /// Return the original groups and whether a marked loop participated.
    /// A string search may start only at a character boundary.
    ///
    /// # Panics
    ///
    /// Panics for a range outside `text`.
    pub fn search(
        &mut self,
        text: &[u8],
        range: Range<usize>,
        string: bool,
    ) -> Option<(Spans, bool)> {
        let anchored = if self.anchor == Anchor::Unanchored {
            Anchored::No
        } else {
            Anchored::Yes
        };
        let mut input = Input::new(text).range(range).anchored(anchored);
        loop {
            self.vm.search(&mut self.cache, &input, &mut self.captures);
            let whole = self.captures.get_group(0)?;
            if self.anchor == Anchor::Both && whole.end != input.end() {
                return None;
            }
            let start = whole.start;
            if !string || text.get(start).is_none_or(|b| b & 0xC0 != 0x80) {
                break;
            }
            if self.anchor != Anchor::Unanchored || start == input.end() {
                return None;
            }
            input.set_start(start + 1);
        }
        let mut spans = self.captures.iter();
        let groups = spans
            .by_ref()
            .take(self.width)
            .map(|s| s.map(|s| s.range()))
            .collect();
        Some((groups, spans.any(|s| s.is_some())))
    }
}

/// Whether `hir` can match empty. `Properties::minimum_len` cannot answer
/// this for a `Hir` with a class that matches nothing, such as `\n` under
/// `never_nl`.
fn nullable(hir: &Hir) -> bool {
    if let Some(minimum) = hir.properties().minimum_len() {
        return minimum == 0;
    }
    match hir.kind() {
        HirKind::Empty | HirKind::Look(_) => true,
        HirKind::Literal(_) | HirKind::Class(_) => false,
        HirKind::Repetition(repetition) => repetition.min == 0 || nullable(&repetition.sub),
        HirKind::Capture(capture) => nullable(&capture.sub),
        HirKind::Concat(subs) => subs.iter().all(nullable),
        HirKind::Alternation(subs) => subs.iter().any(nullable),
    }
}

fn mark(hir: Hir, next: &mut u32) -> Hir {
    if let HirKind::Repetition(rep) = hir.kind()
        && rep.max.is_none()
        && nullable(&rep.sub)
    {
        let index = *next;
        *next += 1;
        // One marker suffices for all nested loops on this path.
        return Hir::capture(Capture {
            index,
            name: None,
            sub: Box::new(hir),
        });
    }
    if hir.kind().subs().is_empty() {
        return hir;
    }
    match hir.into_kind() {
        HirKind::Repetition(mut rep) => {
            *rep.sub = mark(*rep.sub, next);
            Hir::repetition(rep)
        }
        HirKind::Capture(mut cap) => {
            *cap.sub = mark(*cap.sub, next);
            Hir::capture(cap)
        }
        HirKind::Concat(subs) => Hir::concat(subs.into_iter().map(|s| mark(s, next)).collect()),
        HirKind::Alternation(subs) => {
            Hir::alternation(subs.into_iter().map(|s| mark(s, next)).collect())
        }
        _ => unreachable!("leaves were returned above"),
    }
}
