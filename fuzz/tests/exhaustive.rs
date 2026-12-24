// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

// Includes work from:
//
// Copyright 2008 The RE2 Authors.  All Rights Reserved.
// Use of this source code is governed by a BSD-style
// license that can be found in the LICENSE file.

//! Port of RE2's exhaustive tests (`re2/testing/exhaustive*_test.cc`), their
//! generators (`regexp_generator.cc`, `string_generator.cc`) and the modes and
//! searches of `tester.cc`. Every generated pattern runs on every generated
//! text. RE2 compares its own engines there, and this port compares ru-re2
//! with RE2.
//!
//! RE2's tester ignores the wrapper that its tests pass, such as `(?i:%s)`.
//! This port runs each pattern without the wrapper, as RE2 does, and with it.
//!
//! Run with `cargo make test-exhaustive`.

#[path = "exhaustive/random.rs"]
mod random;

use std::iter::successors;
use std::thread;

use ru_re2::{Regex, longest};
use ru_re2_fuzz::Api;
use ru_re2_fuzz::api::Str;
use ru_re2_fuzz::compare::{on_boundaries, same_groups};
use ru_re2_fuzz::input::{Anchor, Options};
use ru_re2_fuzz::oracle::{build_bytes, re2_anchor, re2_options};

/// The modes of RE2's tester: the flags that it puts before a pattern, and
/// whether the encoding is Latin-1.
const PARSE_MODES: &[(&str, bool)] = &[
    ("", false),
    ("", true),
    ("(?m)", false),
    ("(?U)(?m)", false),
    ("(?m)", true),
];

const EGREP_OPS: &[&str] = &["%s%s", "%s|%s", "%s*", "%s+", "%s?", r"%s\C*"];

const REPETITION_OPS: &[&str] = &[
    "%s{0}", "%s{0,}", "%s{1}", "%s{1,}", "%s{0,1}", "%s{0,2}", "%s{1,2}", "%s{2}", "%s{2,}",
    "%s{3,4}", "%s{4,5}", "%s*", "%s+", "%s?", "%s*?", "%s+?", "%s??",
];

const CLASSES: &[&str] = &[
    ".",
    "^",
    "$",
    r"\a",
    r"\f",
    r"\n",
    r"\r",
    r"\t",
    r"\v",
    r"\d",
    r"\D",
    r"\s",
    r"\S",
    r"\w",
    r"\W",
    r"\b",
    r"\B",
    "[[:alnum:]]",
    "[[:alpha:]]",
    "[[:blank:]]",
    "[[:cntrl:]]",
    "[[:digit:]]",
    "[[:graph:]]",
    "[[:lower:]]",
    "[[:print:]]",
    "[[:punct:]]",
    "[[:space:]]",
    "[[:upper:]]",
    "[[:xdigit:]]",
    r"[\s\S]",
    r"[\d\D]",
    r"[^\w\W]",
    r"[^\d\D]",
];

/// Generates every expression of at most `max_atoms` atoms and `max_ops`
/// operators (`RegexpGenerator`).
struct Patterns<'a> {
    max_atoms: usize,
    max_ops: usize,
    atoms: &'a [&'a str],
    ops: &'a [&'a str],
}

impl Patterns<'_> {
    /// Adds the expressions that start with the postfix program that left
    /// `stack` and used `ops` operators and `atoms` atoms.
    fn generate(&self, stack: &[String], ops: usize, atoms: usize, out: &mut Vec<String>) {
        if let [pattern] = stack {
            out.extend(variants(pattern));
        }
        // Too many operators are needed to get back to one expression.
        if ops + stack.len() > self.max_ops + 1 {
            return;
        }
        if atoms < self.max_atoms {
            for atom in self.atoms {
                let stack = [stack, &[(*atom).to_owned()]].concat();
                self.generate(&stack, ops, atoms + 1, out);
            }
        }
        if ops < self.max_ops {
            for op in self.ops {
                if let Some(stack) = apply(op, stack) {
                    self.generate(&stack, ops + 1, atoms, out);
                }
            }
        }
    }
}

/// Applies an operator to the last expressions of `stack`. Returns `None` if
/// there are too few.
fn apply(op: &str, stack: &[String]) -> Option<Vec<String>> {
    let rest = stack.len().checked_sub(op.matches("%s").count())?;
    let expression = stack[rest..]
        .iter()
        .fold(op.to_owned(), |op, arg| op.replacen("%s", arg, 1));
    Some([&stack[..rest], &[format!("(?:{expression})")]].concat())
}

/// The patterns that RE2 tests for each expression (`RunPostfix`).
fn variants(pattern: &str) -> [String; 4] {
    [
        pattern.to_owned(),
        format!("^(?:{pattern})$"),
        format!("^(?:{pattern})"),
        format!("(?:{pattern})$"),
    ]
}

/// Every string of at most `max_len` letters, shortest first.
fn strings(max_len: usize, letters: &[String]) -> Vec<String> {
    successors(Some(vec![String::new()]), |shorter| {
        Some(
            shorter
                .iter()
                .flat_map(|s| letters.iter().map(move |letter| format!("{s}{letter}")))
                .collect(),
        )
    })
    .take(max_len + 1)
    .flatten()
    .collect()
}

fn letters(s: &str) -> Vec<String> {
    s.chars().map(String::from).collect()
}

/// Puts `pattern` into `wrapper`, which is empty if there is none.
fn wrap(wrapper: &str, pattern: &str) -> String {
    if wrapper.is_empty() {
        return pattern.to_owned();
    }
    wrapper.replace("%s", pattern)
}

/// Checks every generated pattern on every text (`ExhaustiveTest`).
fn exhaustive(patterns: &Patterns, texts: &[String], wrapper: &str, top_wrapper: &str) {
    let mut generated = Vec::new();
    patterns.generate(&[], 0, 0, &mut generated);
    check_all(&generated, texts, wrapper, top_wrapper);
}

/// Checks patterns on several threads (`ExhaustiveTester`).
fn check_all(patterns: &[String], texts: &[String], wrapper: &str, top_wrapper: &str) {
    let workers = thread::available_parallelism().map_or(1, usize::from);
    thread::scope(|scope| {
        for chunk in patterns.chunks(patterns.len().div_ceil(workers)) {
            scope.spawn(move || {
                for pattern in chunk {
                    check(&wrap(top_wrapper, pattern), texts);
                    // A plain group around the pattern changes nothing.
                    if !["", "(?:%s)"].contains(&wrapper) {
                        check(&wrap(top_wrapper, &wrap(wrapper, pattern)), texts);
                    }
                }
            });
        }
    });
}

/// `EgrepTest`, which always has at most 3 atoms and 2 operators.
fn egrep(atoms: &str, max_len: usize, text: &str, wrapper: &str) {
    let atoms = letters(atoms);
    let patterns = Patterns {
        max_atoms: 3,
        max_ops: 2,
        atoms: &atoms.iter().map(String::as_str).collect::<Vec<_>>(),
        ops: EGREP_OPS,
    };
    let texts = strings(max_len, &letters(text));
    for top in ["", "^(?:%s)", "(?:%s)$", "^(?:%s)$"] {
        exhaustive(&patterns, &texts, wrapper, top);
    }
}

/// Checks a pattern in every mode, for the leftmost-first and the
/// leftmost-longest match (`Tester`).
fn check(pattern: &str, texts: &[String]) {
    for longest_match in [false, true] {
        for &(flags, latin1) in PARSE_MODES {
            let options = Options {
                latin1,
                longest_match,
                ..Options::default()
            };
            check_mode(flags, pattern, &options, texts);
        }
    }
}

fn check_mode(flags: &str, pattern: &str, options: &Options, texts: &[String]) {
    // Only a bare `\B` matches inside a character.
    let inside_character = pattern == r"\B";
    let pattern = &format!("{flags}{pattern}");
    let bytes = build_bytes(pattern, options);
    // The `&str` types do not support Latin-1.
    let string = (!options.latin1).then(|| -> Result<Box<dyn Api<Rewrite = String>>, _> {
        Ok(if options.longest_match {
            Box::new(Str(longest::Regex::new(pattern)?))
        } else {
            Box::new(Str(Regex::new(pattern)?))
        })
    });
    // Skipped: DIFFERENCES.md#c-works-only-in-latin-1-mode.
    if pattern.contains(r"\C") && !options.latin1 {
        for error in [bytes.err(), string.and_then(Result::err)] {
            let error: Option<ru_re2::Error> = error;
            assert_eq!(
                error.map(|error| error.to_string()).as_deref(),
                Some(r"invalid escape sequence: \C"),
                "{pattern}"
            );
        }
        return;
    }
    let bytes = bytes.unwrap_or_else(|error| panic!("{pattern:?} with {options:?}: {error}"));
    let string = string.map(|string| string.unwrap_or_else(|error| panic!("{pattern:?}: {error}")));
    let re2 = re2_oracle::Regex::with_options(pattern.as_bytes(), &re2_options(options)).unwrap();
    let groups = re2.number_of_capturing_groups();
    assert!(
        same_groups(groups, bytes.groups(), options).is_some(),
        "{pattern:?}"
    );

    for text in texts {
        let len = text.len();
        // RE2 also searches the text without its first or its last byte, with
        // all of it as context.
        let ranges = [0..len, 1..len, 0..len.saturating_sub(1)];
        let ranges = if text.is_empty() {
            &ranges[..1]
        } else {
            &ranges[..]
        };
        for range in ranges {
            for anchor in [Anchor::Start, Anchor::Unanchored, Anchor::Both] {
                let expected =
                    re2.match_spans(text.as_bytes(), range.start, range.end, re2_anchor(anchor));
                macro_rules! check {
                    ($found:expr, $expected:expr) => {
                        assert_eq!(
                            $found, $expected,
                            "{pattern:?} on {text:?} {range:?} {anchor:?} with {options:?}"
                        )
                    };
                }
                check!(
                    bytes.captures_range(text.as_bytes(), range.clone(), anchor),
                    expected
                );
                // The Rust API has only unanchored searches to the end.
                if anchor != Anchor::Unanchored || range.end < len {
                    continue;
                }
                check!(bytes.captures_at(text.as_bytes(), range.start), expected);
                let Some(string) = &string else { continue };
                if !text.is_char_boundary(range.start) {
                    continue;
                }
                let expected = if inside_character {
                    on_boundaries(&re2, text.as_bytes(), range.clone())
                } else {
                    expected
                };
                check!(string.captures_at(text.as_bytes(), range.start), expected);
            }
        }
    }
}

#[test]
#[ignore = "exhaustive"]
fn egrep_literals_lowercase() {
    egrep("abc.", 3, "abc", "");
}

#[test]
#[ignore = "exhaustive"]
fn egrep_literals_mixed_case() {
    egrep("AaBb.", 2, "AaBb", "");
}

/// The punctuation surrounds `A-Z` and `a-z` in ASCII.
#[test]
#[ignore = "exhaustive"]
fn egrep_literals_fold_case() {
    egrep("abAB.", 2, "aBc@_~", "(?i:%s)");
}

#[test]
#[ignore = "exhaustive"]
fn egrep_literals_utf8() {
    egrep("ab.", 4, "a\u{263A}", "");
}

#[test]
#[ignore = "exhaustive"]
fn repetition_simple() {
    let patterns = Patterns {
        max_atoms: 3,
        max_ops: 2,
        atoms: &["a", "b", "c", "."],
        ops: REPETITION_OPS,
    };
    exhaustive(&patterns, &strings(6, &letters("ab")), "(?:%s)", "");
    exhaustive(&patterns, &strings(40, &letters("a")), "(?:%s)", "");
}

#[test]
#[ignore = "exhaustive"]
fn repetition_capturing() {
    let mut patterns = Patterns {
        max_atoms: 3,
        max_ops: 2,
        atoms: &["a", "(a)", "b"],
        ops: REPETITION_OPS,
    };
    exhaustive(&patterns, &strings(7, &letters("ab")), "(?:%s)", "");
    patterns.atoms = &["a", "(a)"];
    exhaustive(&patterns, &strings(50, &letters("a")), "(?:%s)", "");
}

#[test]
#[ignore = "exhaustive"]
fn empty_string_exhaustive() {
    let patterns = Patterns {
        max_atoms: 2,
        max_ops: 2,
        atoms: &["(?:)", "a"],
        ops: EGREP_OPS,
    };
    exhaustive(&patterns, &strings(5, &letters("ab")), "", "");
}

#[test]
#[ignore = "exhaustive"]
fn punctuation_literals() {
    let patterns = Patterns {
        max_atoms: 1,
        max_ops: 1,
        atoms: &[
            r"\(", r"\)", r"\*", r"\+", r"\?", r"\{", r"\}", r"\[", r"\]", r"\\", r"\^", r"\$",
            r"\.",
        ],
        ops: EGREP_OPS,
    };
    exhaustive(&patterns, &strings(2, &letters(r"()*+?{}[]\^$.")), "", "");
}

#[test]
#[ignore = "exhaustive"]
fn line_ends_exhaustive() {
    let patterns = Patterns {
        max_atoms: 2,
        max_ops: 2,
        atoms: &["(?:^)", "(?:$)", ".", "a", r"\n", r"(?:\A)", r"(?:\z)"],
        ops: EGREP_OPS,
    };
    exhaustive(&patterns, &strings(4, &letters("ab\n")), "", "");
}

fn character_classes(wrapper: &str) {
    let patterns = Patterns {
        max_atoms: 2,
        max_ops: 1,
        atoms: &[
            "[a]", "[b]", "[ab]", "[^bc]", "[b-d]", "[^b-d]", "[]a]", "[-a]", "[a-]", "[^-a]",
            "[a-b-c]", "a", "b", ".",
        ],
        ops: EGREP_OPS,
    };
    exhaustive(&patterns, &strings(5, &letters("ab")), wrapper, "");
}

#[test]
#[ignore = "exhaustive"]
fn character_classes_exhaustive() {
    character_classes("");
}

#[test]
#[ignore = "exhaustive"]
fn character_classes_exhaustive_ab() {
    character_classes("a%sb");
}

/// Runs the classes on Latin-1 and on the characters around each larger
/// power of two, which include every change in the length of the encoding.
fn interesting_utf8((before, after): (&str, &str), wrapper: &str) {
    let characters: Vec<char> = (1..264)
        .chain((9..=20).flat_map(|bit| (1 << bit) - 8..(1 << bit) + 8))
        .chain(0x10_FFF7..=0x10_FFFF)
        .map(|c| char::from_u32(c).unwrap())
        .collect();
    let patterns = Patterns {
        max_atoms: 1,
        max_ops: 0,
        atoms: CLASSES,
        ops: &[],
    };
    let texts: Vec<String> = characters
        .iter()
        .map(|c| format!("{before}{c}{after}"))
        .collect();
    exhaustive(&patterns, &strings(1, &texts), wrapper, "");
}

#[test]
#[ignore = "exhaustive"]
fn interesting_utf8_single_ops() {
    interesting_utf8(("", ""), "");
}

#[test]
#[ignore = "exhaustive"]
fn interesting_utf8_ab() {
    interesting_utf8(("a", "b"), "a%sb");
}
