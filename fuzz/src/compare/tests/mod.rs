// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

use std::ops::Range;

use super::{
    Subject, loose_iteration, loose_utf8_text, matches_on_boundaries, on_boundaries, re2_matches,
    same_groups, truncate, whole,
};
use crate::go::Go;
use crate::input::{Anchor, Options};
use crate::oracle::Context;
use crate::unicode::Unicode16;
use re2_oracle::Regex as Re2;
use ru_re2_test::Pair;

mod nullable;

#[test]
fn truncated_match_preserves_presence() {
    let spans = [Some(0..1), None];
    assert_eq!(truncate::<Option<Range<usize>>>(None, 0), None);
    assert_eq!(truncate(Some(&spans), 0), Some(&spans[..0]));
    assert_eq!(truncate(Some(&spans), 1), Some(&spans[..1]));
    assert_eq!(truncate(Some(&spans), 3), Some(&spans[..]));
}

fn context<'a>(patterns: &'a [&'a str], text: &'a [u8]) -> Context<'a> {
    Context {
        target: "test",
        options: Options::default(),
        anchor: Anchor::Unanchored,
        range: 0..text.len(),
        patterns,
        text,
        rewrite: None,
    }
}

#[test]
fn re2_matches_are_global_replaces() {
    // RE2 steps over the `é`.
    let re2 = Re2::new("x*").expect("valid");
    let text = "é".as_bytes();
    let matches = re2_matches(&re2, text, false);
    assert_eq!(whole(&matches), [0..0, 2..2]);
    assert_eq!(re2.global_replace(text, b"-"), ("-é-".into(), 2));
    // An encoded surrogate. RE2 also steps over a surrogate, and
    // the `bytes` type does not.
    let text = b"\xED\xA0\x80";
    assert_eq!(whole(&re2_matches(&re2, text, false)), [0..0, 3..3]);
    assert_eq!(re2.global_replace(text, b"-").1, 2);
    let ours = Pair::new("x*").expect("valid");
    let ours = crate::api::Api::captures_iter(&ours, text);
    assert_eq!(whole(&ours), [0..0, 1..1, 2..2, 3..3]);
    let go = Go::new("x*", &Options::default()).matches(text);
    assert!(go.is_none_or(|go| go == ours));

    let re2 = Re2::new("(a)|b").expect("valid");
    let text = b"xaby";
    let matches = re2_matches(&re2, text, false);
    assert_eq!(
        matches,
        [vec![Some(1..2), Some(1..2)], vec![Some(2..3), None]]
    );
    assert_eq!(re2.global_replace(text, b"-").1, matches.len());

    let re2 = Re2::new("a*").expect("valid");
    let text = b"baaac";
    assert_eq!(whole(&re2_matches(&re2, text, false)), [0..0, 1..4, 5..5]);
    assert_eq!(re2.global_replace(text, b"-"), (b"-b-c-".to_vec(), 3));
}

#[test]
fn loose_utf8_text_masks() {
    // An encoded surrogate, with text after it.
    let text = b"\xED\xA0\x80a";
    let (re2, ours) = (
        Re2::new(".").expect("valid"),
        Pair::new(".").expect("valid"),
    );
    let masked = loose_utf8_text(&context(&["."], text), &re2, &ours, &[(0..3, Anchor::Both)]);
    assert_eq!(masked.as_deref(), Some(&b"\xFF\xA0\x80a"[..]));
    // RE2 on the masked text gives ru-re2's answer on the real text.
    assert_eq!(
        re2.match_spans(text, 0, 3, re2_oracle::Anchor::Both),
        Some(vec![Some(0..3)])
    );
    let masked = masked.expect("masked");
    assert_eq!(
        re2.match_spans(&masked, 0, 3, re2_oracle::Anchor::Both),
        None
    );
    // There is nothing to mask.
    let text = "é".as_bytes();
    assert_eq!(
        loose_utf8_text(&context(&["."], text), &re2, &ours, &[]),
        None
    );
}

#[test]
fn loose_iterations() {
    // One match per (start, end).
    let spans = |ranges: &[(usize, usize)]| -> Vec<Vec<Option<std::ops::Range<usize>>>> {
        ranges
            .iter()
            .map(|&(start, end)| vec![Some(start..end)])
            .collect()
    };
    // `.`: RE2 matches the surrogate in the text but not in the masked
    // text.
    let text = b"\xED\xA0\x80a";
    assert!(loose_iteration(
        text,
        &spans(&[(0, 3), (3, 4)]),
        &spans(&[(3, 4)])
    ));
    // `x*`: RE2 steps over the surrogate in the text, and steps byte by byte
    // in the masked text.
    assert!(loose_iteration(
        text,
        &spans(&[(0, 0), (3, 3), (4, 4)]),
        &spans(&[(0, 0), (1, 1), (2, 2), (3, 3), (4, 4)])
    ));
    assert!(loose_iteration(text, &spans(&[(3, 4)]), &spans(&[(3, 4)])));
    // These are not excused: a first difference that holds no loose
    // sequence, or a step that is not into a rune.
    assert!(!loose_iteration(
        text,
        &spans(&[(3, 4)]),
        &spans(&[(0, 3), (3, 4)])
    ));
    assert!(!loose_iteration(
        b"ab",
        &spans(&[(0, 0), (2, 2)]),
        &spans(&[(0, 0), (1, 1), (2, 2)])
    ));
}

#[test]
fn subject_explains_str_boundaries() {
    let options = Options::default();
    let unanchored = |text: &str| (0..text.len(), Anchor::Unanchored);
    let explains = |pattern, text: &str, string, ours: Option<Range<usize>>| {
        let regex = Re2::new(pattern).expect("valid");
        let unicode = Unicode16::new(pattern, &options);
        let subject = Subject {
            pattern,
            text: text.as_bytes(),
            options: &options,
            string,
            unicode: &unicode,
            go: &Go::silent(pattern, &options),
        };
        let ours = ours.map(|span| vec![Some(span)]);
        subject.explains(&regex, unanchored(text), usize::MAX, ours.as_ref())
    };
    // For the `&str` type only. RE2's `\B` on "x\u{e9}x" matches at
    // 2..2, and the search continued on boundaries finds nothing.
    assert!(explains(r"\B", "x\u{e9}x", true, None));
    assert!(!explains(r"\B", "x\u{e9}x", false, None));
    assert!(!explains(r"\B", "x\u{e9}x", true, Some(4..4)));
    // The next match on a boundary is 5..5.
    assert!(explains(r"\B", "x\u{e9}x  ", true, Some(5..5)));
    assert!(!explains(r"\B", "x\u{e9}x  ", true, None));
    // The caller invokes this check only for differing results.
    assert!(!explains("x", "x", true, Some(0..1)));
}

#[test]
fn on_boundaries_continues_or_gives_up() {
    let re2 = Re2::new(r"\B").expect("valid");
    let text = "x\u{e9}x".as_bytes();
    assert_eq!(on_boundaries(&re2, text, 0..4), None);
    let text = "x\u{e9}x  ".as_bytes();
    let next = Some(vec![Some(5..5)]);
    assert_eq!(on_boundaries(&re2, text, 0..6), next);
    let re2 = Re2::new("(?:)").expect("valid");
    let text = "\u{e9}".as_bytes();
    let end = Some(vec![Some(2..2)]);
    assert_eq!(on_boundaries(&re2, text, 1..2), end);
    // RE2's answer when it is on boundaries, groups included.
    let re2 = Re2::new("(b)|x").expect("valid");
    let found = Some(vec![Some(3..4), Some(3..4)]);
    assert_eq!(on_boundaries(&re2, "\u{e9}ab".as_bytes(), 0..4), found);
    // Iterating: `(?:)` on "\u{e9}" matches at 0..0 and 2..2, as `regex` does
    // on `&str`. RE2's loop steps over the character too.
    let re2 = Re2::new("(?:)").expect("valid");
    let text = "\u{e9}".as_bytes();
    let expected = vec![vec![Some(0..0)], vec![Some(2..2)]];
    assert_eq!(matches_on_boundaries(&re2, text), expected);
    // `\B` on "x\u{e9}x  ". RE2 reports 2..2.
    let re2 = Re2::new(r"\B").expect("valid");
    let text = "x\u{e9}x  ".as_bytes();
    assert_eq!(whole(&re2_matches(&re2, text, false)), [2..2, 5..5, 6..6]);
    assert_eq!(whole(&matches_on_boundaries(&re2, text)), [5..5, 6..6]);
}

#[test]
fn subject_explains_iterations() {
    let options = Options::default();
    // One match per (start, end).
    let spans = |ranges: &[(usize, usize)]| -> Vec<Vec<Option<Range<usize>>>> {
        ranges
            .iter()
            .map(|&(start, end)| vec![Some(start..end)])
            .collect()
    };
    let explains = |pattern, text: &str, string, ours: &[(usize, usize)]| {
        let regex = Re2::new(pattern).expect("valid");
        let unicode = Unicode16::new(pattern, &options);
        let subject = Subject {
            pattern,
            text: text.as_bytes(),
            options: &options,
            string,
            unicode: &unicode,
            go: &Go::silent(pattern, &options),
        };
        subject.explains_iter(&regex, usize::MAX, &spans(ours))
    };
    // RE2's 2..2 is dropped and the rest are kept.
    let text = "x\u{e9}x  ";
    assert!(explains(r"\B", text, true, &[(5, 5), (6, 6)]));
    assert!(!explains(r"\B", text, true, &[(5, 5)]));
    assert!(!explains(r"\B", text, true, &[]));
    assert!(!explains(r"\B", text, false, &[(5, 5), (6, 6)]));
    // No rule applies, so RE2's own matches are no excuse.
    assert!(!explains(r"\B", text, false, &[(2, 2), (5, 5), (6, 6)]));
}

#[test]
fn only_never_capture_can_drop_groups() {
    let options = Options::default();
    assert_eq!(same_groups(2, 2, &options), Some(3));
    assert_eq!(same_groups(2, 1, &options), None);
    assert_eq!(same_groups(2, 0, &options), None);
    assert_eq!(same_groups(0, 1, &options), None);
    // RE2 keeps named groups.
    let never_capture = Options {
        never_capture: true,
        ..Options::default()
    };
    assert_eq!(same_groups(2, 0, &never_capture), Some(1));
    assert_eq!(same_groups(2, 1, &never_capture), None);
    assert_eq!(same_groups(1, 1, &never_capture), None);
}

#[test]
fn byte_steps_predict_every_match_and_group() {
    let options = Options::default();
    let explains = |pattern: &str, text: &str, ours: &[Vec<Option<Range<usize>>>]| {
        let regex = Re2::new(pattern).expect("valid");
        let unicode = Unicode16::new(pattern, &options);
        let subject = Subject {
            pattern,
            text: text.as_bytes(),
            options: &options,
            string: false,
            unicode: &unicode,
            go: &Go::silent(pattern, &options),
        };
        subject.explains_iter(&regex, usize::MAX, ours)
    };
    let one = |pairs: &[(usize, usize)]| -> Vec<Vec<Option<Range<usize>>>> {
        pairs.iter().map(|&(s, e)| vec![Some(s..e)]).collect()
    };
    // An iterator steps over the `é` after an empty match.
    assert!(!explains("x*", "é", &one(&[(0, 0), (1, 1), (2, 2)])));
    let ours = Pair::new("x*").expect("valid");
    let ours = crate::api::Api::captures_iter(&ours, "é".as_bytes());
    assert_eq!(ours, one(&[(0, 0), (2, 2)]));
    // Every match must be the prediction's.
    let text = "βxβ";
    let re2 = Re2::new(r"\p{Latin}*").expect("valid");
    let predicted = super::re2_matches(
        Unicode16::new(r"\p{Latin}*", &options)
            .regex()
            .unwrap_or(&re2),
        text.as_bytes(),
        false,
    );
    assert_eq!(predicted, one(&[(0, 0), (2, 3), (5, 5)]));
    assert!(explains(r"\p{Latin}*", text, &predicted));
    let bad = one(&[(0, 0), (0, 5), (5, 5)]);
    assert!(!explains(r"\p{Latin}*", text, &bad));
    assert!(!explains(r"\p{Latin}*", text, &one(&[(0, 0), (2, 3)])));
    let stepping = one(&[(0, 0), (1, 1), (2, 3), (4, 4), (5, 5)]);
    assert!(!explains(r"\p{Latin}*", text, &stepping));
    // Every group must match too.
    let pattern = r"(\p{Latin}*)";
    let mut groups: Vec<_> = predicted.iter().map(|m| vec![m[0].clone(); 2]).collect();
    assert!(explains(pattern, text, &groups));
    groups[0][1] = Some(0..5);
    assert!(!explains(pattern, text, &groups));
    // The `&str` type steps the same way.
    let unicode = Unicode16::new("x*", &options);
    let subject = Subject {
        pattern: "x*",
        text: "é".as_bytes(),
        options: &options,
        string: true,
        unicode: &unicode,
        go: &Go::silent("x*", &options),
    };
    let re2 = Re2::new("x*").expect("valid");
    let found = one(&[(0, 0), (1, 1), (2, 2)]);
    assert!(!subject.explains_iter(&re2, usize::MAX, &found));
}

/// Builds the spans of one match from a (start, end) pair for each group.
fn one_match(pairs: &[(usize, usize)]) -> Vec<Option<Range<usize>>> {
    pairs.iter().map(|&(start, end)| Some(start..end)).collect()
}

/// Checks all capture ranges reported for the proposed match.
fn explains_both(
    pattern: &str,
    text: &str,
    string: bool,
    range: Range<usize>,
    found: &[(usize, usize)],
) -> bool {
    let options = Options::default();
    let re2 = Re2::new(pattern).expect("valid");
    let unicode = Unicode16::new(pattern, &options);
    let subject = Subject {
        pattern,
        text: text.as_bytes(),
        options: &options,
        string,
        unicode: &unicode,
        go: &Go::silent(pattern, &options),
    };
    let found = (!found.is_empty()).then(|| one_match(found));
    subject.explains(&re2, (range, Anchor::Both), usize::MAX, found.as_ref())
}

#[test]
fn full_match_uses_assertion_context() {
    // The rewrite needs the word character after the range for the boundary.
    let (pattern, text) = (r"\pL\b", "\u{1C89}a");
    let rewrite = Unicode16::new(pattern, &Options::default());
    let rewrite = rewrite.regex().expect("the rewrite expands `\\pL`");
    let both = re2_oracle::Anchor::Both;
    assert_eq!(
        rewrite.match_spans(text.as_bytes(), 0, 3, both),
        Some(one_match(&[(0, 3)]))
    );
    assert_eq!(rewrite.match_spans(&text.as_bytes()[..3], 0, 3, both), None);
    let ours = Pair::new(pattern).expect("valid");
    let ours = ours.match_range(text.as_bytes(), 0..3, Anchor::Both);
    assert_eq!(ours, Some(0..3));
    for string in [false, true] {
        assert!(explains_both(pattern, text, string, 0..3, &[(0, 3)]));
        assert!(!explains_both(pattern, text, string, 0..3, &[]));
    }
    // A truncated input would introduce a spurious end inside a character.
    let (pattern, text) = ("$", "x\u{3B2}");
    let re2 = Re2::new(pattern).expect("valid");
    assert_eq!(
        re2.match_spans(&text.as_bytes()[..2], 2, 2, both),
        Some(one_match(&[(2, 2)]))
    );
    let ours = Pair::new(pattern).expect("valid");
    let ours = ours.match_range(text.as_bytes(), 2..2, Anchor::Both);
    assert_eq!(ours, None);
    assert_eq!(re2.match_spans(text.as_bytes(), 2, 2, both), None);
    for string in [false, true] {
        assert!(!explains_both(pattern, text, string, 2..2, &[(2, 2)]));
    }
}
