// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! RE2's `posix_syntax`, `longest_match` and the options that depend on them.
//! `longest.rs` tests the Rust types for `longest_match`. `fuzz/tests/posix.rs`
//! compares all of them with RE2 on generated patterns.

use std::ops::Range;

use ru_re2::__re2::{self, Anchor, Encoding, Options, SlotBuf};
use ru_re2::{RegexBuilder, RegexSetBuilder, bytes};

use super::{check, format};

fn posix() -> Options {
    Options {
        posix_syntax: true,
        ..Options::default()
    }
}

fn longest() -> Options {
    Options {
        longest_match: true,
        ..Options::default()
    }
}

/// Returns the match and its groups in the format of the other RE2 tests.
fn search(
    options: &Options,
    pattern: &[u8],
    text: &[u8],
    range: Range<usize>,
    anchor: Anchor,
) -> String {
    let engine = __re2::compile(pattern, options).unwrap();
    let mut slots = SlotBuf::new(2 * engine.group_count());
    let matched = engine.search_slot_buf(text, range.clone(), anchor, &mut slots);
    assert_eq!(engine.is_match(text, range, anchor), matched);
    format(
        matched.then(|| {
            (0..engine.group_count()).map(|i| Some(slots.get(2 * i)?..slots.get(2 * i + 1)?))
        }),
    )
}

fn find(options: &Options, pattern: &str, text: &str) -> String {
    let (pattern, text) = (pattern.as_bytes(), text.as_bytes());
    search(options, pattern, text, 0..text.len(), Anchor::Unanchored)
}

fn error(options: &Options, pattern: &str) -> String {
    let error = __re2::compile(pattern.as_bytes(), options).unwrap_err();
    String::from_utf8(error.message().to_vec()).unwrap()
}

#[test]
fn perl_syntax_is_rejected() {
    for (pattern, message) in [
        ("[a-b-c]", "invalid character class range: -c"),
        (r"\Qabc\E", r"invalid escape sequence: \Q"),
        ("(?:a)", "no argument for repetition operator: ?"),
        ("(?P<name>a)", "no argument for repetition operator: ?"),
        ("(?<name>a)", "no argument for repetition operator: ?"),
        ("(?i)a", "no argument for repetition operator: ?"),
        (r"\A", r"invalid escape sequence: \A"),
        (r"\z", r"invalid escape sequence: \z"),
        (r"\C", r"invalid escape sequence: \C"),
        (r"\pL", r"invalid escape sequence: \p"),
        (r"[\PL]", r"invalid escape sequence: \P"),
        (r"\d", r"invalid escape sequence: \d"),
        (r"[\W]", r"invalid escape sequence: \W"),
        (r"\b", r"invalid escape sequence: \b"),
        ("[[:alpha:]-z]", "invalid character class range: -z"),
        ("[a-", "invalid UTF-8"),
    ] {
        assert_eq!(error(&posix(), pattern), message, "{pattern}");
    }
    let latin1 = Options {
        encoding: Encoding::Latin1,
        ..posix()
    };
    let error = __re2::compile(b"[a-b-\xE9]", &latin1).unwrap_err();
    assert_eq!(error.arg(), "-é".as_bytes());
}

#[test]
fn hyphens_at_the_ends_of_a_class() {
    for pattern in ["[a-]", "[-a]", "[^b-]", "[a-c-]", "[]-a]"] {
        assert_eq!(find(&posix(), pattern, "a"), "0-1", "{pattern}");
    }
}

#[test]
fn stacked_repetition() {
    for (pattern, text, found) in [
        ("a++", "aa", "0-2"),
        ("a**", "aa", "0-2"),
        ("a?*", "aa", "0-2"),
        ("a+*", "aa", "0-2"),
        ("a{1}*", "aa", "0-2"),
        // The `?` is an operator and not a lazy suffix.
        ("a*?", "aa", "0-2"),
        ("a+?", "", "0-0"),
        ("a??", "aa", "0-1"),
        ("a{2}?", "a", "0-0"),
        ("a{2}{3}", "aaaaaaa", "0-6"),
        ("(ab)+?*", "abab", "0-4 2-4"),
        (r"\**", "**", "0-2"),
    ] {
        assert_eq!(find(&posix(), pattern, text), found, "{pattern}");
    }
    assert_eq!(
        error(&posix(), "a{100}{11}"),
        "invalid repetition size: {11}"
    );
    assert_eq!(
        error(&posix(), "(*a)"),
        "no argument for repetition operator: *"
    );
    // Merged operators do not add to the nesting depth.
    assert_eq!(
        find(&posix(), &format!("a{}", "*".repeat(5000)), "a"),
        "0-1"
    );
}

#[test]
fn dependent_options() {
    let perl_classes = Options {
        perl_classes: true,
        ..posix()
    };
    assert_eq!(find(&perl_classes, r"\d[\s\w]", "a1 "), "1-3");
    assert_eq!(error(&perl_classes, r"\b"), r"invalid escape sequence: \b");
    let word_boundary = Options {
        word_boundary: true,
        ..posix()
    };
    assert_eq!(find(&word_boundary, r"\bb\B", "ab bb"), "3-4");
    assert_eq!(error(&word_boundary, r"\d"), r"invalid escape sequence: \d");
    // The three options do nothing in Perl syntax.
    for on in [false, true] {
        let options = Options {
            perl_classes: on,
            word_boundary: on,
            one_line: on,
            ..Options::default()
        };
        assert_eq!(find(&options, r"^\w\b", "!\na"), "-");
        assert_eq!(find(&options, r"^\w\b", "a"), "0-1");
    }
}

#[test]
fn line_anchors() {
    let one_line = Options {
        one_line: true,
        ..posix()
    };
    for (pattern, lines, line) in [
        ("^b$", "2-3", "-"),
        ("^a", "0-1", "0-1"),
        ("c$", "4-5", "4-5"),
    ] {
        assert_eq!(find(&posix(), pattern, "a\nb\nc"), lines, "{pattern}");
        assert_eq!(find(&one_line, pattern, "a\nb\nc"), line, "{pattern}");
    }
}

#[test]
fn longest_match() {
    for (pattern, text, first, longest_match) in [
        ("a|ab", "xab", "1-2", "1-3"),
        ("(a|ab)(c|bcd)?", "abcd", "0-4 0-1 1-4", "0-4 0-1 1-4"),
        ("(a)|(a)b", "ab", "0-1 0-1 -", "0-2 - 0-1"),
        // The leftmost match wins over a longer one.
        ("b|bcd|abc", "abcd", "0-3", "0-3"),
        ("b|cde", "abcde", "1-2", "1-2"),
        // Lazy operators match as much as greedy ones.
        ("(a+?)", "aaa", "0-1 0-1", "0-3 0-3"),
        ("a??", "a", "0-0", "0-1"),
        // Every match ends at the end of the text.
        ("(a|ab)$", "ab", "0-2 0-2", "0-2 0-2"),
        ("x|xy", "ab", "-", "-"),
    ] {
        assert_eq!(find(&Options::default(), pattern, text), first, "{pattern}");
        assert_eq!(find(&longest(), pattern, text), longest_match, "{pattern}");
    }
}

/// The match stays within the range, but assertions see the text around it.
#[test]
fn longest_match_in_a_range() {
    let find = |pattern: &str, range, anchor| {
        search(&longest(), pattern.as_bytes(), b"xabbx", range, anchor)
    };
    assert_eq!(find("a|ab+", 0..5, Anchor::Unanchored), "1-4");
    assert_eq!(find("a|ab+", 0..3, Anchor::Unanchored), "1-3");
    assert_eq!(find("a|ab+", 1..5, Anchor::Start), "1-4");
    assert_eq!(find("a|ab+", 0..5, Anchor::Start), "-");
    assert_eq!(find("a|ab+", 1..5, Anchor::Both), "-");
    assert_eq!(find("a|ab+", 1..4, Anchor::Both), "1-4");
    assert_eq!(find(r"a|ab+\b", 1..4, Anchor::Start), "1-2");
    assert_eq!(find("b*", 2..2, Anchor::Start), "2-2");
}

/// A byte pattern can match inside a character of a string. The search then
/// uses another matcher to find the start.
#[test]
fn longest_match_on_character_boundaries() {
    let options = Options {
        encoding: Encoding::Latin1,
        ..longest()
    };
    let engine = __re2::compile(b"\xA9|a|ab", &options).unwrap();
    let mut slots = SlotBuf::new(2);
    let found = engine.search_str_slot_buf("éab", 0..4, Anchor::Unanchored, &mut slots);
    assert!(found.unwrap());
    assert_eq!((slots.get(0), slots.get(1)), (Some(2), Some(4)));
}

/// The text of the group of bug 18523943, which `re2_test.rs` ports.
#[test]
fn never_matching_repetition() {
    let options = Options {
        encoding: Encoding::Latin1,
        longest_match: true,
        never_nl: true,
        ..posix()
    };
    let (pattern, text) = (b"(\n\x2a\x2a)", b"\x29\x29\x24");
    let found = search(&options, pattern, text, 0..3, Anchor::Unanchored);
    assert_eq!(found, "0-0 0-0");
}

/// `check` compares the string, byte and range searches.
#[test]
fn rust_builders() {
    let one_line = Options {
        one_line: true,
        ..posix()
    };
    check(&posix(), "^b$", "a\nb\nc", "2-3", "-");
    check(&one_line, "^b$", "a\nb\nc", "-", "-");
    check(&posix(), "(a|b)*?", "ab", "0-2 1-2", "0-2 1-2");
    check(&posix(), "[^a-]", "a-b", "2-3", "-");
    let perl = Options {
        perl_classes: true,
        word_boundary: true,
        ..posix()
    };
    check(&perl, r"\b\d", "a1 2", "3-4", "-");

    for pattern in [r"\d", r"\b", r"\pL", "(?i)a", "[a-b-c]"] {
        let message = error(&posix(), pattern);
        let string = RegexBuilder::new(pattern).posix_syntax(true).build();
        assert_eq!(string.unwrap_err().to_string(), message);
        let bytes = bytes::RegexBuilder::new(pattern).posix_syntax(true).build();
        assert_eq!(bytes.unwrap_err().to_string(), message);
        let mut set = RegexSetBuilder::new(["a"]);
        let added = set.posix_syntax(true).add(pattern);
        assert_eq!(added.unwrap_err().to_string(), message);
        let mut set = bytes::RegexSetBuilder::new([pattern]);
        let built = set.posix_syntax(true).build();
        assert_eq!(built.unwrap_err().to_string(), message);
    }
    let mut set = RegexSetBuilder::new(["^b$", "a**c", r"\b\d"]);
    set.posix_syntax(true)
        .perl_classes(true)
        .word_boundary(true);
    let matches = |set: &RegexSetBuilder, text: &str| {
        let set = set.build().unwrap();
        set.matches(text).into_iter().collect::<Vec<_>>()
    };
    assert_eq!(matches(&set, "aac\nb\n1"), [0, 1, 2]);
    assert_eq!(matches(set.one_line(true), "aac\nb\n1"), [1, 2]);
}

#[test]
fn sets() {
    let options = Options {
        longest_match: true,
        ..posix()
    };
    let mut builder = __re2::set_builder(&options, Anchor::Both);
    assert_eq!(__re2::add(&mut builder, b"a|ab"), Ok(0));
    assert_eq!(__re2::add(&mut builder, b"a+?b"), Ok(1));
    assert!(__re2::add(&mut builder, br"\d").is_err());
    let set = __re2::build(&builder).unwrap();
    let matches = |text: &[u8]| set.matches(text).into_iter().collect::<Vec<_>>();
    assert_eq!(matches(b"ab"), [0, 1]);
    assert_eq!(matches(b"b"), [1]);
    assert_eq!(matches(b"abc"), [] as [usize; 0]);
}
