// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! A repetition operator applied to an atom that already has one. RE2
//! accepts this when a flag group separates them, as in `a*(?i)*`. Each
//! operator wraps the atom and its earlier operators in `(?:…)`.

use super::{CAPTURING, Options, translate};

const SWAP_GREED: Options = Options {
    swap_greed: true,
    ..CAPTURING
};

const NEVER_CAPTURE: Options = Options {
    never_capture: true,
    ..CAPTURING
};

const LATIN1: Options = Options {
    latin1: true,
    ..CAPTURING
};

#[test]
fn stacked_operators() {
    for (pattern, options, expected) in [
        ("a*(?i)*", &CAPTURING, "(?:a*)*(?i)"),
        ("a*(?i)*(?i)*", &CAPTURING, "(?:(?:a*)*)*(?i)(?i)"),
        ("a+?(?i)??(?s)*?", &CAPTURING, "(?:(?:a+?)??)*?(?i)(?s)"),
        (
            "a{2}(?i){3,}(?s){0,1}?",
            &CAPTURING,
            "(?:(?:a{2}){3,}){0,1}?(?i)(?s)",
        ),
        ("a*(?i)(?s)+(?m)?", &CAPTURING, "(?:(?:a*)+)?(?i)(?s)(?m)"),
        ("(ab)*(?i)+(?s)?", &CAPTURING, "(?:(?:(ab)*)+)?(?i)(?s)"),
        (
            "((a*(?i)*)+(?s)?)*(?m)*",
            &CAPTURING,
            "(?:((?:((?:a*)*(?i))+)?(?s))*)*(?m)",
        ),
        ("x(a*(?i)+)(?s)*y", &CAPTURING, "x((?:a*)+(?i))*(?s)y"),
        (
            "a*(?i)*|b+(?s)+?|c",
            &CAPTURING,
            "(?:a*)*(?i)|(?:b+)+?(?s)|c",
        ),
        (
            r"[a-c]*(?i)*\pL+(?s)?",
            &CAPTURING,
            r"(?:[a-c]*)*(?i)(?:\p{L}+)?(?s)",
        ),
        ("(?P<n>a)+(?i)*", &CAPTURING, "(?:(?P<n>a)+)*(?i)"),
        ("(a)*(?i)*", &NEVER_CAPTURE, "(?:(?:a)*)*(?i)"),
        ("a*(?i)*", &LATIN1, "(?-u)(?:a*)*(?i)"),
        (r"\x{E9}{2}(?i)*", &LATIN1, r"(?-u)(?:\xE9{2})*(?i)"),
        // Each operator keeps the greediness set by the `U` flag at its own
        // position.
        ("a(?U)*(?-U)*", &CAPTURING, "(?:a*?)*(?U)(?-U)"),
        (
            "a(?U)*?(?U)+(?-U)??",
            &CAPTURING,
            "(?:(?:a*)+?)??(?U)(?U)(?-U)",
        ),
        (
            "(?U)a*(?-U)*?(?U){2}",
            &CAPTURING,
            "(?U)(?:(?:a*)*){2}(?-U)(?U)",
        ),
        (
            "a*(?U)+(?U:b)*(?i)?",
            &CAPTURING,
            "(?:a*)+?(?U)(?:(?U:b)*)?(?i)",
        ),
        ("a*(?i)*", &SWAP_GREED, "(?:a*)*(?i)"),
        ("a*?(?-U)*(?U)+?", &SWAP_GREED, "(?:(?:a*?)*?)+?(?-U)(?U)"),
    ] {
        assert_eq!(
            translate(pattern, *options).as_deref(),
            Ok(expected),
            "{pattern}"
        );
    }
}

/// `regex` drops groups under `{0}`, so they move to a branch that cannot
/// match.
#[test]
fn groups_repeated_zero_times() {
    const POSIX: Options = Options {
        posix_syntax: true,
        ..CAPTURING
    };
    for (pattern, options, expected) in [
        ("(a){0}", &CAPTURING, "(?:[0&&1]()){0,1}"),
        ("(a){0,0}?b", &CAPTURING, "(?:[0&&1]()){0,1}b"),
        (
            "x(?P<n>a(b)*[)]){0}(?P<n>c)",
            &CAPTURING,
            "x(?:[0&&1](?P<n>)()){0,1}(?P<_..1.n>c)",
        ),
        // Only the outermost `{0}` counts.
        (
            "((a){0}(?:b*(?i)*(c)){0}){0}",
            &CAPTURING,
            "(?:[0&&1]()()()){0,1}",
        ),
        ("((a){0}b)", &CAPTURING, "((?:[0&&1]()){0,1}b)"),
        // Other operators on the same atom.
        ("(a)*(?i){0}", &CAPTURING, "(?:[0&&1]()){0,1}(?i)"),
        ("(a){0}(?i)*", &CAPTURING, "(?:(?:[0&&1]()){0,1})*(?i)"),
        ("(a)*{0}*", &POSIX, "(?:(?:[0&&1]()){0,1})*"),
        // Other counts, and atoms with no group.
        ("(a){0,}", &CAPTURING, "(a){0,}"),
        ("(a){0,1}", &CAPTURING, "(a){0,1}"),
        ("(a)b{0}", &CAPTURING, "(a)b{0}"),
        ("(?:a){0}(b)", &CAPTURING, "(?:a){0}(b)"),
        (r"[(]{0}\({0}", &CAPTURING, r"[\(]{0}\({0}"),
        ("(a)(?P<n>b){0}", &NEVER_CAPTURE, "(?:a)(?:b){0}"),
    ] {
        assert_eq!(
            translate(pattern, *options).as_deref(),
            Ok(expected),
            "{pattern}"
        );
    }
}

#[test]
fn long_runs_and_nested_groups() {
    for n in [1, 10_000] {
        let pattern = format!("a*{}", "(?i)*".repeat(n));
        let expected = format!(
            "{}a*{}{}",
            "(?:".repeat(n),
            ")*".repeat(n),
            "(?i)".repeat(n)
        );
        assert!(
            translate(&pattern, CAPTURING).unwrap() == expected,
            "{n} operators"
        );

        let pattern = format!("{}a{}", "(".repeat(n), ")*(?i)*".repeat(n));
        let expected = format!("{}a{}", "(?:(".repeat(n), ")*)*(?i)".repeat(n));
        assert!(
            translate(&pattern, CAPTURING).unwrap() == expected,
            "{n} groups"
        );

        let pattern = format!("{}a{}", "(".repeat(n), "){0}".repeat(n));
        let expected = format!("(?:[0&&1]{}){{0,1}}", "()".repeat(n));
        assert!(
            translate(&pattern, CAPTURING).unwrap() == expected,
            "{n} groups under {{0}}"
        );
    }
}
