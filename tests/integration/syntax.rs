// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! RE2 syntax as seen through the string and byte APIs.

use ru_re2::{__re2, Regex, bytes};

/// Patterns, each with texts and whether the pattern should match them.
const MATCHES: &[(&str, &[(&str, bool)])] = &[
    (r"^\d+$", &[("123", true), ("١٢٣", false)]),
    (r"^\w+$", &[("héllo", false), ("a_1", true)]),
    (r"^[^\d]$", &[("٣", true), ("3", false), ("\n", true)]),
    (r"^[a\D]$", &[("٣", true), ("a", true), ("1", false)]),
    (r"\bfoo\b", &[("üfoo", true), ("xfoo", false)]),
    (r"^\s$", &[("\u{a0}", false), ("\u{b}", false), (" ", true)]),
    ("^.$", &[("é", true), ("\n", false), ("\r", true)]),
    ("(?s)^.$", &[("\n", true)]),
    ("(?i)σ", &[("Σ", true), ("ς", true)]),
    (r"(?i)\w", &[("\u{212a}", true)]),
    (r"(?i)^\W$", &[("\u{17f}", false), ("-", true)]),
    ("(?m)^a$", &[("b\na\nc", true), ("ba", false)]),
    ("^a$", &[("a\n", false)]),
    // A hyphen after `\s`, `\w` or `\d` is a literal, not a range.
    (r"^[\s-a]$", &[("A", false), ("-", true), ("a", true)]),
    (r"^[\w-a]$", &[("`", false), ("-", true)]),
    (r"^[\d-z]$", &[("a", false), ("-", true), ("z", true)]),
    // Inside a class, `[` and the set operators `&&` and `~~` are literals.
    ("^[[a]]$", &[("a]", true), ("[]", true), ("a", false)]),
    ("^[a&&b]$", &[("&", true), ("a", true)]),
    ("^[a~~b]$", &[("~", true)]),
    ("^[[=a=]]$", &[("=]", true), ("=", false)]),
    ("^[[:al]$", &[(":", true), ("[", true)]),
    (r"\<a", &[("a", false), ("<a", true)]),
    (r"\b{start}", &[("a{start}", true), ("{start}", false)]),
    (r"^a{,3}$", &[("a{,3}", true), ("aa", false)]),
    (r"^a{01}$", &[("a{01}", true), ("a", false)]),
    (r"^\Qa.b\E+$", &[("a.bb", true), ("axb", false)]),
    (r"^\012\x41\0$", &[("\nA\0", true)]),
    (
        r"^[\n\r\t\a\f\v]+$",
        &[("\n\r\t\u{7}\u{c}\u{b}", true), ("n", false)],
    ),
    (r"^\pC$", &[("\u{7}", true), ("a", false)]),
    (r"^\PC$", &[("\u{7}", false), ("a", true)]),
    (r"^\p{^L}$", &[("1", true), ("a", false)]),
    (
        r"^[\x{D800}-\x{E000}]$",
        &[("\u{e000}", true), ("a", false)],
    ),
    (r"^[^\x{D800}]$", &[("a", true)]),
    (
        r"^[^\x{D7FF}-\x{E000}]$",
        &[("\u{d7ff}", false), ("\u{e000}", false), ("a", true)],
    ),
    (
        r"^[^\p{Co}\x{D7FF}]$",
        &[("\u{d7ff}", false), ("\u{e000}", false), ("\u{d7fe}", true)],
    ),
    (
        r"^[^\x{0}-\x{10FFFF}]$",
        &[("\u{e000}", false), ("a", false)],
    ),
    (r"\x{D800}", &[("a", false)]),
    ("(?P<n>a)(?P<n>b)", &[("ab", true)]),
    ("^a(?i)*b$", &[("aaab", true), ("aAB", false), ("B", true)]),
    ("^a+(?i)?$", &[("", true), ("aa", true)]),
    ("^(?i-i)a$", &[("A", false)]),
    ("^a(?i)b|c$", &[("C", true), ("aB", true), ("Ab", false)]),
    ("^(?:a{30}){30}$", &[("a", false)]),
];

#[test]
fn matching() {
    for &(pattern, texts) in MATCHES {
        let re = Regex::new(pattern).expect(pattern);
        let bytes = bytes::Regex::new(pattern).expect(pattern);
        for &(text, expected) in texts {
            assert_eq!(re.is_match(text), expected, "{pattern} on {text:?}");
            assert_eq!(
                bytes.is_match(text.as_bytes()),
                expected,
                "{pattern} on {text:?}"
            );
        }
    }
}

#[test]
fn unicode_classes_and_folding() {
    // Other includes unassigned characters. The Tje pair was added in Unicode 16.
    for (pattern, text) in [
        (r"\pC", "\u{378}"),
        (r"\pL", "\u{1C89}"),
        (r"(?i)\x{1C89}", "\u{1C8A}"),
    ] {
        assert!(Regex::new(pattern).unwrap().is_match(text));
        assert!(
            bytes::Regex::new(pattern)
                .unwrap()
                .is_match(text.as_bytes())
        );
    }
}

#[test]
fn any_byte_requires_latin1() {
    for pattern in [r"\C", r"a(\C)c", r"[\C]", r"[^a\C]", r"\C("] {
        for err in [
            Regex::new(pattern).unwrap_err(),
            bytes::Regex::new(pattern).unwrap_err(),
        ] {
            assert_eq!(err.to_string(), r"invalid escape sequence: \C", "{pattern}");
        }
        let literal = bytes::RegexBuilder::new(pattern)
            .literal(true)
            .build()
            .unwrap();
        assert!(literal.is_match(pattern.as_bytes()));
    }
    assert!(Regex::new(r"\Q\C\E").unwrap().is_match(r"\C"));
}

#[test]
fn repetition_count_overflow() {
    for count in [
        "1000000000",
        "1,1000000000",
        "1000000000,",
        "1000000000,1",
        "99999999999999999999",
    ] {
        let pattern = format!("a{{{count}}}?");
        let error = Regex::new(&pattern).unwrap_err();
        assert_eq!(
            error.to_string(),
            format!("invalid repetition size: {{{count}}}")
        );
    }
    // Without the closing brace the pattern remains literal.
    assert!(Regex::new("a{1000000000").unwrap().is_match("a{1000000000"));
}

/// Patterns RE2 rejects, with RE2's `error_code()` and `error()`.
const ERRORS: &[(&str, i32, &str)] = &[
    ("a**", 11, "bad repetition operator: **"),
    ("a{2}{3}", 11, "bad repetition operator: {2}{3}"),
    ("a*?+", 11, "bad repetition operator: *?+"),
    ("*", 9, "no argument for repetition operator: *"),
    ("a|(?i)+", 9, "no argument for repetition operator: +"),
    ("a{1001}", 10, "invalid repetition size: {1001}"),
    ("a{2,1}", 10, "invalid repetition size: {2,1}"),
    ("(a{100}){100}", 10, "invalid repetition size: {100}"),
    (
        "((a{1000}){0}){1000}",
        10,
        "invalid repetition size: {1000}",
    ),
    ("(?x)a", 12, "invalid perl operator: (?x"),
    ("(?i-)", 12, "invalid perl operator: (?i-)"),
    ("(?=a)", 12, "invalid perl operator: (?="),
    ("(?<!a)", 12, "invalid perl operator: (?<!"),
    ("(?i", 12, "invalid perl operator: (?i"),
    ("(?P<a.b>x)", 14, "invalid named capture group: (?P<a.b>"),
    ("(?P<n", 14, "invalid named capture group: (?P<n"),
    (r"\u0041", 2, r"invalid escape sequence: \u"),
    (r"\u000a", 2, r"invalid escape sequence: \u"),
    (r"\1", 2, r"invalid escape sequence: \1"),
    (r"\8", 2, r"invalid escape sequence: \8"),
    (r"\x4", 2, r"invalid escape sequence: \x4"),
    (r"\x{110000}", 2, r"invalid escape sequence: \x{110000"),
    (r"\x", 2, r"invalid escape sequence: \x"),
    (r"\x{}", 2, r"invalid escape sequence: \x{}"),
    (r"\xzz", 2, r"invalid escape sequence: \xzz"),
    (r"\é", 2, r"invalid escape sequence: \é"),
    (r"[\b]", 2, r"invalid escape sequence: \b"),
    (r"[+-\d]", 2, r"invalid escape sequence: \d"),
    (r"[\C]", 2, r"invalid escape sequence: \C"),
    (r"\x{", 13, "invalid UTF-8"),
    ("a\\", 8, r"trailing \"),
    (r"\pz", 4, r"invalid character class range: \pz"),
    (r"\p{greek}", 4, r"invalid character class range: \p{greek}"),
    (r"\p{L", 4, r"invalid character class range: \p{L"),
    ("[[:foo:]]", 4, "invalid character class range: [:foo:]"),
    (
        r"[\P{Cs}\p{Foo}]",
        4,
        r"invalid character class range: \p{Foo}",
    ),
    ("[z-a]", 4, "invalid character class range: z-a"),
    ("[a", 5, "missing ]: [a"),
    ("[]", 5, "missing ]: []"),
    ("(a", 6, "missing ): (a"),
    ("a)", 7, "unexpected ): a)"),
];

#[test]
fn syntax_errors() {
    for &(pattern, code, message) in ERRORS {
        let err = Regex::new(pattern).unwrap_err();
        assert_eq!(err.to_string(), message, "{pattern}");
        for never_nl in [false, true] {
            let options = __re2::Options {
                never_nl,
                ..Default::default()
            };
            let error = __re2::compile(pattern.as_bytes(), &options).unwrap_err();
            assert_eq!(error.code() as i32, code, "{pattern}");
            assert_eq!(error.message(), message.as_bytes(), "{pattern}");
        }
    }
}

#[test]
fn capture_names_are_ascii_word_characters() {
    for name in [
        "", "a.b", "é", "é1", "‿", "a\u{301}", "\u{1C89}", "a b", "-",
    ] {
        for prefix in ["(?P<", "(?<"] {
            let pattern = format!("{prefix}{name}>a)");
            for never_capture in [false, true] {
                let err = ru_re2::RegexBuilder::new(&pattern)
                    .never_capture(never_capture)
                    .build()
                    .unwrap_err();
                assert_eq!(
                    err.to_string(),
                    format!("invalid named capture group: {prefix}{name}>")
                );
            }
        }
    }
    let re = Regex::new("(?P<a_1>x)(?<Z9_>y)").unwrap();
    assert_eq!(
        re.capture_names().collect::<Vec<_>>(),
        [None, Some("a_1"), Some("Z9_")]
    );
}

#[test]
fn first_syntax_error() {
    for (pattern, message) in [
        (r"a**\C", "bad repetition operator: **"),
        ("(?P<é>a)(", "invalid named capture group: (?P<é>"),
        ("(?P<é", "invalid named capture group: (?P<é"),
        ("a{1000000000}(", "invalid repetition size: {1000000000}"),
        ("a*{1000000000}", "invalid repetition size: {1000000000}"),
        ("{1000000000}", "invalid repetition size: {1000000000}"),
        ("(?!a)", "invalid perl operator: (?!"),
    ] {
        assert_eq!(
            Regex::new(pattern).unwrap_err().to_string(),
            message,
            "{pattern}"
        );
    }
}

#[test]
fn literal_braces() {
    for pattern in ["a{01000000000}", "a{1000000000,x}"] {
        assert!(Regex::new(pattern).unwrap().is_match(pattern));
    }
}
