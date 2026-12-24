// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! Range searches for the C++ and Python bindings.

use ru_re2::__re2::build_engine;
use ru_re2::bytes::RegexBuilder;
use ru_re2_test::{Anchor, BuildPair, Pair};

#[test]
fn anchor_start() {
    let re = Pair::new(r"(\d+)-(\d+)").unwrap();
    assert_eq!(re.match_range("1-2 33-44", 4..9, Anchor::Start), Some(4..9));
    assert_eq!(re.match_range("1-2 33-44", 3..9, Anchor::Start), None);
    assert_eq!(
        re.match_range("1-2 33-44", 3..9, Anchor::Unanchored),
        Some(4..9)
    );
    assert_eq!(
        re.captures_range("1-2 33-44", 4..9, Anchor::Start),
        Some(vec![Some(4..9), Some(4..6), Some(7..9)])
    );
}

#[test]
fn assertions_see_beyond_the_range() {
    for anchor in [Anchor::Unanchored, Anchor::Start, Anchor::Both] {
        for pattern in ["a$", r"a\b"] {
            let re = Pair::new(pattern).unwrap();
            assert_eq!(re.match_range("ab", 0..1, anchor), None);
            assert_eq!(re.match_range("a", 0..1, anchor), Some(0..1));
        }
        for pattern in ["^b", r"\bb"] {
            let re = Pair::new(pattern).unwrap();
            assert_eq!(re.match_range("ab", 1..2, anchor), None);
        }
    }
}

#[test]
fn anchor_both() {
    let re = Pair::new("a|ab").unwrap();
    assert_eq!(re.match_range("ab", 0..2, Anchor::Both), Some(0..2));
    assert_eq!(re.match_range("ab", 0..2, Anchor::Start), Some(0..1));
    assert_eq!(re.match_range("ab", 0..2, Anchor::Unanchored), Some(0..1));
    assert_eq!(re.match_range("xab", 0..3, Anchor::Both), None);
    assert_eq!(re.match_range("xab", 1..3, Anchor::Both), Some(1..3));
    let groups = Pair::new("(a)|(ab)").unwrap();
    assert_eq!(
        groups.captures_range("ab", 0..2, Anchor::Both),
        Some(vec![Some(0..2), None, Some(0..2)])
    );
}

#[test]
fn groups_that_do_not_participate() {
    let re = Pair::new("(a)|(b)").unwrap();
    assert_eq!(
        re.captures_range("xb", 0..2, Anchor::Unanchored),
        Some(vec![Some(1..2), None, Some(1..2)])
    );
    assert_eq!(re.captures_range("xb", 0..1, Anchor::Unanchored), None);
    // Like RE2, include an entry for the group that cannot take part.
    let re = Pair::new(r"b(x){0}\B").unwrap();
    assert_eq!(
        re.captures_range("bc", 0..1, Anchor::Both),
        Some(vec![Some(0..1), None])
    );
}

#[test]
fn empty_ranges() {
    let re = Pair::new("x*").unwrap();
    assert_eq!(re.match_range("ab", 1..1, Anchor::Both), Some(1..1));
    assert_eq!(re.match_range("ab", 2..2, Anchor::Start), Some(2..2));
    // Empty matches may split a character, as in RE2.
    assert_eq!(re.match_range("é", 1..2, Anchor::Unanchored), Some(1..1));
}

#[test]
fn never_capture_spans() {
    let re = RegexBuilder::new("(a)(b)")
        .never_capture(true)
        .build_pair()
        .unwrap();
    assert_eq!(
        re.captures_range("ab", 0..2, Anchor::Both),
        Some(vec![Some(0..2)])
    );
}

#[test]
fn options_apply_to_ranges() {
    let re = RegexBuilder::new("^B.")
        .case_insensitive(true)
        .multi_line(true)
        .dot_matches_new_line(true)
        .build_pair()
        .unwrap();
    assert_eq!(
        re.match_range("a\nb\n", 1..4, Anchor::Unanchored),
        Some(2..4)
    );
    let lazy = RegexBuilder::new("a+")
        .swap_greed(true)
        .build_pair()
        .unwrap();
    assert_eq!(lazy.match_range("aaa", 0..3, Anchor::Start), Some(0..1));
    assert_eq!(lazy.match_range("aaa", 0..3, Anchor::Both), Some(0..3));
}

#[test]
#[should_panic(expected = "out of bounds")]
fn range_past_end_panics() {
    let _ = Pair::new("a")
        .unwrap()
        .match_range("ab", 0..3, Anchor::Unanchored);
}

#[test]
#[should_panic(expected = "out of bounds")]
fn reversed_range_panics() {
    #[expect(clippy::reversed_empty_ranges, reason = "the case under test")]
    let range = 2..1;
    let _ = Pair::new("a")
        .unwrap()
        .match_range("ab", range, Anchor::Unanchored);
}

#[test]
fn malformed_haystack() {
    let re = Pair::new(r"b(c)").unwrap();
    let spans = re.captures_range(b"\xFFbc", 1..3, Anchor::Both).unwrap();
    assert_eq!(spans, [Some(1..3), Some(2..3)]);
    assert_eq!(re.match_range(b"\xFFbc", 0..2, Anchor::Unanchored), None);
}

/// Neither the ends of a range nor the reported positions need be character
/// boundaries, as in RE2.
#[test]
fn ranges_inside_characters() {
    // `é` is bytes 0..2.
    let text = "éa";
    let empty = Pair::new("x*").unwrap();
    for (range, anchor, expected) in [
        (1..3, Anchor::Start, Some(1..1)),
        (1..3, Anchor::Unanchored, Some(1..1)),
        (1..1, Anchor::Both, Some(1..1)),
        (0..1, Anchor::Unanchored, Some(0..0)),
        (0..1, Anchor::Both, None),
    ] {
        assert_eq!(
            empty.match_range(text, range.clone(), anchor),
            expected,
            "{range:?}, {anchor:?}"
        );
    }
    let letter = Pair::new("(a)").unwrap();
    assert_eq!(
        letter.match_range(text, 1..3, Anchor::Unanchored),
        Some(2..3)
    );
    assert_eq!(letter.match_range(text, 1..3, Anchor::Start), None);
    let spans = letter
        .captures_range(text, 1..3, Anchor::Unanchored)
        .unwrap();
    assert_eq!(spans, [Some(2..3), Some(2..3)]);
    // RE2's `\B` matches between the bytes of `é`, the only place it does.
    let inner = Pair::new(r"\B").unwrap();
    assert_eq!(
        inner.match_range("xéx", 0..4, Anchor::Unanchored),
        Some(2..2)
    );
}

#[test]
fn full_match_program_obeys_size_limit() {
    // Rust can use a literal dictionary. The bindings need an
    // NFA for MatchKind::All and must report its size error at build time.
    let pattern = (1..=8192u32)
        .map(|i| format!("{:08x}", i.wrapping_mul(2_654_435_761)))
        .collect::<Vec<_>>()
        .join("|");
    let mut builder = RegexBuilder::new(&pattern);
    let re = builder.size_limit(1024).build().unwrap();
    assert!(re.is_match(&pattern.as_bytes()[..8]));
    assert_eq!(
        build_engine(&builder, false).unwrap_err(),
        ru_re2::Error::CompiledTooBig(1024)
    );
}

#[test]
fn empty_classes_cannot_extend_an_empty_range() {
    for pattern in [
        r"a\P{Any}*",
        r"a[\p{Cs}]*",
        r"a[\x{D800}-\x{DFFF}]*",
        r"[ab]\P{Any}?",
        r"[a-f]\P{Any}{0,3}",
        r"(?:\P{Any}|a)",
        r"a\n*",
    ] {
        let re = RegexBuilder::new(pattern)
            .never_nl(pattern == r"a\n*")
            .build_pair()
            .unwrap();
        for range in [1..1, 1..2] {
            let expected = (range.end == 2).then_some(1..2);
            assert_eq!(
                re.match_range(" a", range, Anchor::Start),
                expected,
                "{pattern}"
            );
        }
    }
    let empty = Pair::new(r"\P{Any}*").unwrap();
    assert_eq!(empty.match_range(" a", 1..1, Anchor::Start), Some(1..1));
}
