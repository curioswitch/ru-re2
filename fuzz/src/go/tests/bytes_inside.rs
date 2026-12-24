// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! Check that byte searches retain empty matches inside UTF-8 characters.
//! Go can only find the next match on a character boundary.

use std::ops::Range;

use super::spans;
use crate::api::{Api, Spans};
use crate::compare::{Subject, re2_matches};
use crate::go::Go;
use crate::input::{Anchor, Options};
use crate::replace::replace_matches;
use crate::unicode::Unicode16;
use re2_oracle::{Anchor as Re2Anchor, Regex as Re2};

const REWRITE: &[u8] = br"<\0>";

/// Calls `check` with RE2 and the subject of `pattern` and `text`. The
/// subject is of the `&str` type if `string` is true. Go supplies the
/// answers.
fn with_subject<T>(
    pattern: &str,
    text: &str,
    string: bool,
    check: impl FnOnce(&Re2, &Subject<'_>) -> T,
) -> T {
    let options = Options::default();
    let re2 = Re2::new(pattern).expect("valid");
    let unicode = Unicode16::new(pattern, &options);
    let go = Go::new(pattern, &options);
    let subject = Subject {
        pattern,
        text: text.as_bytes(),
        options: &options,
        string,
        unicode: &unicode,
        go: &go,
    };
    check(&re2, &subject)
}

fn whole(text: &str) -> (Range<usize>, Anchor) {
    (0..text.len(), Anchor::Unanchored)
}

type Pair = (usize, usize);

/// `\B` holds between the two bytes of a character that is not a word
/// character. RE2 matches there. Go gives the next match on a character
/// boundary, or none.
const SEARCHES: [(&str, Pair, Option<Pair>); 3] = [
    ("xéx", (2, 2), None),
    ("bǆaa", (2, 2), Some((4, 4))),
    ("aéa", (2, 2), None),
];

#[test]
fn bytes_search_takes_no_rune_answer() {
    for (text, (start, end), go) in SEARCHES {
        let theirs = Re2::new(r"\B").expect("valid").match_spans(
            text.as_bytes(),
            0,
            text.len(),
            Re2Anchor::Unanchored,
        );
        assert_eq!(theirs, Some(spans(&[(start, end)])), "{text}");
        let go = go.map(|pair| spans(&[pair]));
        let answer = Go::new(r"\B", &Options::default()).search(
            text.as_bytes(),
            0..text.len(),
            Anchor::Unanchored,
        );
        assert_eq!(answer.as_ref(), Some(&go), "{text}");
        for width in [1, usize::MAX] {
            let explains = |string| {
                with_subject(r"\B", text, string, |re2, subject| {
                    subject.explains(re2, whole(text), width, go.as_ref())
                })
            };
            assert!(!explains(false), "bytes {text} {width}");
            // The `&str` type never reports a position inside a character.
            assert!(explains(true), "&str {text} {width}");
        }
    }
}

#[test]
fn bytes_iteration_takes_no_rune_answer() {
    let text = "bǆaa";
    let go: Vec<Spans> = vec![spans(&[(4, 4)])];
    let answer = Go::new(r"\B", &Options::default()).matches(text.as_bytes());
    assert_eq!(answer.as_ref(), Some(&go));
    let theirs = with_subject(r"\B", text, false, |re2, subject| {
        assert!(!subject.explains_iter(re2, usize::MAX, &go));
        re2_matches(re2, subject.text, false)
    });
    assert_eq!(theirs, vec![spans(&[(2, 2)]), spans(&[(4, 4)])]);
    with_subject(r"\B", text, true, |re2, subject| {
        assert!(subject.explains_iter(re2, usize::MAX, &go));
    });
}

#[test]
fn bytes_set_takes_no_rune_answer() {
    for (text, _, go) in SEARCHES {
        // RE2 matches each text at a position inside a character.
        let matched = go.is_some();
        for (string, accepted) in [(false, matched), (true, true)] {
            let explains = with_subject(r"\B", text, string, |re2, subject| {
                subject.explains_match(re2, Anchor::Unanchored, matched)
            });
            assert_eq!(explains, accepted, "{text} &str={string}");
        }
    }
}

#[test]
fn bytes_replace_takes_no_rune_answer() {
    for (text, _, _) in SEARCHES {
        let go = Go::new(r"\B", &Options::default());
        let first = go.search(text.as_bytes(), 0..text.len(), Anchor::Unanchored);
        let first = first.expect("Go answers");
        let all = go.matches(text.as_bytes()).expect("Go answers");
        let output = |matches| replace_matches(text.as_bytes(), REWRITE, matches);
        let replaced = output(first.as_slice()).expect("in order");
        let global = output(&all).expect("in order");
        for (string, accepted) in [(false, false), (true, true)] {
            with_subject(r"\B", text, string, |re2, subject| {
                let one = (&first, usize::MAX);
                let explains = subject.explains_replace(re2, REWRITE, &replaced, one);
                assert_eq!(explains, accepted, "{text} &str={string}");
                let every = (all.as_slice(), usize::MAX);
                let output = (global.as_slice(), all.len());
                let explains = subject.explains_global_replace(re2, REWRITE, output, every);
                assert_eq!(explains, accepted, "{text} &str={string}");
            });
        }
    }
}

/// Ours may be neither RE2's answer nor Go's, if it is Go's answer plus the
/// empty matches inside a character that RE2 finds. Exactly those answers
/// are accepted, in an iteration and a search.
#[test]
fn bytes_takes_go_with_the_matches_inside() {
    // RE2 takes the first `a`. `\B` holds inside the `é`.
    let (pattern, text) = (r"((?:^*|a*)*)(?:^|\B)", "aaéb");
    let twice = |pairs: &[Pair]| -> Vec<Spans> {
        let both = |&pair: &Pair| spans(&[pair, pair]);
        pairs.iter().map(both).collect()
    };
    with_subject(pattern, text, false, |re2, subject| {
        let theirs = re2.match_spans(subject.text, 0, text.len(), Re2Anchor::Unanchored);
        assert_eq!(theirs, Some(spans(&[(0, 1), (0, 1)])));
        let ours = ru_re2_test::Pair::new(pattern).expect("valid");
        let found = ours.captures_iter(subject.text);
        assert_eq!(found, twice(&[(0, 0), (1, 1), (3, 3)]));
        let go = twice(&[(0, 0), (1, 1)]);
        assert_eq!(subject.go.matches(subject.text).as_ref(), Some(&go));
        assert_ne!(re2_matches(re2, subject.text, false), found);
        let explains = |found: &[Spans]| subject.explains_iter(re2, 2, found);
        assert!(explains(&found));
        // These must be rejected: Go's own matches, which miss the one inside
        // the character, and any wrong match or wrong group.
        assert!(!explains(&go));
        assert!(!explains(&twice(&[(0, 0), (3, 3)])));
        assert!(!explains(&twice(&[(0, 0), (1, 2), (3, 3)])));
        for at in 0..found.len() {
            let mut wrong = found.clone();
            wrong[at][1] = Some(0..1);
            assert!(!explains(&wrong), "{at}");
        }
    });
    // No position inside a character can match here, so Go's matches alone
    // are the answer.
    with_subject("a", "aé", false, |re2, subject| {
        assert_eq!(subject.go_matches(re2), subject.go.matches(subject.text));
    });
    // A search that matches inside a character.
    with_subject(r"(?:(?:()|a)*)*?\B", "xé", false, |re2, subject| {
        let (range, anchor) = whole("xé");
        let inside = Some(vec![Some(2..2), None]);
        assert_eq!(subject.go_search(re2, &range, anchor), Some(inside));
        let explains = |found| subject.explains(re2, whole("xé"), 2, Some(&found));
        // The lazy outer loop leaves the group unset. A fabricated empty
        // capture at the right offset still changes the result.
        let ours = ru_re2_test::Pair::new(subject.pattern).unwrap();
        let actual = ours.captures(subject.text).unwrap();
        assert_eq!(actual, [Some(2..2), None]);
        assert!(explains(actual));
        assert!(!explains(vec![Some(2..2), Some(2..2)]));
        assert!(!explains(vec![Some(2..2), Some(0..1)]));
        assert!(!explains(vec![Some(3..3), None]));
    });
}

/// Go's matches plus those inside a character equal RE2's, where RE2 and Go
/// agree.
#[test]
fn go_advances_by_character_after_an_empty_match() {
    for pattern in [
        "x*", r"\B", "(?:)", "(a)|", "a*", "a??", r"\b|\B", "é|", "é*", r"(\W)??", "(?m)^|$",
        "a|é", "$",
    ] {
        for text in [
            "", "é", "aéa", "éé", "xéxx", "日本a", "a日", "bǆaa", "é a é", "\n日\n",
        ] {
            with_subject(pattern, text, false, |re2, subject| {
                let expected = re2_matches(re2, subject.text, false);
                assert_eq!(subject.go_matches(re2), Some(expected), "{pattern} {text}");
            });
        }
    }
}
