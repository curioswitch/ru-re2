// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! Tests the Unicode rules through the filters that the targets use. A
//! disagreement is excused if the rewrite applies a rule and ru-re2's answer
//! equals RE2's answer on the rewrite for the operation compared. It is not
//! excused otherwise.

use std::ops::Range;

use super::Unicode16;
use crate::compare::{Subject, on_boundaries, re2_matches};
use crate::go::Go;
use crate::input::{Anchor, Options};
use re2_oracle::{Anchor as Re2Anchor, Regex as Re2};
use ru_re2_test::Pair;

const FOLDED: Options = Options {
    case_insensitive: true,
    dot_nl: false,
    never_nl: false,
    literal: false,
    never_capture: false,
    posix_syntax: false,
    longest_match: false,
    latin1: false,
    perl_classes: false,
    word_boundary: false,
    one_line: false,
};

/// Builds the spans of one match from (start, end) pairs. The pair (1, 0)
/// gives `None`.
fn spans(pairs: &[(usize, usize)]) -> Vec<Option<Range<usize>>> {
    pairs
        .iter()
        .map(|&(start, end)| (start <= end).then_some(start..end))
        .collect()
}

/// Checks all capture spans for an unanchored search of the full input.
fn explains(
    pattern: &str,
    options: Options,
    text: &[u8],
    string: bool,
    found: &[(usize, usize)],
) -> bool {
    let re2 = Re2::with_options(pattern.as_bytes(), &crate::oracle::re2_options(&options));
    let re2 = re2.expect("RE2 compiles the pattern");
    let unicode = Unicode16::new(pattern, &options);
    let subject = Subject {
        pattern,
        text,
        options: &options,
        string,
        unicode: &unicode,
        go: &Go::silent(pattern, &options),
    };
    let found = (!found.is_empty()).then(|| spans(found));
    subject.explains(
        &re2,
        (0..text.len(), Anchor::Unanchored),
        usize::MAX,
        found.as_ref(),
    )
}

/// Checks the whole-match ranges returned by iteration.
fn explains_iter(pattern: &str, text: &str, string: bool, found: &[(usize, usize)]) -> bool {
    let re2 = Re2::new(pattern).expect("RE2 compiles the pattern");
    let options = Options::default();
    let unicode = Unicode16::new(pattern, &options);
    let subject = Subject {
        pattern,
        text: text.as_bytes(),
        options: &options,
        string,
        unicode: &unicode,
        go: &Go::silent(pattern, &options),
    };
    let found: Vec<_> = found.iter().map(|&pair| spans(&[pair])).collect();
    subject.explains_iter(&re2, usize::MAX, &found)
}

/// Checks set membership for one pattern and anchor.
fn explains_match(pattern: &str, text: &str, anchor: Anchor, matched: bool) -> bool {
    let re2 = Re2::new(pattern).expect("RE2 compiles the pattern");
    let options = Options::default();
    let unicode = Unicode16::new(pattern, &options);
    let subject = Subject {
        pattern,
        text: text.as_bytes(),
        options: &options,
        string: false,
        unicode: &unicode,
        go: &Go::silent(pattern, &options),
    };
    subject.explains_match(&re2, anchor, matched)
}

#[test]
fn rewrites_only_where_a_rule_applies() {
    let options = Options::default();
    let rewritten = |pattern, options: &Options| Unicode16::new(pattern, options).regex().is_some();
    assert!(rewritten(r"\pC", &options));
    assert!(rewritten(r"[^\P{C}]", &options));
    assert!(rewritten(r"\pL", &options));
    assert!(rewritten(r"\x{1C89}", &FOLDED));
    assert!(rewritten(r"(?i:\x{1C89})", &options));
    assert!(rewritten(r"(?i)k\x{1C89}", &options));
    // Nothing to substitute. These have no Unicode class, nothing folded, a
    // folded atom that Unicode 16.0.0 did not change, or the empty set,
    // which RE2 reads the same way.
    assert!(!rewritten(r"a.\d\w[[:alpha:]]", &options));
    assert!(!rewritten(r"\x{1C89}", &options));
    assert!(!rewritten(r"(?i)k", &options));
    assert!(!rewritten(r"\P{Any}", &options));
    // The literal option. The rewrite is escaped RE2 syntax, which RE2 reads
    // with Unicode 16.0.0 folding.
    let literal = Options {
        literal: true,
        ..FOLDED
    };
    let unicode = Unicode16::new("\u{1C89}.", &literal);
    let regex = unicode.regex().expect("rewritten");
    assert!(regex.is_match("\u{1C8A}."));
    assert!(!regex.is_match("\u{1C8A}x"));
}

#[test]
fn rewrites_keep_the_other_options() {
    // `^` and `$` are multi-line only under `posix_syntax` without `one_line`,
    // and `a|ab` finds `ab` only under `longest_match`.
    let posix = Options {
        posix_syntax: true,
        longest_match: true,
        ..FOLDED
    };
    let one_line = Options {
        one_line: true,
        ..posix
    };
    let text = "x\n\u{1C8A}b\n".as_bytes();
    let find = |options: &Options| {
        let unicode = Unicode16::new("^(\u{1C89}|[\u{1C89}]b)$|\u{1C89}|\u{1C89}b", options);
        let regex = unicode.regex().expect("rewritten");
        regex.match_spans(text, 0, text.len(), Re2Anchor::Unanchored)
    };
    assert_eq!(find(&posix), Some(spans(&[(2, 6), (2, 6)])));
    assert_eq!(find(&one_line), Some(spans(&[(2, 6), (1, 0)])));
}

#[test]
fn unassigned_code_points() {
    let options = Options::default();
    let rule = |pattern, text: &str, found: &[(usize, usize)]| {
        explains(pattern, options, text.as_bytes(), false, found)
            && explains(pattern, options, text.as_bytes(), true, found)
    };
    // Only ru-re2 matches U+0378, which is unassigned.
    assert!(rule(r"\pC", "\u{378}", &[(0, 2)]));
    assert!(rule(r"[^\P{C}]", "a\u{378}", &[(1, 3)]));
    // A match that ends before U+0378, in group 0 and group 1.
    assert!(rule(r"\PC*", "a\u{378}", &[(0, 1)]));
    assert!(rule(r"a(\PC*)", "a\u{378}", &[(0, 1), (1, 1)]));
    // The `search` target found this case in malformed UTF-8.
    let text = b"\xCD\xB8p\x9F\x94\x00";
    assert!(explains(r"\pC", options, text, false, &[(0, 2)]));
    // None of these is RE2's answer on the rewrite: a span past the code
    // point, a span before it, a group that differs, RE2's own answer, or no
    // match.
    assert!(!rule(r"\pC|b", "\u{378}bb", &[(0, 3)]));
    assert!(!rule(r"\pC|b", "\u{378}b", &[(2, 3)]));
    assert!(!rule(r"a(\PC*)", "a\u{378}", &[(0, 1), (1, 0)]));
    assert!(!rule(r"\pC", "\u{378}", &[]));
    assert!(!explains(r"\pC", options, text, false, &[(5, 6)]));
    // No C escape and nothing else substituted, so no rule applies.
    assert!(!rule(r"[\x00-\x1F]", "\u{378}", &[(0, 2)]));
}

#[test]
fn unicode_16_classes_and_case_folding() {
    let options = Options::default();
    let rule = |pattern, options: &Options, text: &str, found: &[(usize, usize)]| {
        explains(pattern, *options, text.as_bytes(), true, found)
    };
    // U+1C89 is new in Unicode 16.0.0, and so is its
    // lower case, U+1C8A.
    assert!(rule(r"\pL", &options, "\u{1C89}", &[(0, 3)]));
    assert!(rule(r"(?i)\x{1C89}", &options, "\u{1C8A}", &[(0, 3)]));
    assert!(rule(r"\x{1C89}", &FOLDED, "\u{1C8A}", &[(0, 3)]));
    assert!(rule("(?i:\u{1C8A})", &options, "\u{1C89}", &[(0, 3)]));
    // A match that starts earlier in ru-re2.
    assert!(rule(r"\pL+", &options, "\u{1C89}ab", &[(0, 5)]));
    // RE2's own answers, which the rewrite does not give.
    assert!(!rule(r"\pL", &options, "\u{1C89}", &[]));
    assert!(!rule(r"\pL+", &options, "\u{1C89}ab", &[(3, 5)]));
    assert!(!rule(r"(?i)\x{1C89}", &options, "\u{1C8A}", &[]));
    // Folding is off where the flag ends, so no rule applies to `\x{1C89}`.
    assert!(!rule(r"(?i:a)\x{1C89}", &options, "a\u{1C8A}", &[(0, 4)]));
    assert!(!rule(r"(?i)(?-i)\x{1C89}", &options, "\u{1C8A}", &[(0, 3)]));
    assert!(!rule(r"\x{1C89}", &options, "\u{1C8A}", &[(0, 3)]));
    // A fold that did not change, so no rule applies.
    assert!(!rule(r"(?i)k", &options, "x", &[(0, 1)]));
}

#[test]
fn unassigned_code_points_and_utf8_boundaries() {
    let options = Options::default();
    // RE2 on the original matches 1..3. RE2 on the rewrite matches 2..2,
    // which is inside U+0378. The `str_char_boundary` prediction from the
    // rewrite is 3..3, for the `&str` type only.
    let text = "x\u{378}\u{e9}x".as_bytes();
    assert!(explains(r"\PC?\B", options, text, true, &[(3, 3)]));
    assert!(!explains(r"\PC?\B", options, text, false, &[(3, 3)]));
    assert!(explains(r"\PC?\B", options, text, false, &[(2, 2)]));
    // The `str_char_boundary` prediction from RE2 on the original is 3..6.
    // That is no excuse, because ru-re2 means to read U+1C8A as a letter.
    let text = "x\u{e9}\u{1C8A}".as_bytes();
    let re2 = Re2::new(r"\PL?\B").expect("valid");
    let original = on_boundaries(&re2, text, 0..text.len());
    assert_eq!(original, Some(spans(&[(3, 6)])));
    assert!(!explains(r"\PL?\B", options, text, true, &[(3, 6)]));
    assert!(explains(r"\PL?\B", options, text, true, &[(3, 3)]));
}

#[test]
fn bounded_search_on_unicode_rewrite() {
    let options = Options::default();
    let pattern = r"\pL$";
    let re2 = Re2::new(pattern).expect("valid");
    let unicode = Unicode16::new(pattern, &options);
    let text = "\u{1C89}x".as_bytes();
    let subject = Subject {
        pattern,
        text,
        options: &options,
        string: true,
        unicode: &unicode,
        go: &Go::silent(pattern, &options),
    };
    let search = (0..3, Anchor::Both);
    let found = Some(spans(&[(0, 3)]));
    // The rewrite sees the following x, so the end assertion fails.
    assert!(!subject.explains(&re2, search.clone(), usize::MAX, found.as_ref()));
    assert!(subject.explains(&re2, search, usize::MAX, None));
}

#[test]
fn iterating() {
    // Every match is RE2's match on the rewrite.
    assert!(explains_iter(
        r"\pC",
        "a\u{378}\u{378}",
        false,
        &[(1, 3), (3, 5)]
    ));
    assert!(explains_iter(
        r"\pC|b",
        "b\u{378}",
        false,
        &[(0, 1), (1, 3)]
    ));
    let text = "\u{378}pp\0\0";
    assert!(explains_iter(
        r"\pC",
        text,
        false,
        &[(0, 2), (4, 5), (5, 6)]
    ));
    assert!(explains_iter(r"\pL", "a\u{1C89}", true, &[(0, 1), (1, 4)]));
    // These are not the rewrite's matches.
    assert!(!explains_iter(r"\pC|b", "b\u{378}", false, &[(0, 1)]));
    assert!(!explains_iter(r"\pC|b", "b\u{378}", false, &[(0, 2)]));
    assert!(!explains_iter(
        r"\pC|b",
        "b\u{378}",
        false,
        &[(0, 1), (2, 3)]
    ));
    assert!(!explains_iter(
        r"\pC",
        text,
        false,
        &[(1, 2), (4, 5), (5, 6)]
    ));
    assert!(!explains_iter(r"\pC", text, false, &[(0, 2), (4, 5)]));
    // Both types step over U+1C89, as RE2's loop on the rewrite does.
    let empty = |starts: &[usize]| starts.iter().map(|&at| (at, at)).collect::<Vec<_>>();
    let (every, boundaries) = (empty(&[0, 1, 2, 3, 4]), empty(&[0, 3, 4]));
    for string in [false, true] {
        assert!(!explains_iter(r"\PL*?", "\u{1C89}a", string, &every));
        assert!(explains_iter(r"\PL*?", "\u{1C89}a", string, &boundaries));
    }
    // No rule applies, so not even RE2's own matches are excused.
    assert!(!explains_iter(
        r"[\x00-\x7F]",
        text,
        false,
        &[(0, 2), (2, 3)]
    ));
    assert!(!explains_iter(
        r"[\x00-\x7F]",
        text,
        false,
        &[(2, 3), (3, 4), (4, 5), (5, 6)]
    ));
    // RE2's loop on the rewrite stops at 2..2, which is inside
    // U+0378. The `&str` type steps over it.
    let text = "x\u{378}\u{e9}x";
    let rewrite = Unicode16::new(r"\PC?\B", &Options::default());
    let rewrite = rewrite.regex().expect("rewritten");
    let whole: Vec<_> = re2_matches(rewrite, text.as_bytes(), false)
        .into_iter()
        .map(|spans| spans[0].clone())
        .collect();
    assert_eq!(whole, [Some(2..2), Some(3..3)]);
    assert!(explains_iter(r"\PC?\B", text, true, &[(3, 3)]));
    assert!(!explains_iter(r"\PC?\B", text, false, &[(3, 3)]));
    // The `bytes` type also reports 2..2.
    let bytes = [(2, 2), (3, 3)];
    let ours = Pair::new(r"\PC?\B").expect("valid");
    let found = ours.find_iter(text.as_bytes());
    assert!(found.map(|found| (found.start(), found.end())).eq(bytes));
    assert!(explains_iter(r"\PC?\B", text, false, &bytes));
    assert!(!explains_iter(r"\PC?\B", text, false, &bytes[..1]));
    // RE2's loop on the original matches only 1..3.
    let original = Re2::new(r"\PC?\B").expect("valid");
    let whole: Vec<_> = re2_matches(&original, text.as_bytes(), false)
        .into_iter()
        .map(|spans| spans[0].clone())
        .collect();
    assert_eq!(whole, [Some(1..3)]);
    assert!(!explains_iter(r"\PC?\B", text, true, &[(1, 3)]));
}

#[test]
fn set_membership() {
    // The set matched `\pC` alone, as RE2 does on the rewrite.
    assert!(explains_match(r"\pC", "a\u{378}", Anchor::Unanchored, true));
    assert!(!explains_match(
        r"\pC",
        "a\u{378}",
        Anchor::Unanchored,
        false
    ));
    assert!(explains_match(r"\pC", "\u{378}a", Anchor::Start, true));
    assert!(!explains_match(r"\pC", "\u{378}a", Anchor::Both, true));
    assert!(explains_match(r"\PL", "\u{1C89}", Anchor::Both, false));
    assert!(!explains_match(r"\PL", "\u{1C89}", Anchor::Both, true));
    // No rule applies, so not even RE2's own answer is excused.
    assert!(!explains_match(
        r"[\x00-\x7F]",
        "\u{378}",
        Anchor::Unanchored,
        true
    ));
    assert!(!explains_match(
        r"[\x00-\x7F]",
        "a",
        Anchor::Unanchored,
        true
    ));
}

#[test]
fn replacing() {
    // The `replace` target compares ru-re2's outputs with RE2's on the
    // rewrite. This case runs `GlobalReplace` and `Replace` of `\pC` on
    // "a\u{378}b\u{378}".
    let options = Options::default();
    let pattern = r"(\pC)";
    let re2 = Re2::new(pattern).expect("valid");
    let unicode = Unicode16::new(pattern, &options);
    let text = "a\u{378}b\u{378}".as_bytes();
    let subject = Subject {
        pattern,
        text,
        options: &options,
        string: false,
        unicode: &unicode,
        go: &Go::silent(pattern, &options),
    };
    let reference = subject.reference(&re2);
    assert!(reference.rewritten);
    let ours = Pair::new(pattern).expect("valid");
    let replaced = ours.replace_all(text, br"<\1>".as_slice()).into_owned();
    let expected = reference.regex.global_replace(text, br"<\1>");
    assert_eq!(expected.0, replaced);
    assert_eq!(expected.1, 2);
    assert_ne!(re2.global_replace(text, br"<\1>"), (replaced, 2));
    let first = ours.replacen(text, 1, br"<\1>".as_slice()).into_owned();
    assert_eq!(reference.regex.replace(text, br"<\1>"), Some(first));
    let spans = reference
        .regex
        .match_spans(text, 0, text.len(), Re2Anchor::Unanchored);
    assert_eq!(spans, Some(vec![Some(1..3), Some(1..3)]));
    // No rule applies, so the reference is RE2's own regex.
    let unicode = Unicode16::new("b", &options);
    let subject = Subject {
        unicode: &unicode,
        ..subject
    };
    assert!(!subject.reference(&re2).rewritten);
}

#[test]
fn str_reference_never_inside_a_character() {
    // The `&str` type never reports a position
    // inside a character, so the rewritten pattern alone cannot explain it.
    // Only the `str_char_boundary` prediction from it can.
    let options = Options::default();
    let text = "x\u{378}\u{e9}x";
    assert!(!explains(
        r"\PC?\B",
        options,
        text.as_bytes(),
        true,
        &[(2, 2)]
    ));
    assert!(!explains_iter(r"\PC?\B", text, true, &[(2, 2), (3, 3)]));
    // `\pC*` on two U+0378 over 1..4. RE2 on the rewrite matches 1..1, and
    // the prediction is 2..4.
    let pattern = r"\pC*";
    let re2 = Re2::new(pattern).expect("valid");
    let unicode = Unicode16::new(pattern, &options);
    let subject = Subject {
        pattern,
        text: "\u{378}\u{378}".as_bytes(),
        options: &options,
        string: true,
        unicode: &unicode,
        go: &Go::silent(pattern, &options),
    };
    let explains = |found: (usize, usize)| {
        let search = (1..4, Anchor::Unanchored);
        subject.explains(&re2, search, usize::MAX, Some(&spans(&[found])))
    };
    assert!(explains((2, 4)));
    assert!(!explains((1, 1)));
    assert!(!explains((2, 2)));
    // A set of the `&str` type. RE2 on the rewrite matches `\pC?\B` only
    // inside U+0378 of "x\u{378}x", where the prediction finds no match.
    let pattern = r"\pC?\B";
    let unicode = Unicode16::new(pattern, &options);
    let re2 = Re2::new(pattern).expect("valid");
    let subject = Subject {
        pattern,
        text: "x\u{378}x".as_bytes(),
        unicode: &unicode,
        ..subject
    };
    let reference = subject.reference(&re2);
    assert!(reference.rewritten);
    let text = subject.text;
    let found = reference
        .regex
        .match_spans(text, 0, text.len(), Re2Anchor::Unanchored);
    assert_eq!(found, Some(spans(&[(2, 2)])));
    assert!(!subject.explains_match(&re2, Anchor::Unanchored, true));
    assert!(subject.explains_match(&re2, Anchor::Unanchored, false));
}
