// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! Tests every Unicode group RE2 accepts, in six forms, with and without case
//! folding and `never_nl`, over every code point.
//!
//! RE2 on the rewrite must match exactly the
//! set that RE2's algorithm gives with ru-re2's tables. RE2 on the original
//! must match it too, except for the code points in the Unicode changes list
//! and, for `C`, the unassigned code points.
//!
//! Run with `--release -- --ignored`.

use std::sync::Mutex;
use std::thread;

use super::common::{
    MAX, Ranges, Re2Engine, complement, matches_exactly, mismatches, normalize, split_texts,
};
use re2_unicode16::Options;
use regex_syntax::hir::{Class, ClassUnicode, ClassUnicodeRange, HirKind};

const SURROGATES: (u32, u32) = (0xD800, 0xDFFF);
const NEWLINE: u32 = 0x0A;

/// The forms of a group `X`, as `(pattern, negated, with_a)`: the set is
/// the group's (folded), complemented if `negated`, plus `a` if `with_a`.
const FORMS: [(&str, bool, bool); 6] = [
    (r"\p{X}", false, false),
    (r"\P{X}", true, false),
    (r"\p{^X}", true, false),
    (r"[\p{X}]", false, false),
    (r"[^\p{X}]", true, false),
    (r"[a\P{X}]", true, true),
];

fn fold(set: &Ranges) -> Ranges {
    let mut scalars = Vec::new();
    let mut out = Vec::new();
    for &(lo, hi) in set {
        for (start, end) in [
            (lo, hi.min(SURROGATES.0 - 1)),
            (lo.max(SURROGATES.1 + 1), hi),
        ] {
            if let (Some(start), Some(end)) = (char::from_u32(start), char::from_u32(end))
                && start <= end
            {
                scalars.push(ClassUnicodeRange::new(start, end));
            }
        }
        if lo <= SURROGATES.1 && SURROGATES.0 <= hi {
            out.push((lo.max(SURROGATES.0), hi.min(SURROGATES.1)));
        }
    }
    let mut class = ClassUnicode::new(scalars);
    class.case_fold_simple();
    out.extend(
        class
            .ranges()
            .iter()
            .map(|r| (u32::from(r.start()), u32::from(r.end()))),
    );
    normalize(out)
}

fn remove(set: &Ranges, c: u32) -> Ranges {
    let mut out = Vec::new();
    for &(lo, hi) in set {
        if lo <= c && c <= hi {
            if lo < c {
                out.push((lo, c - 1));
            }
            if c < hi {
                out.push((c + 1, hi));
            }
        } else {
            out.push((lo, hi));
        }
    }
    out
}

/// RE2's set for a form, with ru-re2's group `group`.
fn expected(group: &Ranges, form: (&str, bool, bool), options: Options) -> Ranges {
    let (_, negated, with_a) = form;
    let mut set = if options.case_insensitive {
        fold(group)
    } else {
        group.clone()
    };
    if negated {
        set = complement(&set);
    }
    if with_a {
        set.push((u32::from(b'a'), u32::from(b'a')));
        if options.case_insensitive {
            set.push((u32::from(b'A'), u32::from(b'A')));
        }
        set = normalize(set);
    }
    if options.never_nl {
        remove(&set, NEWLINE)
    } else {
        set
    }
}

fn unassigned() -> Ranges {
    let hir = regex_syntax::Parser::new()
        .parse(r"\p{gc=Cn}")
        .expect("Cn parses");
    let HirKind::Class(Class::Unicode(class)) = hir.kind() else {
        panic!("Cn is a class");
    };
    let mut set: Ranges = class
        .ranges()
        .iter()
        .map(|r| (u32::from(r.start()), u32::from(r.end())))
        .collect();
    set.push(SURROGATES);
    normalize(set)
}

fn unicode_changes() -> Ranges {
    re2_unicode16::unicode_changes()
        .map(|range| (*range.start(), *range.end()))
        .collect()
}

fn minus(set: &Ranges, other: &Ranges) -> Ranges {
    let mut out = complement(set);
    out.extend(other);
    complement(&normalize(out))
}

/// Checks one engine; on a mismatch, describes it.
fn check(
    what: &str,
    engine: Result<Re2Engine, String>,
    set: &Ranges,
    universe: &Ranges,
) -> Option<String> {
    let engine = match engine {
        Ok(engine) => engine,
        Err(error) => return Some(format!("{what}: does not compile: {error}")),
    };
    let texts = split_texts(set, universe);
    if matches_exactly(&engine, set, universe, &texts) {
        return None;
    }
    let wrong = mismatches(&engine, set, universe, 12);
    let wrong: Vec<_> = wrong.iter().map(|c| format!("{c:X}")).collect();
    Some(format!(
        "{what}: differs from the expected set at {}",
        wrong.join(" ")
    ))
}

fn check_case(
    name: &str,
    form: (&str, bool, bool),
    options: Options,
    listed: &Ranges,
) -> Vec<String> {
    let group: Ranges = re2_unicode16::unicode_group(name)
        .expect("a group")
        .into_iter()
        .map(|range| (*range.start(), *range.end()))
        .collect();
    let pattern = form.0.replace('X', name);
    let set = expected(&group, form, options);
    let all: Ranges = vec![(0, MAX)];
    let rewritten = match re2_unicode16::rewrite(&pattern, &options) {
        Ok(rewritten) => rewritten,
        Err(error) => return vec![format!("{pattern} {options:?}: rewrite: {error}")],
    };
    let checks = [
        check(
            "RE2 on the rewrite",
            Re2Engine::new(&rewritten.pattern, rewritten.options),
            &set,
            &all,
        ),
        check(
            "RE2 on the original",
            Re2Engine::new(&pattern, options),
            &set,
            &minus(&all, listed),
        ),
    ];
    checks
        .into_iter()
        .flatten()
        .map(|failure| format!("{pattern} {options:?}: {failure}"))
        .collect()
}

#[test]
#[ignore = "exhaustive: about a minute in release"]
fn every_group_every_code_point() {
    let changes = unicode_changes();
    let unassigned = unassigned();
    let mut cases = Vec::new();
    // RE2_UNICODE16_GROUPS=Lu,C limits the run to those groups.
    let only = std::env::var("RE2_UNICODE16_GROUPS").ok();
    let only: Option<Vec<&str>> = only.as_deref().map(|names| names.split(',').collect());
    for name in re2_unicode16::unicode_group_names() {
        if only.as_ref().is_some_and(|only| !only.contains(&name)) {
            continue;
        }
        for form in FORMS {
            for (case_insensitive, never_nl) in
                [(false, false), (true, false), (false, true), (true, true)]
            {
                let options = Options {
                    case_insensitive,
                    never_nl,
                    ..Options::default()
                };
                cases.push((name, form, options));
            }
        }
    }
    let next = Mutex::new(cases.iter());
    let failures = Mutex::new(Vec::new());
    let threads = thread::available_parallelism().map_or(4, std::num::NonZero::get);
    thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                loop {
                    let Some(&(name, form, options)) = next.lock().expect("lock").next() else {
                        break;
                    };
                    let listed = if name == "C" { &unassigned } else { &changes };
                    let found = check_case(name, form, options, listed);
                    failures.lock().expect("lock").extend(found);
                }
            });
        }
    });
    let failures = failures.into_inner().expect("lock");
    println!("{} cases, {} failures", cases.len(), failures.len());
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
