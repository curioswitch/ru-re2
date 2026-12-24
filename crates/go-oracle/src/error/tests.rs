// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! Go's errors written as RE2's: the mapping of codes, and the message
//! formed from Go's code and blamed text.

use std::collections::HashSet;

use super::ALL;
use crate::{GoErrorCode, Regex, Rejection};

/// Every code: its text in Go and RE2's value.
#[test]
fn codes() {
    for (code, go, re2_code) in [
        (
            GoErrorCode::InternalError,
            "regexp/syntax: internal error",
            1,
        ),
        (GoErrorCode::InvalidCharClass, "invalid character class", 3),
        (
            GoErrorCode::InvalidCharRange,
            "invalid character class range",
            4,
        ),
        (GoErrorCode::InvalidEscape, "invalid escape sequence", 2),
        (
            GoErrorCode::InvalidNamedCapture,
            "invalid named capture",
            14,
        ),
        (
            GoErrorCode::InvalidPerlOp,
            "invalid or unsupported Perl syntax",
            12,
        ),
        (
            GoErrorCode::InvalidRepeatOp,
            "invalid nested repetition operator",
            11,
        ),
        (GoErrorCode::InvalidRepeatSize, "invalid repeat count", 10),
        (GoErrorCode::InvalidUtf8, "invalid UTF-8", 13),
        (GoErrorCode::MissingBracket, "missing closing ]", 5),
        (GoErrorCode::MissingParen, "missing closing )", 6),
        (
            GoErrorCode::MissingRepeatArgument,
            "missing argument to repetition operator",
            9,
        ),
        (
            GoErrorCode::TrailingBackslash,
            "trailing backslash at end of expression",
            8,
        ),
        (GoErrorCode::UnexpectedParen, "unexpected )", 7),
        (GoErrorCode::NestingDepth, "expression nests too deeply", 15),
        (GoErrorCode::Large, "expression too large", 15),
    ] {
        assert_eq!(GoErrorCode::from_go(go), Some(code), "{go}");
        assert_eq!(code.go_text(), go);
        assert_eq!(code.re2_code(), re2_code, "{go}");
    }
    assert_eq!(GoErrorCode::from_go("no such code"), None);
}

/// `ALL` lists every variant once, in declaration order, and `from_go`
/// finds each by its text, which no two share.
#[test]
fn all_codes() {
    assert_eq!(ALL.last(), Some(&GoErrorCode::Large));
    for (index, code) in ALL.into_iter().enumerate() {
        assert_eq!(code as usize, index, "{code:?}");
        assert_eq!(GoErrorCode::from_go(code.go_text()), Some(code));
    }
    let texts: HashSet<_> = ALL.into_iter().map(GoErrorCode::go_text).collect();
    assert_eq!(texts.len(), ALL.len());
}

fn rejection(pattern: &str) -> Rejection {
    Regex::new(pattern).expect_err(pattern)
}

/// Go reports the first error it encounters.
#[test]
fn first_error() {
    for (pattern, message) in [
        ("a{2000}?", "invalid repetition size: {2000}"),
        ("a*{2000}", "invalid repetition size: {2000}"),
        (r"\C(", r"invalid escape sequence: \C"),
    ] {
        assert_eq!(rejection(pattern).re2_message(), message, "{pattern}");
    }
}

/// What RE2 accepts and Go rejects: the message is the one ru-re2 gives.
#[test]
fn rejected_by_go_alone() {
    for (pattern, code, message) in [
        (
            r"a\C",
            GoErrorCode::InvalidEscape,
            r"invalid escape sequence: \C",
        ),
        (
            "(?P<é>a)",
            GoErrorCode::InvalidNamedCapture,
            "invalid named capture group: (?P<é>",
        ),
        (
            "(?<é>a)",
            GoErrorCode::InvalidNamedCapture,
            "invalid named capture group: (?<é>",
        ),
        (
            "a{1000000000}",
            GoErrorCode::InvalidRepeatSize,
            "invalid repetition size: {1000000000}",
        ),
        (
            "a{1000000000}?",
            GoErrorCode::InvalidRepeatSize,
            "invalid repetition size: {1000000000}",
        ),
        (
            "a*{1,1000000000}",
            GoErrorCode::InvalidRepeatSize,
            "invalid repetition size: {1,1000000000}",
        ),
    ] {
        let go = rejection(pattern);
        assert_eq!(go.code, code, "{pattern}");
        assert_eq!(go.re2_message(), message, "{pattern}");
    }
}

/// Go's limits: RE2's "pattern too large", without Go's argument, the
/// whole pattern.
#[test]
fn limits_are_too_large() {
    let nested = format!("{}a{}", "(".repeat(1001), ")".repeat(1001));
    let large = "(?:x{1000})".repeat(4000);
    for (pattern, code) in [
        (nested, GoErrorCode::NestingDepth),
        (large, GoErrorCode::Large),
    ] {
        let go = rejection(&pattern);
        assert_eq!(go.code, code);
        assert_eq!(go.expr, pattern);
        assert_eq!(go.re2_message(), "pattern too large - compile failed");
    }
}

/// Diagnostics must exclude any flags added by the wrapper.
#[test]
fn blames_the_pattern_as_given() {
    let options = crate::Options {
        case_insensitive: true,
        dot_nl: true,
        ..crate::Options::default()
    };
    let go = Regex::with_options(b"(a", &options).expect_err("unclosed");
    assert_eq!(go.re2_message(), "missing ): (a");
    let go = Regex::with_options(b"a)", &options).expect_err("unopened");
    assert_eq!(go.re2_message(), "unexpected ): a)");
    let literal = crate::Options {
        literal: true,
        ..crate::Options::default()
    };
    assert!(Regex::with_options(br"(\C", &literal).is_ok());
}
