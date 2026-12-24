// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! An estimate of RE2's `ProgramSize` and `ReverseProgramSize`.
//!
//! Callers such as Envoy use these to reject a pattern that is too large.
//! `regex` has no matching program, so this adds up the instructions that
//! RE2 would emit for each part of the parsed pattern. It aims to be close
//! for ASCII patterns such as routes and host names, and roughly right for
//! the rest. It does not reproduce RE2's compiler, so one pattern with a
//! different count is not a bug. The tests in
//! `tests/integration/re2/program_size.rs` set the accuracy to keep.

use alloc::vec::Vec;

use regex_syntax::hir::{Class, Hir, HirKind, Literal, Look};
use regex_syntax::utf8::{Utf8Range, Utf8Sequences};

/// RE2's `Fail` and `Match` instructions, which every program has.
const FIXED: usize = 2;
/// The `.*?` loop in front of a program that is not anchored.
const UNANCHORED_PREFIX: usize = 2;
/// The byte ranges for U+0080 to U+10FFFF (`Compiler::Add_80_10ffff` in
/// `re2/compile.cc`).
const NON_ASCII: usize = 6;

/// Estimates the size of the forward program, or of the reverse one.
pub(super) fn estimate(hir: &Hir, reverse: bool) -> usize {
    let properties = hir.properties();
    let start = properties.look_set_prefix().contains(Look::Start);
    let end = properties.look_set_suffix().contains(Look::End);
    let prefix = required_prefix(hir);
    // RE2 removes a required prefix together with its `^`. What is left is
    // not anchored at its start.
    let anchored = if reverse { end } else { start && prefix == 0 };
    let anchors = usize::from(start) + usize::from(end);
    let search = if anchored { 0 } else { UNANCHORED_PREFIX };
    FIXED + search + count(hir) - prefix - anchors
}

/// Returns the length of the literal after a leading `^`. RE2 compares it
/// without running the program (`Regexp::RequiredPrefix` in `re2/regexp.cc`).
fn required_prefix(hir: &Hir) -> usize {
    let HirKind::Concat(subs) = hir.kind() else {
        return 0;
    };
    let [first, second, ..] = &subs[..] else {
        return 0;
    };
    if !matches!(first.kind(), HirKind::Look(Look::Start)) {
        return 0;
    }
    // Either the whole literal is case-folded or none of it is.
    let literal = |steps: &[Step<'_>]| {
        let exact = steps
            .iter()
            .take_while(|step| matches!(step, Step::Byte(_)));
        let folded = steps.iter().take_while(|step| step.is_case_folded());
        exact.count().max(folded.count())
    };
    let HirKind::Alternation(branches) = second.kind() else {
        return literal(&steps(hir)[1..]);
    };
    let first = steps(&branches[0]);
    branches.iter().fold(literal(&first), |len, branch| {
        len.min(shared(&first, &steps(branch)))
    })
}

fn count(hir: &Hir) -> usize {
    match hir.kind() {
        HirKind::Empty => 0,
        HirKind::Look(_) => 1,
        HirKind::Literal(Literal(bytes)) => bytes.len(),
        HirKind::Class(class) => count_class(class),
        HirKind::Capture(capture) => 2 + count(&capture.sub),
        HirKind::Repetition(repetition) => {
            // Each optional copy, and the loop of `x+`, adds a `Nop`.
            let (copies, nops) = match (repetition.min, repetition.max) {
                (min, Some(max)) => (max, max - min),
                (0, None) => (1, 0),
                (min, None) => (min, 1),
            };
            count(&repetition.sub) * copies as usize + nops as usize
        }
        HirKind::Concat(subs) => subs.iter().map(count).sum(),
        // RE2's parser factors out what a branch shares with the previous
        // one, and merges single characters into a class (`FactorAlternation`
        // in `re2/parse.cc`).
        HirKind::Alternation(branches) => {
            let mut total = 0;
            let mut previous = Vec::new();
            for branch in branches {
                let steps = steps(branch);
                let len = shared(&previous, &steps);
                total += match (&previous[len..], &steps[len..]) {
                    // `v1|v2` ends in one range of a class.
                    ([Step::Byte(a)], [Step::Byte(b)]) if a.abs_diff(*b) == 1 => 0,
                    (_, new) => new.iter().map(Step::count).sum(),
                };
                previous = steps;
            }
            total
        }
    }
}

fn count_class(class: &Class) -> usize {
    let ranges = ranges(class);
    let contains = |c: u32| {
        ranges
            .iter()
            .any(|&(start, end)| (start..=end).contains(&c))
    };
    // RE2 folds `A-Z` into `a-z` if the class has both cases of each letter.
    let folds = (0x61..=0x7A).all(|c| contains(c) == contains(c - 0x20));
    let kept = ranges
        .iter()
        .filter(|&&(start, end)| !(folds && start >= 0x41 && end <= 0x5A));
    let Class::Unicode(class) = class else {
        return kept.count();
    };
    let ascii = kept.filter(|&&(start, _)| start < 0x80).count();
    // RE2 builds a trie of the UTF-8 sequences (`Compiler::AddSuffix`).
    let mut trie = 0;
    let mut previous = Vec::<Utf8Range>::new();
    for range in class.iter().filter(|range| range.end() >= '\u{80}') {
        if range.start() <= '\u{80}' && range.end() == char::MAX {
            return ascii + NON_ASCII;
        }
        for sequence in Utf8Sequences::new(range.start().max('\u{80}'), range.end()) {
            let sequence = sequence.as_slice();
            trie += sequence.len() - shared(&previous, sequence);
            previous = sequence.to_vec();
        }
    }
    ascii + trie
}

fn ranges(class: &Class) -> Vec<(u32, u32)> {
    match class {
        Class::Unicode(class) => class
            .iter()
            .map(|range| (range.start().into(), range.end().into()))
            .collect(),
        Class::Bytes(class) => class
            .iter()
            .map(|range| (range.start().into(), range.end().into()))
            .collect(),
    }
}

/// A part of a branch that RE2 can share with the next branch. Literals are
/// split into bytes, because branches can share the start of a literal.
enum Step<'a> {
    Byte(u8),
    Sub(&'a Hir),
}

impl Step<'_> {
    fn count(&self) -> usize {
        match self {
            Self::Byte(_) => 1,
            Self::Sub(hir) => count(hir),
        }
    }

    /// Returns whether this can be part of a literal under `(?i)`, which
    /// turns a letter into a class such as `[Aa]`.
    fn is_case_folded(&self) -> bool {
        match self {
            Self::Byte(byte) => !byte.is_ascii_alphabetic(),
            Self::Sub(hir) => matches!(hir.kind(), HirKind::Class(class)
                if matches!(ranges(class)[..], [(a, b), (c, d)]
                    if a == b && c == d && a + 0x20 == c)),
        }
    }
}

/// RE2 shares equal classes and assertions, also if they repeat a fixed
/// number of times, but not other loops or groups.
impl PartialEq for Step<'_> {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Byte(a), Self::Byte(b)) => a == b,
            (Self::Sub(a), Self::Sub(b)) => {
                let once = match a.kind() {
                    HirKind::Repetition(repeat) if repeat.max == Some(repeat.min) => &repeat.sub,
                    _ => *a,
                };
                matches!(once.kind(), HirKind::Class(_) | HirKind::Look(_)) && a == b
            }
            _ => false,
        }
    }
}

fn steps(hir: &Hir) -> Vec<Step<'_>> {
    let subs = match hir.kind() {
        HirKind::Concat(subs) => subs,
        _ => core::slice::from_ref(hir),
    };
    let mut steps = Vec::new();
    for sub in subs {
        match sub.kind() {
            HirKind::Literal(Literal(bytes)) => steps.extend(bytes.iter().copied().map(Step::Byte)),
            _ => steps.push(Step::Sub(sub)),
        }
    }
    steps
}

/// Returns the length of the common prefix of `a` and `b`.
fn shared<T: PartialEq>(a: &[T], b: &[T]) -> usize {
    a.iter().zip(b).take_while(|(a, b)| a == b).count()
}
