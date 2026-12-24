// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! Translation of RE2 options, classes and capture groups.

use super::{Error, ErrorCode, Options, translate};

mod repeat;

/// RE2's default options.
const CAPTURING: Options = Options {
    never_capture: false,
    never_nl: false,
    literal: false,
    swap_greed: false,
    latin1: false,
    posix_syntax: false,
    perl_classes: false,
    word_boundary: false,
    one_line: false,
};

const NEVER_NL: Options = Options {
    never_nl: true,
    ..CAPTURING
};

#[test]
fn literals_beside_negated_items() {
    // With case folding, `regex` takes milliseconds for each of these classes
    // if the literals and ranges are not in brackets of their own.
    for (pattern, expected) in [
        (r"[^\W_]", "[^[^0-9A-Za-z_][_]]"),
        (r"[^_\W]", "[^[^0-9A-Za-z_][_]]"),
        (r"[d-hab\D]", "[[^0-9][d-hab]]"),
        (r"[^[:^word:]_]", "[^[:^word:][_]]"),
        (r"[a\P{Greek}]", r"[\P{Greek}[a]]"),
        (r"[a\p{^Greek}\d]", r"[\P{Greek}[0-9][a]]"),
        (r"[a\p{Any}]", "[[^0&&1][a]]"),
        // The brackets must not turn literals into a POSIX class.
        (r"[\W:digit:]", r"[[^0-9A-Za-z_][\:digit:]]"),
        // Items that are not negated need no brackets.
        (r"[a\d[:word:]\p{Greek}]", r"[[0-9][:word:]\p{Greek}a]"),
    ] {
        assert_eq!(
            translate(pattern, CAPTURING).as_deref(),
            Ok(expected),
            "{pattern}"
        );
    }
    assert_eq!(
        translate(r"[^\S]", NEVER_NL).as_deref(),
        Ok(r"[^[^\t\n\f\r ][\n]]")
    );
    // `Co` sets both edges in Latin-1 too, where the joining range is invalid.
    let latin1 = Options {
        latin1: true,
        ..CAPTURING
    };
    assert_eq!(
        translate(r"[^\p{Co}\P{Co}]", latin1).as_deref(),
        Ok(r"(?-u)[^[[0&&1]][^[0&&1]]]")
    );
}

#[test]
fn captures() {
    for (pattern, expected) in [
        ("(a)(?:b)(?P<n>c)(?<m>d)", "(a)(?:b)(?P<n>c)(?P<m>d)"),
        (
            "(?P<n>a)(?<n>b)(?P<n>c)",
            "(?P<n>a)(?P<_..1.n>b)(?P<_..2.n>c)",
        ),
        ("(?P<x>a)|(?P<x>b)", "(?P<x>a)|(?P<_..1.x>b)"),
        ("((a)(?P<x>b))*", "((a)(?P<x>b))*"),
        ("(a)*(?i)+", "(?:(a)*)+(?i)"),
        ("(?P<Ab>a)(?<n_1>b)", "(?P<Ab>a)(?P<n_1>b)"),
        // `regex` rejects a name that starts with a digit.
        ("(?P<1x>a)(?<2>b)", "(?P<_.1x>a)(?P<_.2>b)"),
        ("(?P<1x>a)(?<1x>b)", "(?P<_.1x>a)(?P<_..1.1x>b)"),
    ] {
        assert_eq!(
            translate(pattern, CAPTURING).as_deref(),
            Ok(expected),
            "{pattern}"
        );
    }
}

#[test]
fn never_nl_rewrites() {
    for (pattern, expected) in [
        (r"a\nb", "a[0&&1]b"),
        (".", "(?-s:.)"),
        (
            r"\s\S\d\D\w\W",
            r"[\t\f\r ][^\t\n\f\r ][0-9][^0-9\n][0-9A-Za-z_][^0-9A-Za-z_\n]",
        ),
        (r"\pL\P{Greek}", r"[\p{L}&&[^\n]][\P{Greek}&&[^\n]]"),
        // A newline in a class is written as itself.
        (r"[a\n]", "[a\n&&[^\\n]]"),
        ("[^a]", r"[^a\n]"),
        (r"[\s]", r"[[\t\f\r ]&&[^\n]]"),
        // A surrogate matches nothing, in a class too.
        (r"\x{D800}\p{Cs}", r"[0&&1][[0&&1]&&[^\n]]"),
        (r"[a\x{D800}\p{Cs}]", r"[[0&&1]a[0&&1]&&[^\n]]"),
        (r"[^\x{D800}]", r"[^[0&&1]\n]"),
        (r"\P{Cs}\p{Any}\p{^Any}", r"[^\n][^\n][[0&&1]&&[^\n]]"),
        (r"[a\P{Cs}]", r"[[^0&&1][a]&&[^\n]]"),
        (r"[^a\p{^Cs}]", r"[^[^0&&1][a\n]]"),
    ] {
        assert_eq!(
            translate(pattern, NEVER_NL).as_deref(),
            Ok(expected),
            "{pattern}"
        );
    }
}

#[test]
fn error_code_values() {
    // The values follow the order of `RE2::ErrorCode` in `re2/re2.h`.
    let codes = [
        ErrorCode::NoError,
        ErrorCode::ErrorInternal,
        ErrorCode::ErrorBadEscape,
        ErrorCode::ErrorBadCharClass,
        ErrorCode::ErrorBadCharRange,
        ErrorCode::ErrorMissingBracket,
        ErrorCode::ErrorMissingParen,
        ErrorCode::ErrorUnexpectedParen,
        ErrorCode::ErrorTrailingBackslash,
        ErrorCode::ErrorRepeatArgument,
        ErrorCode::ErrorRepeatSize,
        ErrorCode::ErrorRepeatOp,
        ErrorCode::ErrorBadPerlOp,
        ErrorCode::ErrorBadUTF8,
        ErrorCode::ErrorBadNamedCapture,
        ErrorCode::ErrorPatternTooLarge,
    ];
    for (value, code) in codes.into_iter().enumerate() {
        assert_eq!(code as usize, value, "{code:?}");
    }
}

#[test]
fn display() {
    for (code, arg, expected) in [
        (ErrorCode::NoError, "", "no error"),
        (ErrorCode::ErrorInternal, "", "unexpected error"),
        (
            ErrorCode::ErrorBadCharClass,
            "[a",
            "invalid character class: [a",
        ),
        (ErrorCode::ErrorTrailingBackslash, "", r"trailing \"),
        (ErrorCode::ErrorBadUTF8, "", "invalid UTF-8"),
        (
            ErrorCode::ErrorRepeatOp,
            "**",
            "bad repetition operator: **",
        ),
        (
            ErrorCode::ErrorPatternTooLarge,
            "",
            "pattern too large - compile failed",
        ),
    ] {
        let error = Error {
            code,
            arg: arg.to_string(),
        };
        assert_eq!(error.to_string(), expected, "{code:?}");
    }
}

#[test]
fn missing_posix_terminator_is_remembered_across_classes() {
    let pattern = format!("[[:digit:]][{}x][[:y]", "[:".repeat(4096));
    let mut parser = super::Translator::new(&pattern, CAPTURING);
    parser.translate().unwrap();
    assert!(parser.no_posix_end);
    let regex = regex::Regex::new(&parser.finish()).unwrap();
    assert!(regex.is_match("3:y"));
    assert!(regex.is_match("3[["));
    assert!(!regex.is_match("a:y"));
}
