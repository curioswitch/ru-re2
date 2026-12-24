// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! Sets of code points, and the Unicode 16.0.0 data ru-re2 uses, taken from
//! `regex-syntax`.
//!
//! A set is a sorted list of disjoint, non-adjacent inclusive ranges over
//! RE2's code space, `0..=0x10FFFF`, including surrogates. RE2's groups `C`,
//! `Cs` and `Any` contain the surrogates. A valid UTF-8 text cannot, but RE2
//! matches them in some malformed UTF-8. The sets keep
//! them as RE2 has them, so that the rewrite changes only what the Unicode
//! tables change.

use std::sync::OnceLock;

use regex_syntax::hir::{Class, ClassUnicode, ClassUnicodeRange, HirKind};

/// The largest code point.
pub(crate) const MAX: u32 = 0x10_FFFF;
const SURROGATES: (u32, u32) = (0xD800, 0xDFFF);

/// RE2's general categories; every other name but `Any` is a script.
const GENERAL_CATEGORIES: [&str; 36] = [
    "C", "Cc", "Cf", "Co", "Cs", "L", "Ll", "Lm", "Lo", "Lt", "Lu", "M", "Mc", "Me", "Mn", "N",
    "Nd", "Nl", "No", "P", "Pc", "Pd", "Pe", "Pf", "Pi", "Po", "Ps", "S", "Sc", "Sk", "Sm", "So",
    "Z", "Zl", "Zp", "Zs",
];

/// The code points whose Unicode groups or case folding differ between RE2
/// (Unicode 15.1.0) and `regex-syntax` (16.0.0). The exhaustive fuzz harness
/// tests check that nothing else differs.
pub(crate) const UNICODE_CHANGES: [(u32, u32); 50] = [
    (0x019B, 0x019B),
    (0x0264, 0x0264),
    (0x0897, 0x0897),
    (0x1B4E, 0x1B4F),
    (0x1B7F, 0x1B7F),
    (0x1C89, 0x1C8A),
    (0x2427, 0x2429),
    (0x31E4, 0x31E5),
    (0xA7CB, 0xA7CD),
    (0xA7DA, 0xA7DC),
    (0x105C0, 0x105F3),
    (0x10D40, 0x10D65),
    (0x10D69, 0x10D85),
    (0x10D8E, 0x10D8F),
    (0x10EC2, 0x10EC4),
    (0x10EFC, 0x10EFC),
    (0x11380, 0x11389),
    (0x1138B, 0x1138B),
    (0x1138E, 0x1138E),
    (0x11390, 0x113B5),
    (0x113B7, 0x113C0),
    (0x113C2, 0x113C2),
    (0x113C5, 0x113C5),
    (0x113C7, 0x113CA),
    (0x113CC, 0x113D5),
    (0x113D7, 0x113D8),
    (0x113E1, 0x113E2),
    (0x116D0, 0x116E3),
    (0x1171E, 0x1171E),
    (0x11BC0, 0x11BE1),
    (0x11BF0, 0x11BF9),
    (0x11F5A, 0x11F5A),
    (0x13460, 0x143FA),
    (0x16100, 0x16139),
    (0x16D40, 0x16D79),
    (0x18CFF, 0x18CFF),
    (0x1CC00, 0x1CCF9),
    (0x1CD00, 0x1CEB3),
    (0x1E5D0, 0x1E5FA),
    (0x1E5FF, 0x1E5FF),
    (0x1F8B2, 0x1F8BB),
    (0x1F8C0, 0x1F8C1),
    (0x1FA89, 0x1FA89),
    (0x1FA8F, 0x1FA8F),
    (0x1FABE, 0x1FABE),
    (0x1FAC6, 0x1FAC6),
    (0x1FADC, 0x1FADC),
    (0x1FADF, 0x1FADF),
    (0x1FAE9, 0x1FAE9),
    (0x1FBCB, 0x1FBEF),
];

/// A set of code points: sorted, disjoint, non-adjacent inclusive ranges.
pub(crate) type Ranges = Vec<(u32, u32)>;

/// Sorts and merges `ranges` into a set.
pub(crate) fn normalize(mut ranges: Ranges) -> Ranges {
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

/// The code points of `0..=MAX` not in `set`.
pub(crate) fn complement(set: &[(u32, u32)]) -> Ranges {
    let mut out = Vec::with_capacity(set.len() + 1);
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

/// Whether `set` holds any code point of `lo..=hi`.
pub(crate) fn intersects(set: &[(u32, u32)], lo: u32, hi: u32) -> bool {
    let at = set.partition_point(|&(_, end)| end < lo);
    set.get(at).is_some_and(|&(start, _)| start <= hi)
}

/// Returns `set` plus the Unicode 16.0.0 simple case folding equivalents of
/// every code point in it, as `regex-syntax` folds a class under `(?i)`.
/// Surrogates have no equivalents.
pub(crate) fn fold_closure(set: &[(u32, u32)]) -> Ranges {
    let mut scalars = Vec::with_capacity(set.len());
    let mut surrogates = Vec::new();
    for &(lo, hi) in set {
        for (start, end) in [
            (lo, hi.min(SURROGATES.0 - 1)),
            (lo.max(SURROGATES.1 + 1), hi),
        ] {
            if start <= end {
                // The split above keeps the range out of the surrogates,
                // and sets stop at `MAX`.
                let (Some(start), Some(end)) = (char::from_u32(start), char::from_u32(end)) else {
                    unreachable!("range {start:X}-{end:X} outside the code space");
                };
                scalars.push(ClassUnicodeRange::new(start, end));
            }
        }
        if lo <= SURROGATES.1 && SURROGATES.0 <= hi {
            surrogates.push((lo.max(SURROGATES.0), hi.min(SURROGATES.1)));
        }
    }
    let mut class = ClassUnicode::new(scalars);
    class.case_fold_simple();
    surrogates.extend(from_class(&class));
    normalize(surrogates)
}

/// The Unicode 16.0.0 simple case folding orbit of `c`.
pub(crate) fn orbit(c: u32) -> Ranges {
    fold_closure(&[(c, c)])
}

/// The code points whose case folding orbit differs between Unicode 15.1.0
/// and 16.0.0. These are the members of every orbit that has more than one
/// member and contains a code point of [`UNICODE_CHANGES`]. The tests check
/// the result against RE2's own table.
pub(crate) fn fold_changed() -> &'static [(u32, u32)] {
    static FOLD_CHANGED: OnceLock<Ranges> = OnceLock::new();
    FOLD_CHANGED.get_or_init(|| {
        let mut changed = Vec::new();
        for &(lo, hi) in &UNICODE_CHANGES {
            for c in lo..=hi {
                let orbit = orbit(c);
                if orbit != [(c, c)] {
                    changed.extend(orbit);
                }
            }
        }
        normalize(changed)
    })
}

/// ru-re2's set for the RE2 group `name` (`Any`, a general category or a
/// script). `C` is `regex`'s `Other`, which includes the unassigned code
/// points. The groups that hold the surrogates in
/// RE2, `C`, `Cs` and `Any`, hold them here too.
///
/// # Errors
///
/// For a name RE2 does not accept, or one `regex-syntax` does not parse to
/// a class (which the tests rule out).
pub(crate) fn group(name: &str) -> Result<Ranges, String> {
    match name {
        "Any" => return Ok(vec![(0, MAX)]),
        // `regex-syntax` has no surrogates, which no `char` is: ru-re2's
        // Valid UTF-8 cannot contain a surrogate (`Cs`).
        "Cs" => return Ok(vec![SURROGATES]),
        _ => {}
    }
    let query = if GENERAL_CATEGORIES.contains(&name) {
        format!("\\p{{gc={name}}}")
    } else if crate::groups::UNICODE_GROUPS.binary_search(&name).is_ok() {
        format!("\\p{{sc={name}}}")
    } else {
        return Err(format!("invalid Unicode group {name:?}"));
    };
    let hir = regex_syntax::Parser::new()
        .parse(&query)
        .map_err(|error| format!("regex-syntax rejects {query}: {error}"))?;
    let mut set = match hir.kind() {
        HirKind::Class(Class::Unicode(class)) => from_class(class),
        // A class of one code point, as `\p{Zl}`, is a literal.
        HirKind::Literal(literal) => std::str::from_utf8(&literal.0)
            .map_err(|error| format!("regex-syntax parses {query} to {error}"))?
            .chars()
            .map(|c| (u32::from(c), u32::from(c)))
            .collect(),
        kind => return Err(format!("regex-syntax parses {query} to {kind:?}")),
    };
    if name == "C" {
        set.push(SURROGATES);
    }
    Ok(normalize(set))
}

fn from_class(class: &ClassUnicode) -> Ranges {
    class
        .ranges()
        .iter()
        .map(|range| (u32::from(range.start()), u32::from(range.end())))
        .collect()
}
