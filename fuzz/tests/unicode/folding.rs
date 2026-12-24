// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! Case folding tests. They check that:
//!
//! - All of RE2's 15.1.0 fold pairs are Unicode 16.0.0 pairs.
//! - The rewriter substitutes exactly the code points whose folding changed.
//!
//! Run with `--release -- --ignored`.

use std::fmt::Write as _;

use super::common::{
    MAX, Ranges, Re2Engine, complement, matches_exactly, mismatches, normalize, re2, split_texts,
};
use re2_unicode16::Options;

const FOLD: Options = Options {
    case_insensitive: true,
    dot_nl: false,
    never_nl: false,
    never_capture: false,
    literal: false,
};

/// An entry of RE2's `unicode_casefold` table: `lo`, `hi` and the delta,
/// with `EvenOdd` as 1, `OddEven` as -1 and the `Skip` variants as RE2's
/// `1 << 30` and `(1 << 30) + 1`.
type Fold = (u32, u32, i64);

const EVEN_ODD_SKIP: i64 = 1 << 30;
const ODD_EVEN_SKIP: i64 = EVEN_ODD_SKIP + 1;

/// RE2's case folding table, read from the source the oracle builds.
fn re2_folds() -> Vec<Fold> {
    let path = format!("{}/re2/unicode_casefold.cc", re2_oracle::RE2_SOURCE_DIR);
    let source = std::fs::read_to_string(path).expect("RE2's unicode_casefold.cc");
    let table = source
        .split("const CaseFold unicode_casefold[] = {")
        .nth(1)
        .and_then(|rest| rest.split("};").next())
        .expect("the unicode_casefold table");
    let folds: Vec<Fold> = table
        .lines()
        .filter_map(|line| line.trim().strip_prefix("{ ")?.strip_suffix(" },"))
        .map(|entry| {
            let fields: Vec<&str> = entry.split(", ").collect();
            let delta = match fields[2] {
                "EvenOdd" => 1,
                "OddEven" => -1,
                "EvenOddSkip" => EVEN_ODD_SKIP,
                "OddEvenSkip" => ODD_EVEN_SKIP,
                number => number.parse().expect("a delta"),
            };
            (
                fields[0].parse().expect("lo"),
                fields[1].parse().expect("hi"),
                delta,
            )
        })
        .collect();
    let count: usize = source
        .split("const int num_unicode_casefold = ")
        .nth(1)
        .and_then(|rest| rest.split(';').next()?.parse().ok())
        .expect("num_unicode_casefold");
    assert_eq!(folds.len(), count);
    folds
}

/// RE2's `CycleFoldRune`.
fn cycle_fold(folds: &[Fold], r: u32) -> u32 {
    let at = folds.partition_point(|&(_, hi, _)| hi < r);
    let Some(&(lo, _, delta)) = folds.get(at) else {
        return r;
    };
    if r < lo {
        return r;
    }
    let r = i64::from(r);
    let skip = |r: i64| (r - i64::from(lo)) % 2 == 1;
    let folded = match delta {
        EVEN_ODD_SKIP if skip(r) => r,
        1 | EVEN_ODD_SKIP => r + if r % 2 == 0 { 1 } else { -1 },
        ODD_EVEN_SKIP if skip(r) => r,
        -1 | ODD_EVEN_SKIP => r + if r % 2 == 1 { 1 } else { -1 },
        delta => r + delta,
    };
    u32::try_from(folded).expect("a code point")
}

/// RE2's 15.1.0 folding orbit of `c`.
fn re2_orbit(folds: &[Fold], c: u32) -> Ranges {
    let mut orbit = vec![(c, c)];
    let mut r = cycle_fold(folds, c);
    while r != c {
        orbit.push((r, r));
        assert!(orbit.len() <= 10, "orbit of {c:X} too long");
        r = cycle_fold(folds, r);
    }
    normalize(orbit)
}

fn orbit16(c: u32) -> Ranges {
    re2_unicode16::fold_orbit(c)
        .into_iter()
        .map(|range| (*range.start(), *range.end()))
        .collect()
}

fn subset(small: &[(u32, u32)], big: &[(u32, u32)]) -> bool {
    // Adjacent ranges are merged, so each small interval must fit in one big interval.
    small
        .iter()
        .all(|&(lo, hi)| big.iter().any(|&(start, end)| start <= lo && hi <= end))
}

fn class_of(set: &Ranges) -> String {
    let mut out = String::from("[");
    for &(lo, hi) in set {
        write!(out, "\\x{{{lo:X}}}-\\x{{{hi:X}}}").expect("writing to a String");
    }
    out.push(']');
    out
}

#[test]
#[ignore = "exhaustive: every code point"]
fn re2_pairs_are_unicode16_pairs() {
    let folds = re2_folds();
    let mut changed = 0;
    let mut candidates = Vec::new();
    for c in (0..=MAX).filter(|c| !(0xD800..=0xDFFF).contains(c)) {
        let (old, new) = (re2_orbit(&folds, c), orbit16(c));
        assert!(
            subset(&old, &new),
            "{c:X}: RE2 {old:X?}, Unicode 16.0.0 {new:X?}"
        );
        let rewritten = re2_unicode16::rewrite(&format!(r"\x{{{c:X}}}"), &FOLD).expect("rewrites");
        assert_eq!(
            rewritten.rules.unicode_version,
            old != new,
            "{c:X}: {old:X?} {new:X?}"
        );
        changed += usize::from(old != new);
        if old.len() > 1 || old[0].0 != old[0].1 || new.len() > 1 || new[0].0 != new[0].1 {
            candidates.push(c);
        }
    }
    println!(
        "{changed} code points changed folding; {} fold in either version",
        candidates.len()
    );
    // This uses RE2 itself, not the table read above. For each bit, take the
    // Unicode 16.0.0 orbits whose least member has that bit set. Together they
    // form a set that is closed under Unicode 16.0.0 folding, so RE2's folding
    // must not add anything to it.
    let all = vec![(0, MAX)];
    for bit in 0..21 {
        let set = normalize(
            candidates
                .iter()
                .map(|&c| orbit16(c))
                .filter(|orbit| orbit[0].0 >> bit & 1 == 1)
                .flatten()
                .collect(),
        );
        if set.is_empty() {
            continue;
        }
        let engine = Re2Engine::new(&class_of(&set), FOLD).expect("RE2 compiles");
        assert!(
            matches_exactly(&engine, &set, &all, &split_texts(&set, &all)),
            "bit {bit}"
        );
    }
}

/// RE2's folding of its ASCII Perl and POSIX classes is Unicode 16.0.0's,
/// so the rewriter leaves them as they are.
#[test]
#[ignore = "exhaustive: every code point"]
fn ascii_classes_fold_alike() {
    let all = vec![(0, MAX)];
    let classes = [
        r"\d",
        r"\D",
        r"\s",
        r"\S",
        r"\w",
        r"\W",
        "[[:alnum:]]",
        "[[:^alnum:]]",
        "[[:alpha:]]",
        "[[:^alpha:]]",
        "[[:ascii:]]",
        "[[:^ascii:]]",
        "[[:blank:]]",
        "[[:^blank:]]",
        "[[:cntrl:]]",
        "[[:^cntrl:]]",
        "[[:digit:]]",
        "[[:^digit:]]",
        "[[:graph:]]",
        "[[:^graph:]]",
        "[[:lower:]]",
        "[[:^lower:]]",
        "[[:print:]]",
        "[[:^print:]]",
        "[[:punct:]]",
        "[[:^punct:]]",
        "[[:space:]]",
        "[[:^space:]]",
        "[[:upper:]]",
        "[[:^upper:]]",
        "[[:word:]]",
        "[[:^word:]]",
        "[[:xdigit:]]",
        "[[:^xdigit:]]",
    ];
    for class in classes {
        let negated = class.contains('^') || class.chars().nth(1).is_some_and(char::is_uppercase);
        let positive = class
            .replace('^', "")
            .replace(r"\D", r"\d")
            .replace(r"\S", r"\s")
            .replace(r"\W", r"\w");
        let plain = re2(&format!("^{positive}$"), Options::default()).expect("RE2 compiles");
        let ascii: Ranges = normalize(
            (0..0x80u8)
                .filter(|&c| plain.is_match(&char::from(c).to_string()))
                .map(|c| (u32::from(c), u32::from(c)))
                .collect(),
        );
        let folded = normalize(
            ascii
                .iter()
                .flat_map(|&(lo, hi)| (lo..=hi).flat_map(orbit16))
                .collect(),
        );
        let set = if negated { complement(&folded) } else { folded };
        let rewritten = re2_unicode16::rewrite(class, &FOLD).expect("rewrites");
        assert!(rewritten.is_identity(), "{class}");
        let engine = Re2Engine::new(class, FOLD).expect("RE2 compiles");
        let texts = split_texts(&set, &all);
        assert!(
            matches_exactly(&engine, &set, &all, &texts),
            "{class}: {:X?}",
            mismatches(&engine, &set, &all, 10)
        );
    }
}
