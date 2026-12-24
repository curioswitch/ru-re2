// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! Tests of verdicts, of abstentions, of cases where ru-re2 gives Go's answer
//! and not RE2's, of the pinned Go version, and of thread safety.

use super::{DEFAULT, go, s, search};
use crate::{Abstain, Anchor, Options, Regex};

#[test]
fn abstains() {
    let regex = go("a", DEFAULT);
    assert_eq!(
        regex.match_spans(b"\xffa", 0, 2, Anchor::Unanchored),
        Err(Abstain)
    );
    assert_eq!(regex.find_iter(b"\xffa"), Err(Abstain));
    assert_eq!(
        regex.match_spans("é".as_bytes(), 1, 2, Anchor::Unanchored),
        Err(Abstain)
    );
    // An unterminated \Q swallows the \z that Anchor::Both appends.
    assert_eq!(
        go(r"\Qa", DEFAULT).match_spans(b"a", 0, 1, Anchor::Both),
        Err(Abstain)
    );
    let start = go(r"\Qa", DEFAULT).match_spans(b"a", 0, 1, Anchor::Start);
    assert_eq!(start, Ok(Some(vec![s(0..1)])));
    // Go has no context after endpos. Only Both can do without it.
    for anchor in [Anchor::Unanchored, Anchor::Start] {
        assert_eq!(regex.match_spans(b"ab", 0, 1, anchor), Err(Abstain));
    }
    assert_eq!(
        regex.match_spans(b"ab", 0, 1, Anchor::Both),
        Ok(Some(vec![s(0..1)]))
    );
}

#[test]
fn never_nl_has_verdicts_but_no_searches() {
    let never_nl = Options {
        never_nl: true,
        ..DEFAULT
    };
    let regex = Regex::with_options(b"a", &never_nl).expect("a verdict");
    assert_eq!(
        regex.match_spans(b"a", 0, 1, Anchor::Unanchored),
        Err(Abstain)
    );
    assert_eq!(regex.find_iter(b"a"), Err(Abstain));
    assert_eq!(regex.number_of_capturing_groups(), Ok(0));
    // never_nl does not change RE2's verdict: Go's stands.
    for pattern in [r"\C", "(?P<é>a)", "a{1000000000}"] {
        assert!(
            Regex::with_options(pattern.as_bytes(), &never_nl).is_err(),
            "{pattern}"
        );
    }
}

#[test]
fn verdicts() {
    // Both accept a duplicate name, and name both groups.
    let duplicate = Regex::new(r"(?P<n>a)(?P<n>b)").expect("Go accepts it");
    let names = duplicate.capturing_group_names().unwrap();
    assert_eq!(names, [(1, "n".to_owned()), (2, "n".to_owned())]);
    // Both reject an unclosed group.
    assert!(Regex::new(r"(a").is_err());
    // Go rejects \C, a non-ASCII name and a count too large to parse; RE2
    // accepts them.
    for pattern in [r"a\Cb", "(?P<名>a)", "a{1000000000}"] {
        assert!(Regex::new(pattern).is_err(), "{pattern}");
    }
}

#[test]
fn both_answers_on_the_cut_text() {
    // RE2 sees the 'b' after endpos. Go answers for "a" alone.
    search(
        r"a\b",
        DEFAULT,
        "ab",
        0..1,
        Anchor::Both,
        Some(vec![s(0..1)]),
    );
    search(
        r"a$",
        DEFAULT,
        "ab",
        0..1,
        Anchor::Both,
        Some(vec![s(0..1)]),
    );
}

#[test]
fn nullable_loop_priority() {
    // The cases in tests/integration/nullable.rs. Go's answer is
    // the one ru-re2 gives, and RE2's differs.
    let expected = Some(vec![s(0..0), s(0..0)]);
    search(
        r"((?:^*|a*)*)",
        DEFAULT,
        "ab",
        0..2,
        Anchor::Unanchored,
        expected,
    );
    search(
        r"(?:(?:^|a)*)+?",
        DEFAULT,
        "ab",
        0..2,
        Anchor::Unanchored,
        Some(vec![s(0..0)]),
    );
    let expected = Some(vec![s(0..4), s(2..3)]);
    search(
        r"x((?:a??)*?)+y",
        DEFAULT,
        "xaay",
        0..4,
        Anchor::Unanchored,
        expected,
    );
}

#[test]
fn groups_repeated_zero_times() {
    // Go counts the group under {0} and keeps its name, as RE2 and ru-re2 do.
    let regex = go(r"(?P<n>a){0}(b)", DEFAULT);
    assert_eq!(regex.number_of_capturing_groups(), Ok(2));
    assert_eq!(regex.capturing_group_names(), Ok(vec![(1, "n".to_owned())]));
    let expected = Some(vec![s(0..1), None, s(0..1)]);
    search(
        r"(?P<n>a){0}(b)",
        DEFAULT,
        "b",
        0..1,
        Anchor::Unanchored,
        expected,
    );
    assert_eq!(
        go(r"(?:(a){0})", DEFAULT).number_of_capturing_groups(),
        Ok(1)
    );
}

#[test]
fn version_is_pinned() {
    let version = crate::version();
    assert!(version.starts_with("go1.27"), "{version}");
    assert!(version.ends_with(" unicode 17.0.0"), "{version}");
}

#[test]
fn threads() {
    let regex = go(r"(a+)(b)", DEFAULT);
    std::thread::scope(|scope| {
        for _ in 0..8 {
            scope.spawn(|| {
                for _ in 0..10_000 {
                    assert_eq!(
                        regex.match_spans(b"xaab", 0, 4, Anchor::Unanchored),
                        Ok(Some(vec![s(1..4), s(1..3), s(3..4)]))
                    );
                }
            });
        }
    });
}
