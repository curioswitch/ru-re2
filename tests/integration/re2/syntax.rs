// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

// Includes work from:
//
// Copyright 2006 The RE2 Authors.  All Rights Reserved.
// Use of this source code is governed by a BSD-style
// license that can be found in the LICENSE file.

//! How patterns match, for each kind of syntax: where the ranges of a class
//! end, the text of a literal and the structure of anything else. Many of the
//! patterns come from RE2's `re2/testing/parse_test.cc`, which compares parse
//! trees that ru-re2 does not have. `parse_test.rs` is the port of that file.

use ru_re2::__re2::{self, Encoding, ErrorCode, Options};
use ru_re2::{Regex, escape};

use super::{check, pair};

/// The largest code point.
const MAX: u32 = 0x10_FFFF;

/// The ASCII letters and what folds to them.
const UPPER_LOWER: &[(u32, u32)] = &[(0x41, 0x5A), (0x61, 0x7A), (0x17F, 0x17F), (0x212A, 0x212A)];

/// Classes and the code points RE2 parses them to.
const CLASSES: &[(&str, &[(u32, u32)])] = &[
    ("a|b", &[(0x61, 0x62)]),
    ("[ace]", &[(0x61, 0x61), (0x63, 0x63), (0x65, 0x65)]),
    ("[abc]", &[(0x61, 0x63)]),
    ("[a-z]", &[(0x61, 0x7A)]),
    ("[[:lower:]]", &[(0x61, 0x7A)]),
    ("[^[:lower:]]", &[(0x0, 0x60), (0x7B, MAX)]),
    ("[[:^lower:]]", &[(0x0, 0x60), (0x7B, MAX)]),
    ("(?i)[[:lower:]]", UPPER_LOWER),
    ("(?i)[a-z]", UPPER_LOWER),
    (
        "(?i)[^[:lower:]]",
        &[
            (0x0, 0x40),
            (0x5B, 0x60),
            (0x7B, 0x17E),
            (0x180, 0x2129),
            (0x212B, MAX),
        ],
    ),
    (
        "(?i)[[:^lower:]]",
        &[
            (0x0, 0x40),
            (0x5B, 0x60),
            (0x7B, 0x17E),
            (0x180, 0x2129),
            (0x212B, MAX),
        ],
    ),
    (r"\d", &[(0x30, 0x39)]),
    (r"\D", &[(0x0, 0x2F), (0x3A, MAX)]),
    (r"\s", &[(0x9, 0xA), (0xC, 0xD), (0x20, 0x20)]),
    (r"\S", &[(0x0, 0x8), (0xB, 0xB), (0xE, 0x1F), (0x21, MAX)]),
    (
        r"\w",
        &[(0x30, 0x39), (0x41, 0x5A), (0x5F, 0x5F), (0x61, 0x7A)],
    ),
    (
        r"\W",
        &[
            (0x0, 0x2F),
            (0x3A, 0x40),
            (0x5B, 0x5E),
            (0x60, 0x60),
            (0x7B, MAX),
        ],
    ),
    (
        r"(?i)\w",
        &[
            (0x30, 0x39),
            (0x41, 0x5A),
            (0x5F, 0x5F),
            (0x61, 0x7A),
            (0x17F, 0x17F),
            (0x212A, 0x212A),
        ],
    ),
    (
        r"(?i)\W",
        &[
            (0x0, 0x2F),
            (0x3A, 0x40),
            (0x5B, 0x5E),
            (0x60, 0x60),
            (0x7B, 0x17E),
            (0x180, 0x2129),
            (0x212B, MAX),
        ],
    ),
    (r"[^\\]", &[(0x0, 0x5B), (0x5D, MAX)]),
    (r"\p{Braille}", &[(0x2800, 0x28FF)]),
    (r"\P{Braille}", &[(0x0, 0x27FF), (0x2900, MAX)]),
    (r"\p{^Braille}", &[(0x0, 0x27FF), (0x2900, MAX)]),
    (r"\P{^Braille}", &[(0x2800, 0x28FF)]),
    ("[a-b-c]", &[(0x2D, 0x2D), (0x61, 0x63)]),
    ("[a-zABC]", &[(0x41, 0x43), (0x61, 0x7A)]),
    ("[^a]", &[(0x0, 0x60), (0x62, MAX)]),
    ("[α-ε☺]", &[(0x3B1, 0x3B5), (0x263A, 0x263A)]),
    ("(?:a|b)|(?:c|d)", &[(0x61, 0x64)]),
    ("a|c", &[(0x61, 0x61), (0x63, 0x63)]),
    ("a|[cd]", &[(0x61, 0x61), (0x63, 0x64)]),
    ("[ab]|c", &[(0x61, 0x63)]),
    ("[ab]|[cd]", &[(0x61, 0x64)]),
    (r"[\s\S]", &[(0x0, MAX)]),
    (r"[a\n]", &[(0xA, 0xA), (0x61, 0x61)]),
    (".", &[(0x0, 0x9), (0xB, MAX)]),
];

/// Classes that RE2 parses under `never_nl`, which removes the newline.
const NEVER_NL_CLASSES: &[(&str, &[(u32, u32)])] = &[
    ("[^ ]", &[(0x0, 0x9), (0xB, 0x1F), (0x21, MAX)]),
    (
        "[^ \x0c]",
        &[(0x0, 0x9), (0xB, 0xB), (0xD, 0x1F), (0x21, MAX)],
    ),
    (
        "[^ \r]",
        &[(0x0, 0x9), (0xB, 0xC), (0xE, 0x1F), (0x21, MAX)],
    ),
    ("[^ \x0b]", &[(0x0, 0x9), (0xC, 0x1F), (0x21, MAX)]),
    ("[^ \t]", &[(0x0, 0x8), (0xB, 0x1F), (0x21, MAX)]),
    ("[^ \r\x0c\x0b]", &[(0x0, 0x9), (0xE, 0x1F), (0x21, MAX)]),
    ("[^ \r\x0c\t\x0b]", &[(0x0, 0x8), (0xE, 0x1F), (0x21, MAX)]),
    (
        "[^ \r\n\x0c\t\x0b]",
        &[(0x0, 0x8), (0xE, 0x1F), (0x21, MAX)],
    ),
    (
        "[^ \r\n\x0c\t]",
        &[(0x0, 0x8), (0xB, 0xB), (0xE, 0x1F), (0x21, MAX)],
    ),
    (
        "[^\t-\n\x0c-\r ]",
        &[(0x0, 0x8), (0xB, 0xB), (0xE, 0x1F), (0x21, MAX)],
    ),
    (r"\S", &[(0x0, 0x8), (0xB, 0xB), (0xE, 0x1F), (0x21, MAX)]),
];

/// Patterns that RE2 parses to a literal string.
const LITERALS: &[(&str, &str)] = &[
    ("a", "a"),
    ("ab", "ab"),
    ("abc", "abc"),
    (r"\|", "|"),
    (r"\(", "("),
    (r"\)", ")"),
    (r"\*", "*"),
    (r"\+", "+"),
    (r"\?", "?"),
    ("{", "{"),
    ("}", "}"),
    (r"\.", "."),
    (r"\^", "^"),
    (r"\$", "$"),
    (r"\\", r"\"),
    ("[a]", "a"),
    (r"\-", "-"),
    ("-", "-"),
    (r"\_", "_"),
    ("a{,2}", "a{,2}"),
    (r"\.\^\$\\", r".^$\"),
    ("(?:a)", "a"),
    ("(?:ab)(?:cd)", "abcd"),
    (r"\Q+|*?{[\E", "+|*?{["),
    (r"\Q\\E", r"\"),
    (r"\Q\\\E", r"\\"),
    ("abcde", "abcde"),
    ("\n", "\n"),
    // Valid in Perl, but not in POSIX.
    (r"\Qabc\E", "abc"),
    (r"\Q*+?{[\E", "*+?{["),
    (r"\Q\\\\E", r"\\\"),
    (r"\Q\\\\\E", r"\\\\"),
];

/// Every range has the code points at its ends and not those next to it.
fn check_class(options: &Options, pattern: &str, ranges: &[(u32, u32)]) {
    let re = pair(pattern, options);
    let mut edges = Vec::new();
    for &(start, end) in ranges {
        edges.extend([(start, true), (end, true), (end + 1, false)]);
        edges.extend(start.checked_sub(1).map(|before| (before, false)));
    }
    for (c, expected) in edges {
        let Some(c) = char::from_u32(c) else { continue };
        let text = c.to_string();
        assert_eq!(
            re.find(text.as_bytes()).map(|m| m.range()),
            expected.then_some(0..text.len()),
            "{pattern:?} on {c:?} with {options:?}"
        );
    }
}

#[test]
fn classes() {
    for &(pattern, ranges) in CLASSES {
        check_class(&Options::default(), pattern, ranges);
    }
    let fold = Options {
        case_sensitive: false,
        ..Options::default()
    };
    for pattern in ["[[:upper:]]", "[[:lower:]]"] {
        check_class(&fold, pattern, UPPER_LOWER);
    }
    let dot_nl = Options {
        dot_nl: true,
        ..Options::default()
    };
    for pattern in [".", "a|.", "[ab]|.", ".|c", ".|[cd]", ".|."] {
        check_class(&dot_nl, pattern, &[(0, MAX)]);
    }
}

#[test]
fn never_nl_classes() {
    for case_sensitive in [true, false] {
        let options = Options {
            never_nl: true,
            case_sensitive,
            ..Options::default()
        };
        for &(pattern, ranges) in NEVER_NL_CLASSES {
            check_class(&options, pattern, ranges);
        }
        if case_sensitive {
            let ranges = [(0x0, 0x9), (0xB, 0x60), (0x62, MAX)];
            check_class(&options, "[^a]", &ranges);
        }
    }
}

#[test]
fn literals() {
    for &(pattern, text) in LITERALS {
        let full = format!("0-{}", text.len());
        check(&Options::default(), pattern, text, &full, &full);
    }
    let literal = Options {
        literal: true,
        ..Options::default()
    };
    let text = r"(|)^$.[*+?]{5,10},\";
    check(&literal, text, text, "0-19", "0-19");
}

#[test]
fn fold_case() {
    let fold = Options {
        case_sensitive: false,
        ..Options::default()
    };
    for (pattern, text, found) in [
        ("AbCdE", "aBcDe", "0-5"),
        ("[Aa]", "A", "0-1"),
        ("a", "A", "0-1"),
        ("A[F-g]", "aZ", "0-2"),
        ("A[F-g]", "a_", "0-2"),
        ("A[F-g]", "a\u{212A}", "0-4"),
        ("A[F-g]", "a\u{17F}", "0-3"),
        ("A[F-g]", "a0", "-"),
    ] {
        check(&fold, pattern, text, found, found);
    }
}

#[test]
fn structure() {
    let dot_nl = Options {
        dot_nl: true,
        ..Options::default()
    };
    for (pattern, text, found, full) in [
        ("a.b", "a\nb", "0-3", "0-3"),
        ("a.b.c", "a\nb\nc", "0-5", "0-5"),
        ("a|^", "b", "0-0", "-"),
        ("(a)", "a", "0-1 0-1", "0-1 0-1"),
        ("(a)|b", "b", "0-1 -", "0-1 -"),
        ("a*", "aa", "0-2", "0-2"),
        ("a+", "aa", "0-2", "0-2"),
        ("a?", "aa", "0-1", "-"),
        ("a{2}", "aaa", "0-2", "-"),
        ("a{2,3}", "aaaa", "0-3", "-"),
        ("a{2,}", "aaaa", "0-4", "0-4"),
        ("a*?", "aa", "0-0", "0-2"),
        ("a+?", "aa", "0-1", "0-2"),
        ("a??", "aa", "0-0", "-"),
        ("a{2}?", "aaa", "0-2", "-"),
        ("a{2,3}?", "aaaa", "0-2", "-"),
        ("a{2,}?", "aaaa", "0-2", "0-4"),
        ("", "x", "0-0", "-"),
        ("|", "x", "0-0", "-"),
        ("|x|", "x", "0-0", "0-1"),
        ("^", "x", "0-0", "-"),
        ("$", "x", "1-1", "-"),
        ("a*{", "aa{", "0-3", "0-3"),
        ("(?:ab)*", "ababa", "0-4", "-"),
        ("(ab)*", "abab", "0-4 2-4", "0-4 2-4"),
        ("ab|cd", "cd", "0-2", "0-2"),
        ("a(b|c)d", "acd", "0-3 1-2", "0-3 1-2"),
        (
            "(((((llx((-3)|(4)))(;(llx((-3)|(4))))*))))",
            "llx-3;llx4",
            "0-10 0-10 0-10 0-10 0-10 0-5 3-5 3-5 - 5-10 6-10 9-10 - 9-10",
            "0-10 0-10 0-10 0-10 0-10 0-5 3-5 3-5 - 5-10 6-10 9-10 - 9-10",
        ),
        ("(?:(?:a)*)*", "aa", "0-2", "0-2"),
        ("(?:(?:a)+)+", "aa", "0-2", "0-2"),
        ("(?:(?:a)?)?", "aa", "0-1", "-"),
        ("(?:(?:a)*)+", "aa", "0-2", "0-2"),
        ("(?:(?:a)*)?", "aa", "0-2", "0-2"),
        ("(?:(?:a)+)*", "aa", "0-2", "0-2"),
        ("(?:(?:a)+)?", "aa", "0-2", "0-2"),
        ("(?:(?:a)?)*", "aa", "0-2", "0-2"),
        ("(?:(?:a)?)+", "aa", "0-2", "0-2"),
        (r"\Q+\E+", "++", "0-2", "0-2"),
        (r"\Qa\E*", "aa", "0-2", "0-2"),
        (r"\Qab\E*", "abb", "0-3", "0-3"),
        (r"\Qabc\E*", "abcc", "0-4", "0-4"),
        ("(?m)^a", "b\na", "2-3", "-"),
        ("(?m)a$", "a\nb", "0-1", "-"),
        ("(?-m)^a", "b\na", "-", "-"),
        ("(?-m)a$", "a\nb", "-", "-"),
        (r"(?m)\Aa", "b\na", "-", "-"),
        (r"(?m)a\z", "a\nb", "-", "-"),
        (r"(?-m)\Aa", "b\na", "-", "-"),
        (r"(?-m)a\z", "a\nb", "-", "-"),
        ("[Aa][Bb]cd", "aBcd", "0-4", "0-4"),
        ("[Aa][Bb]cd", "aBcD", "-", "-"),
    ] {
        check(&dot_nl, pattern, text, found, full);
    }
}

/// RE2 factors common prefixes out of alternations, which must not change
/// which alternative matches.
#[test]
fn prefixes() {
    for (pattern, text, found, full) in [
        ("abc|abd", "abd", "0-3", "0-3"),
        ("a(?:b)c|abd", "abd", "0-3", "0-3"),
        ("abc|abd|aef|bcx|bcy", "aef", "0-3", "0-3"),
        ("abc|abd|aef|bcx|bcy", "bcy", "0-3", "0-3"),
        ("abc|x|abd", "abd", "0-3", "0-3"),
        ("(?i)abc|ABD", "aBd", "0-3", "0-3"),
        ("[ab]c|[ab]d", "bd", "0-2", "0-2"),
        (".c|.d", "xd", "0-2", "0-2"),
        ("x{2}|x{2}[0-9]", "xx1", "0-2", "0-3"),
        ("x{2}y|x{2}[0-9]y", "xx1y", "0-4", "0-4"),
        ("n|r|rs", "rs", "0-1", "0-2"),
        ("n|rs|r", "rs", "0-2", "0-2"),
        ("r|rs|n", "rs", "0-1", "0-2"),
        ("rs|r|n", "rs", "0-2", "0-2"),
        ("^/a/bc|^/a/de", "/a/de", "0-5", "0-5"),
        (
            "a|aa|aaa|aaaa|aaaaa|aaaaaa|aaaaaaa|aaaaaaaa|aaaaaaaaa|aaaaaaaaaa",
            "aaaaaaaaaa",
            "0-1",
            "0-10",
        ),
        (
            "a|aardvark|aardvarks|abaci|aback|abacus|abacuses|abaft|abalone|abalones",
            "abacuses",
            "0-1",
            "0-8",
        ),
        ("0A|0[aA]", "0a", "0-2", "0-2"),
        ("0a|0[aA]", "0A", "0-2", "0-2"),
        ("0[aA]|0A", "0a", "0-2", "0-2"),
        ("0[aA]|0a", "0A", "0-2", "0-2"),
    ] {
        check(&Options::default(), pattern, text, found, full);
    }
}

#[test]
fn latin1_prefixes() {
    for (pattern, upper, other) in [
        ("\u{A5}d\u{D1}", &b"\xA5D\xD1"[..], &b"\xA5d\xF1"[..]),
        ("\u{A5}\u{D1}d", b"\xA5\xD1D", b"\xA5\xF1d"),
        ("\u{A5}d[\u{D1}\u{D2}]", b"\xA5D\xD1", b"\xA5d\xF1"),
        ("\u{A5}[\u{D1}\u{D2}]d", b"\xA5\xD1D", b"\xA5\xF1d"),
        ("\u{A5}d|\u{A5}\u{D1}", b"\xA5D", b"\xA5\xF1"),
        ("\u{A5}\u{D1}|\u{A5}d", b"\xA5D", b"\xA5\xF1"),
        ("\u{A5}d|\u{A5}[\u{D1}\u{D2}]", b"\xA5D", b"\xA5\xF1"),
        ("\u{A5}[\u{D1}\u{D2}]|\u{A5}d", b"\xA5D", b"\xA5\xF1"),
    ] {
        for case_sensitive in [true, false] {
            let options = Options {
                encoding: Encoding::Latin1,
                case_sensitive,
                ..Options::default()
            };
            let full = format!("0-{}", upper.len());
            check(&options, pattern, upper.to_ascii_lowercase(), &full, &full);
            let expected = if case_sensitive { "-" } else { &full };
            check(&options, pattern, upper, expected, expected);
            // Only ASCII has cases in Latin-1.
            check(&options, pattern, other, "-", "-");
        }
    }
}

/// Nested repetitions are allowed up to a total of 1000.
#[test]
fn nested_repetitions() {
    for (pattern, groups, len) in [
        ("((((((((((x{2}){2}){2}){2}){2}){2}){2}){2}){2}))", 10, 512),
        (
            "((((((((((x{1}){2}){2}){2}){2}){2}){2}){2}){2}){2})",
            10,
            512,
        ),
        ("((((((((((x{0}){2}){2}){2}){2}){2}){2}){2}){2}){2})", 10, 0),
        ("((((((x{2}){2}){2}){5}){5}){5})", 6, 1000),
    ] {
        let re = Regex::new(pattern).unwrap();
        assert_eq!(re.captures_len(), groups + 1, "{pattern}");
        let text = "x".repeat(len + 1);
        assert_eq!(re.find(&text).unwrap().range(), 0..len, "{pattern}");
        assert_eq!(re.is_match(&text[..len.saturating_sub(1)]), len == 0);
    }
}

#[test]
fn named_groups() {
    for pattern in ["(?P<name>a)", "(?<name>a)"] {
        let re = Regex::new(pattern).unwrap();
        assert_eq!(
            re.captures("a").unwrap().name("name").unwrap().range(),
            0..1
        );
    }
}

#[test]
fn quoted_ascii() {
    for c in 0..128 {
        let c = char::from(c);
        let expected = match c {
            '\0' => r"\x00".to_owned(),
            'A'..='Z' | 'a'..='z' | '0'..='9' | '_' => c.to_string(),
            _ => format!(r"\{c}"),
        };
        assert_eq!(escape(&c.to_string()), expected);
        check(&Options::default(), &expected, c.to_string(), "0-1", "0-1");
    }
}

#[test]
fn error_messages() {
    for (pattern, message) in [
        ("(", "missing ): ("),
        (")", "unexpected ): )"),
        ("(a", "missing ): (a"),
        ("(a|b|", "missing ): (a|b|"),
        ("(a|b", "missing ): (a|b"),
        ("[a-z", "missing ]: [a-z"),
        ("([a-z)", "missing ]: [a-z)"),
        ("x{1001}", "invalid repetition size: {1001}"),
        ("(?P<name>a", "missing ): (?P<name>a"),
        ("(?P<name>", "missing ): (?P<name>"),
        ("(?P<name", "invalid named capture group: (?P<name"),
        ("(?P<x y>a)", "invalid named capture group: (?P<x y>"),
        ("(?P<>a)", "invalid named capture group: (?P<>"),
        ("(?<name>a", "missing ): (?<name>a"),
        ("(?<name>", "missing ): (?<name>"),
        ("(?<name", "invalid named capture group: (?<name"),
        ("(?<x y>a)", "invalid named capture group: (?<x y>"),
        ("(?<>a)", "invalid named capture group: (?<>"),
        ("[a-Z]", "invalid character class range: a-Z"),
        ("(?i)[a-Z]", "invalid character class range: a-Z"),
        ("a{100000}", "invalid repetition size: {100000}"),
        ("a{100000,}", "invalid repetition size: {100000,}"),
        (
            "((((((((((x{2}){2}){2}){2}){2}){2}){2}){2}){2}){2})",
            "invalid repetition size: {2}",
        ),
        ("(((x{7}){11}){13})", "invalid repetition size: {13}"),
        (r"\Q\E*", "no argument for repetition operator: *"),
        ("a++", "bad repetition operator: ++"),
        ("a**", "bad repetition operator: **"),
        ("a?*", "bad repetition operator: ?*"),
        ("a+*", "bad repetition operator: +*"),
        ("a{1}*", "bad repetition operator: {1}*"),
        ("test(?P<name", "invalid named capture group: (?P<name"),
        (
            "test(?P<space bar>z)",
            "invalid named capture group: (?P<space bar>",
        ),
        ("test(?<name", "invalid named capture group: (?<name"),
        (
            "test(?<space bar>z)",
            "invalid named capture group: (?<space bar>",
        ),
        ("(?=foo).*", "invalid perl operator: (?="),
        ("(?!foo).*", "invalid perl operator: (?!"),
        ("(?<=foo).*", "invalid perl operator: (?<="),
        ("(?<!foo).*", "invalid perl operator: (?<!"),
        // Valid in RE2, but not in ru-re2 (DIFFERENCES.md).
        (r"\C", r"invalid escape sequence: \C"),
        (r"\Cc|\Cd", r"invalid escape sequence: \C"),
        ("(?P<中文>a)", "invalid named capture group: (?P<中文>"),
        ("(?<中文>a)", "invalid named capture group: (?<中文>"),
    ] {
        assert_eq!(Regex::new(pattern).unwrap_err().to_string(), message);
        let error = __re2::compile(pattern.as_bytes(), &Options::default()).unwrap_err();
        assert_eq!(error.message(), message.as_bytes());
    }
}

/// Only the bindings can be given these patterns. `QuoteMeta` leaves bytes
/// outside ASCII alone, so a quoted pattern can be one of them.
#[test]
fn malformed_utf8() {
    for pattern in [
        &b"\x80"[..],
        b"\xFF",
        b"[\xFF]",
        b"[\\\xFF]",
        b"\\\xFF",
        b"\xC3",
        b"\xE2\x82",
        b"\xF0\x9F\x92",
        // RE2 accepts a surrogate.
        b"\xED\xA0\x80",
        b"a\\ \xFF",
    ] {
        let error = __re2::compile(pattern, &Options::default()).unwrap_err();
        assert_eq!(error.code(), ErrorCode::ErrorBadUTF8, "{pattern:X?}");
        assert_eq!(error.message(), b"invalid UTF-8");
    }
}
