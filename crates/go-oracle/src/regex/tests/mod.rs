// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! Fixed examples for the Go reference implementation.

use std::ops::Range;

use crate::{Abstain, Anchor, Options, Regex, Spans};

#[test]
fn regex_is_shareable() {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<Regex>();
}

fn go(pattern: &str, options: Options) -> Regex {
    Regex::with_options(pattern.as_bytes(), &options).expect("Go compiles it")
}

#[expect(clippy::unnecessary_wraps, reason = "a span of Spans")]
fn s(range: Range<usize>) -> Option<Range<usize>> {
    Some(range)
}

/// Checks Go's spans against `expected`.
#[track_caller]
#[expect(
    clippy::needless_pass_by_value,
    reason = "the cases read better with values"
)]
fn search(
    pattern: &str,
    options: Options,
    text: &str,
    range: Range<usize>,
    anchor: Anchor,
    expected: Option<Spans>,
) {
    let ours = go(pattern, options)
        .match_spans(text.as_bytes(), range.start, range.end, anchor)
        .expect("Go answers");
    assert_eq!(
        ours, expected,
        "Go: {pattern:?} on {text:?} {range:?} {anchor:?}"
    );
}

const DEFAULT: Options = Options {
    case_insensitive: false,
    dot_nl: false,
    never_nl: false,
    literal: false,
    never_capture: false,
};

#[test]
fn captures() {
    let text = "xaab";
    search(
        r"(a+)(b)?",
        DEFAULT,
        text,
        0..4,
        Anchor::Unanchored,
        Some(vec![s(1..4), s(1..3), s(3..4)]),
    );
    search(
        r"(a+)(c)?",
        DEFAULT,
        text,
        0..4,
        Anchor::Unanchored,
        Some(vec![s(1..3), s(1..3), None]),
    );
}

#[test]
fn named_groups() {
    let regex = go(r"(?P<year>\d{4})-(\d\d)-(?<day>\d\d)", DEFAULT);
    assert_eq!(regex.number_of_capturing_groups(), Ok(3));
    let names = regex.capturing_group_names().unwrap();
    assert_eq!(names, [(1, "year".to_owned()), (3, "day".to_owned())]);
}

#[test]
fn offset_keeps_context_before() {
    // 'a' precedes offset 1, so there is no \b there. The match is the later
    // "foo".
    search(
        r"\bfoo",
        DEFAULT,
        "afoo foo",
        1..8,
        Anchor::Unanchored,
        Some(vec![s(5..8)]),
    );
    search(
        r"\Bfoo",
        DEFAULT,
        "afoo foo",
        1..8,
        Anchor::Unanchored,
        Some(vec![s(1..4)]),
    );
    search(r"^foo", DEFAULT, "barfoo", 3..6, Anchor::Unanchored, None);
    search(
        r"(?m)^foo",
        DEFAULT,
        "bar\nfoo",
        4..7,
        Anchor::Unanchored,
        Some(vec![s(4..7)]),
    );
    search(
        r"(?m)^foo",
        DEFAULT,
        "barfoo",
        3..6,
        Anchor::Unanchored,
        None,
    );
}

#[test]
fn anchor_start() {
    search(
        r"b+",
        DEFAULT,
        "abbb",
        1..4,
        Anchor::Start,
        Some(vec![s(1..4)]),
    );
    search(r"b+", DEFAULT, "abbb", 0..4, Anchor::Start, None);
    // The leftmost-first match at the start, not a later longer one.
    let expected = Some(vec![s(1..5), s(1..2), s(2..5)]);
    search(
        r"(a|ab)(c|bcd)?",
        DEFAULT,
        "xabcd",
        1..5,
        Anchor::Start,
        expected,
    );
    let expected = Some(vec![s(1..2), s(1..2), None]);
    search(
        r"(a|ab)(c|bcd)?",
        DEFAULT,
        "xabce",
        1..5,
        Anchor::Start,
        expected,
    );
}

#[test]
fn anchor_both() {
    search(
        r"a|ab",
        DEFAULT,
        "ab",
        0..2,
        Anchor::Both,
        Some(vec![s(0..2)]),
    );
    let expected = Some(vec![s(0..4), s(0..1), s(1..4), s(4..4)]);
    search(
        r"(a|ab)(c|bcd)(d*)",
        DEFAULT,
        "abcd",
        0..4,
        Anchor::Both,
        expected,
    );
    search(
        r"a+",
        DEFAULT,
        "xaa",
        1..3,
        Anchor::Both,
        Some(vec![s(1..3)]),
    );
    search(r"a", DEFAULT, "ab", 0..2, Anchor::Both, None);
}

#[test]
fn case_insensitive_dot_nl_and_literal() {
    let fold = Options {
        case_insensitive: true,
        ..DEFAULT
    };
    search(
        "k",
        fold,
        "\u{212A}",
        0..3,
        Anchor::Unanchored,
        Some(vec![s(0..3)]),
    );
    search(r"a(?-i)b", fold, "AB", 0..2, Anchor::Unanchored, None);
    let dot_nl = Options {
        dot_nl: true,
        ..DEFAULT
    };
    search(
        r"a.b",
        dot_nl,
        "a\nb",
        0..3,
        Anchor::Unanchored,
        Some(vec![s(0..3)]),
    );
    search(r"a.b", DEFAULT, "a\nb", 0..3, Anchor::Unanchored, None);
    let literal = Options {
        literal: true,
        case_insensitive: true,
        ..DEFAULT
    };
    search(
        r"A.b+(",
        literal,
        "xa.B+(y",
        0..7,
        Anchor::Unanchored,
        Some(vec![s(1..6)]),
    );
}

#[test]
fn never_capture_answers_group_zero() {
    let never = Options {
        never_capture: true,
        ..DEFAULT
    };
    let regex = go(r"(?P<n>a)(b)", never);
    assert_eq!(regex.number_of_capturing_groups(), Err(Abstain));
    assert_eq!(regex.capturing_group_names(), Err(Abstain));
    let ours = regex.match_spans(b"xab", 0, 3, Anchor::Unanchored);
    assert_eq!(ours, Ok(Some(vec![s(1..3)])));
    assert_eq!(
        regex.find_iter(b"abab"),
        Ok(vec![vec![s(0..2)], vec![s(2..4)]])
    );
}

#[test]
fn first_match() {
    let go = go(r"(\d+)-(\d+)", DEFAULT);
    let text = b"a 12-34 b 5-6";
    let ours = go
        .match_spans(text, 0, text.len(), Anchor::Unanchored)
        .unwrap();
    assert_eq!(ours, Some(vec![s(2..7), s(2..4), s(5..7)]));
    assert_eq!(go.match_spans(b"none", 0, 4, Anchor::Unanchored), Ok(None));
}

#[test]
fn iteration() {
    for (pattern, text, starts) in [
        ("b+", "abbcb", vec![1..3, 4..5]),
        ("", "ab", vec![0..0, 1..1, 2..2]),
        ("a*", "baac", vec![0..0, 1..3, 4..4]),
        ("x", "ab", vec![]),
        (r"(a)|b", "ab", vec![0..1, 1..2]),
        ("a*", "baaac", vec![0..0, 1..4, 5..5]),
        ("x*", "é", vec![0..0, 2..2]),
    ] {
        let ours = go(pattern, DEFAULT).find_iter(text.as_bytes()).unwrap();
        let found: Vec<_> = ours.iter().map(|spans| spans[0].clone().unwrap()).collect();
        assert_eq!(found, starts, "{pattern}");
    }
}

mod abstains;
