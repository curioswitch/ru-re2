// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! RE2's options, alone and in the combinations that interact.

use ru_re2::__re2::{Encoding, Options};
use ru_re2::bytes::RegexBuilder;

use super::check;

type Case<'a> = (&'a str, &'a str, &'a str, &'a str);

fn check_all(options: &Options, cases: &[Case]) {
    for &(pattern, text, found, full) in cases {
        check(options, pattern, text, found, full);
    }
}

#[test]
fn case_insensitive() {
    let options = Options {
        case_sensitive: false,
        ..Options::default()
    };
    let cases = [
        ("abc", "ABC", "0-3", "0-3"),
        ("k", "\u{212A}", "0-3", "0-3"),
        ("ß", "ẞ", "0-3", "0-3"),
        ("σ+", "Σςσ", "0-6", "0-6"),
        ("[a-z]+", "HeLLo", "0-5", "0-5"),
        ("(?-i)a", "A", "-", "-"),
        ("[^a]", "A", "-", "-"),
        (r"\pL", "é", "0-2", "0-2"),
        (r"\p{Lu}", "a", "0-1", "0-1"),
        ("(?U)a+", "AAA", "0-1", "0-3"),
        ("(?m)^B$", "a\nb", "2-3", "-"),
    ];
    check_all(&options, &cases);
}

#[test]
fn dot_nl() {
    let options = Options {
        dot_nl: true,
        ..Options::default()
    };
    let cases = [
        (".", "\n", "0-1", "0-1"),
        ("(?-s).", "\n", "-", "-"),
        ("[^a]", "\n", "0-1", "0-1"),
        (".+", "a\nb", "0-3", "0-3"),
        ("(?m)^.$", "\n", "0-1", "0-1"),
        ("(?i)A.", "a\n", "0-2", "0-2"),
    ];
    check_all(&options, &cases);
}

#[test]
fn never_nl() {
    let cases = [
        ("a.b", "a\nb", "-", "-"),
        ("a\nb", "a\nb", "-", "-"),
        (r"a\nb", "a\nb", "-", "-"),
        (r"a\x0Ab", "a\nb", "-", "-"),
        ("x", "a\nx", "2-3", "-"),
        ("(?m)a$", "a\nb", "0-1", "-"),
        ("(?m)^b", "a\nb", "2-3", "-"),
        ("(?i)A[^x]B", "a\nb", "-", "-"),
    ];
    for dot_nl in [false, true] {
        let options = Options {
            never_nl: true,
            dot_nl,
            ..Options::default()
        };
        check_all(&options, &cases);
    }
}

#[test]
fn literal() {
    let literal = Options {
        literal: true,
        ..Options::default()
    };
    let cases = [
        ("a.b", "a.b", "0-3", "0-3"),
        ("a.b", "axb", "-", "-"),
        ("(a)", "(a)", "0-3", "0-3"),
        (r"\d", r"\d", "0-2", "0-2"),
        (r"\d", "1", "-", "-"),
        ("^$", "^$", "0-2", "0-2"),
        ("a|b", "b", "-", "-"),
        ("", "x", "0-0", "-"),
        (r"\", r"\", "0-1", "0-1"),
        ("[", "[", "0-1", "0-1"),
        ("(?P<n>a)", "(?P<n>a)", "0-8", "0-8"),
        ("a\0b", "a\0b", "0-3", "0-3"),
        (r"\C", r"\C", "0-2", "0-2"),
        ("é", "é", "0-2", "0-2"),
    ];
    check_all(&literal, &cases);

    let fold = Options {
        case_sensitive: false,
        ..literal
    };
    let cases = [
        ("A.B", "a.b", "0-3", "0-3"),
        ("É", "é", "0-2", "0-2"),
        ("\u{212A}", "k", "0-1", "0-1"),
    ];
    check_all(&fold, &cases);

    for options in [
        Options {
            never_nl: true,
            ..literal
        },
        Options {
            dot_nl: true,
            ..literal
        },
    ] {
        check(&options, ".", "\n", "-", "-");
        check(&options, "a.", "a.", "0-2", "0-2");
    }
}

#[test]
fn never_capture() {
    let never_capture = Options {
        never_capture: true,
        ..Options::default()
    };
    let cases = [
        ("(a)(b)", "ab", "0-2", "0-2"),
        ("(?:a)(b)", "ab", "0-2", "0-2"),
        ("((a)|b)+", "ab", "0-2", "0-2"),
        ("(a)|(b)", "b", "0-1", "0-1"),
        ("(?s)(.)(.)", "\n\n", "0-2", "0-2"),
        ("(?i)(A)(b)", "aB", "0-2", "0-2"),
        // RE2 keeps named groups.
        ("(?P<n>a)(b)", "ab", "0-2", "0-2"),
    ];
    check_all(&never_capture, &cases);

    let never_nl = Options {
        never_nl: true,
        ..never_capture
    };
    check(&never_nl, "(a)(.)", "a\n", "-", "-");

    let literal = Options {
        literal: true,
        case_sensitive: false,
        dot_nl: true,
        ..never_capture
    };
    check(&literal, "(A).", "(a).", "0-4", "0-4");
}

#[test]
fn latin1() {
    let latin1 = Options {
        encoding: Encoding::Latin1,
        ..Options::default()
    };
    check(&latin1, r"a\Cc", b"a\xFFc", "0-3", "0-3");
    check(&latin1, r"\pL+", b"a\xE9\xD7", "0-2", "-");
    check(&latin1, r"[^a]\b", b"\xFFa", "0-1", "-");

    let never_nl = Options {
        never_nl: true,
        ..latin1
    };
    check(&never_nl, r"a\Cc", "a\nc", "0-3", "0-3");

    let fold = Options {
        case_sensitive: false,
        ..latin1
    };
    check(&fold, "\u{E9}\\x{C9}", b"\xC9\xE9", "-", "-");
    check(&fold, "[^k]", "K", "-", "-");

    let error = RegexBuilder::new(r"\x{100}").latin1(true).build();
    assert_eq!(
        error.unwrap_err().to_string(),
        r"invalid escape sequence: \x{100"
    );
}
