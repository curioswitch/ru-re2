// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! Check capture priority when repeated expressions can match the empty
//! string. Expected spans come from Go 1.27.4.

use std::ops::Range;

use ru_re2::{Regex, RegexBuilder, RegexSet, bytes};
use ru_re2_test::{Anchor, BuildPair};

/// A match's groups, group 0 first, as `0..1 -`: `-` is an unset group.
fn groups(spans: impl Iterator<Item = Option<Range<usize>>>) -> String {
    let span = |span: Option<Range<usize>>| span.map_or_else(|| "-".into(), |s| format!("{s:?}"));
    spans.map(span).collect::<Vec<_>>().join(" ")
}

fn iterated(re: &Regex, text: &str) -> String {
    let matches = re.captures_iter(text);
    let matches = matches.map(|c| groups(c.iter().map(|m| m.map(|m| m.range()))));
    matches.collect::<Vec<_>>().join(", ")
}

fn iterated_bytes(re: &bytes::Regex, text: &[u8]) -> String {
    let matches = re.captures_iter(text);
    let matches = matches.map(|c| groups(c.iter().map(|m| m.map(|m| m.range()))));
    matches.collect::<Vec<_>>().join(", ")
}

/// A pattern, its input and the expected captures for each match.
const ITERATED: [(&str, &str, &str); 14] = [
    (
        r"(?:(x)*?(?:^*|a*?)+)*",
        "aab",
        "0..0 -, 1..1 -, 2..2 -, 3..3 -",
    ),
    (r"(?:(?:^|a)*)+?", "a ab", "0..0, 1..1, 2..3, 4..4"),
    (
        r"((?:^*|\pL*)*)",
        "aéb a",
        "0..0 0..0, 1..1 1..1, 3..3 3..3, 4..4 4..4, 5..5 5..5, 6..6 6..6",
    ),
    (r"((?:^*|\pL*)*)", "ab", "0..0 0..0, 1..1 1..1, 2..2 2..2"),
    (r"((?:^*|a*)*)", "aé", "0..0 0..0, 1..1 1..1, 3..3 3..3"),
    // `ƛ` folds to U+A7DC, new in Unicode 16.0.0.
    (
        r"((?:^*|(?i:ƛ)*)*)(?i:ƛ)",
        "\u{A7DC}\u{A7DC}b\u{A7DC}\u{A7DC}",
        "0..3 0..0, 3..6 3..3, 7..10 7..7, 10..13 10..10",
    ),
    (
        r"(?:(?:^|(?i:ƛ))*)+?(?i:ƛ)",
        "\u{A7DC}\u{A7DC}",
        "0..3, 3..6",
    ),
    // The group under `{0}` stays unset.
    (
        r"(?:(x)*?(?:^*|a*?)+)*(y){0}",
        "abab",
        "0..0 - -, 1..1 - -, 2..2 - -, 3..3 - -, 4..4 - -",
    ),
    (r"x((?:a??)*?)+y", "xaay", "0..4 2..3"),
    (r"(a??(?U)*)+", "aa", "0..0 0..0, 1..1 1..1, 2..2 2..2"),
    (r"(?:(x)*?(?:^*|a*?)+)*$", "ab", "2..2 -"),
    (r"(?:(?:()|a)*)*?", "a", "0..0 -, 1..1 -"),
    (r"(?:(?:^|a)*)+?b", "a", ""),
    (
        r"(?P<n>((?:^*|a*)*))",
        "ab",
        "0..0 0..0 0..0, 1..1 1..1 1..1, 2..2 2..2 2..2",
    ),
];

#[test]
fn captures_iter() {
    for (pattern, text, expected) in ITERATED {
        let re = Regex::new(pattern).unwrap();
        assert_eq!(iterated(&re, text), expected, "{pattern} on {text:?}");
        assert_eq!(re.is_match(text), !expected.is_empty(), "{pattern}");
        let re = bytes::Regex::new(pattern).unwrap();
        let found = iterated_bytes(&re, text.as_bytes());
        assert_eq!(found, expected, "{pattern} on {text:?}");
    }
}

#[test]
fn iterating_bytes_past_a_character() {
    let re = bytes::Regex::new(r"((?:^*|a*)*)").unwrap();
    assert_eq!(
        iterated_bytes(&re, "aé".as_bytes()),
        "0..0 0..0, 1..1 1..1, 3..3 3..3"
    );
}

#[test]
fn never_capture_keeps_the_match() {
    for (pattern, text, expected) in [
        (r"(?P<n>((?:^*|a*)*))", "ab", "0..0, 1..1, 2..2"),
        (r"((?:^|a)*)+?", "a ab", "0..0, 1..1, 2..3, 4..4"),
    ] {
        let re = RegexBuilder::new(pattern)
            .never_capture(true)
            .build()
            .unwrap();
        assert_eq!(iterated(&re, text), expected, "{pattern}");
    }
}

/// Expected captures for a match covering the entire search range.
const ANCHORED: [(&str, &str, Range<usize>, &str); 5] = [
    (r"(a??(?U)*)+", "aa", 0..2, "0..2 1..2"),
    (r"((((?U:a*a{0,})))){2,}", "aa", 0..2, "0..2 1..2 1..2 1..2"),
    (r"(?U:((?:(a)?)+)*)", "aa", 0..2, "0..2 1..2 1..2"),
    (r"(?:(?:()|a)*)*?", "a", 0..1, "0..1 -"),
    (r"((?:(^)*|(.)*)*)$", "a", 0..1, "0..1 0..1 - 0..1"),
];

#[test]
fn anchored_at_both_ends() {
    for (pattern, text, range, expected) in ANCHORED {
        for never_nl in [false, true] {
            let re = ru_re2::bytes::RegexBuilder::new(pattern)
                .never_nl(never_nl)
                .build_pair()
                .unwrap();
            let spans = re
                .captures_range(text, range.clone(), Anchor::Both)
                .unwrap();
            assert_eq!(groups(spans.into_iter()), expected, "{pattern} on {text:?}");
        }
    }
}

#[test]
fn replace_all() {
    for (pattern, text, rewrite, expected) in [
        (
            r"(?:(x)*?(?:^*|a*?)+)*",
            "aab",
            r"<\0|\1>",
            "<|>a<|>a<|>b<|>",
        ),
        (
            r"(?:(x)*?(?:^*|a*?)+)*(y){0}",
            "abab",
            r"[\0]",
            "[]a[]b[]a[]b[]",
        ),
        (
            r"(?:(?:^|(?i:ƛ))*)+?(?i:ƛ)",
            "\u{A7DC}\u{A7DC}",
            r"<\0>",
            "<\u{A7DC}><\u{A7DC}>",
        ),
        (r"x((?:a??)*?)+y", "xaay", r"\1", "a"),
        (r"((?:^*|a*)*)", "aé", r"<\1>", "<>a<>é<>"),
    ] {
        let re = Regex::new(pattern).unwrap();
        assert_eq!(re.replace_all(text, rewrite), expected, "{pattern}");
    }
}

/// All alternatives that can match must appear in the set.
#[test]
fn set_membership() {
    let patterns = [
        r"(?:(?:^|a)*)+?",
        r"((?:^*|a*)*)",
        r"(?:(x)*?(?:^*|a*?)+)*$",
        r"(?:(?:()|a)*)*?",
        r"(?:(?:^|a)*)+?b",
    ];
    let set = RegexSet::new(patterns).unwrap();
    let matched = |text| set.matches(text).into_iter().collect::<Vec<_>>();
    assert_eq!(matched("ab"), [0, 1, 2, 3, 4]);
    assert_eq!(matched("a"), [0, 1, 2, 3]);
}

#[test]
fn capture_priority() {
    for (pattern, text, expected) in [
        (r"(?:^*|a*)*", "ab", "0..0"),
        (r"((?:^*|a*)*)", "ab", "0..0 0..0"),
        (r"(?:(?:^|a)*)+?", "ab", "0..0"),
        (r"((?:^|a)*)+?", "ab", "0..0 0..0"),
        (r"x((?:a??)*?)+y", "xaay", "0..4 2..3"),
        (r"x((a??)*?)+y", "xaay", "0..4 2..3 2..3"),
    ] {
        let caps = Regex::new(pattern).unwrap().captures(text).unwrap();
        assert_eq!(
            groups(caps.iter().map(|m| m.map(|m| m.range()))),
            expected,
            "{pattern}"
        );
        let caps = bytes::Regex::new(pattern)
            .unwrap()
            .captures(text.as_bytes())
            .unwrap();
        assert_eq!(
            groups(caps.iter().map(|m| m.map(|m| m.range()))),
            expected,
            "{pattern}"
        );
    }
}
