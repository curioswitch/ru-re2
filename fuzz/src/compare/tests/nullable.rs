// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! Check repetitions that can match the empty string. When Go abstains,
//! require the earliest start, an RE2 match for the entire span, and
//! captures from a search that actually entered a nullable loop.

use ru_re2_test::BuildPair;
use std::ops::Range;

use crate::api::{Api, Spans, Str};
use crate::compare::{Subject, groups, re2_matches, same_groups};
use crate::go::Go;
use crate::input::{Anchor, Options};
use crate::oracle::{re2_anchor, re2_compile};
use crate::unicode::Unicode16;
use crate::{configure, differences};

const DEFAULT: Options = Options {
    case_insensitive: false,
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
const NEVER_NL: Options = Options {
    never_nl: true,
    ..DEFAULT
};
const NEVER_CAPTURE: Options = Options {
    never_capture: true,
    ..DEFAULT
};

/// A group's span. It is unset if it ends before it starts.
type Pair = (usize, usize);
/// One search case with expected results for both engines.
type Differing<S = &'static str, A = &'static [Pair]> = (S, S, Anchor, A, A);
const UNSET: Pair = (1, 0);

fn spans(pairs: &[Pair]) -> Spans {
    let span = |&(start, end): &Pair| (start <= end).then_some(start..end);
    pairs.iter().map(span).collect()
}

/// Capture ranges from both engines, truncated to the comparison width.
struct Searched<'a> {
    pattern: &'a str,
    options: &'a Options,
    text: &'a [u8],
    search: (Range<usize>, Anchor),
    string: bool,
    width: usize,
    re2: Option<Spans>,
    ours: Option<Spans>,
}

impl<'a> Searched<'a> {
    fn new(
        (pattern, options): (&'a str, &'a Options),
        (text, range, anchor): (&'a [u8], Range<usize>, Anchor),
        string: bool,
    ) -> Self {
        let unicode = Unicode16::new(pattern, options);
        let re2 = re2_compile(&unicode).expect("RE2 compiles the pattern");
        let mut builder = ru_re2::bytes::RegexBuilder::new(pattern);
        let regex = configure!(&mut builder, options, latin1)
            .build_pair()
            .expect("valid");
        let ours = regex.captures_range(text, range.clone(), anchor);
        let count = regex.groups();
        let width = same_groups(re2.number_of_capturing_groups(), count, options);
        let width = width.expect("the group counts are explained");
        let answer = re2.match_spans(text, range.start, range.end, re2_anchor(anchor));
        Self {
            pattern,
            options,
            text,
            search: (range, anchor),
            string,
            width,
            re2: groups(answer, width),
            ours: groups(ours, width),
        }
    }

    /// Checks a proposed result against Go before applying the loop rule.
    fn explains(&self, found: Option<&Spans>) -> bool {
        with_subject(self.pattern, *self.options, self.text, self.string, |s| {
            let re2 = re2_compile(s.unicode).expect("valid");
            s.explains(&re2, self.search.clone(), self.width, found)
        })
    }
}

fn with_subject<T>(
    pattern: &str,
    options: Options,
    text: &[u8],
    string: bool,
    check: impl FnOnce(&Subject<'_>) -> T,
) -> T {
    let unicode = Unicode16::new(pattern, &options);
    check(&Subject {
        pattern,
        text,
        options: &options,
        string,
        unicode: &unicode,
        go: &Go::new(pattern, &options),
    })
}

/// Full-input searches from the comparison with Go and minimized fuzz cases.
const GO_DECIDES: [Differing; 12] = [
    (
        r"(?:(?:^|a)*)+?",
        "ab",
        Anchor::Unanchored,
        &[(0, 1)],
        &[(0, 0)],
    ),
    (
        r"((?:^*|a*)*)",
        "ab",
        Anchor::Unanchored,
        &[(0, 1); 2],
        &[(0, 0); 2],
    ),
    (
        r"((?:\B*|a*)*)",
        "ab",
        Anchor::Unanchored,
        &[(0, 1); 2],
        &[(0, 0); 2],
    ),
    (
        r"((?:()*|a*)*)",
        "ab",
        Anchor::Unanchored,
        &[(0, 1), (0, 1), (0, 0)],
        &[(0, 0); 3],
    ),
    (
        r"(?:(x)*?(?:^*|.*?)+)*",
        "ab",
        Anchor::Unanchored,
        &[(0, 1), UNSET],
        &[(0, 0), UNSET],
    ),
    (
        r"(?:(?:()|a)*)*?",
        "a",
        Anchor::Both,
        &[(0, 1), (0, 0)],
        &[(0, 1), UNSET],
    ),
    // RE2 merges the nested repetitions, or coalesces the run of them.
    (
        "((?:a??)*?)+",
        "aa",
        Anchor::Both,
        &[(0, 2); 2],
        &[(0, 2), (1, 2)],
    ),
    (
        "x((?:a??)*?)+y",
        "xaay",
        Anchor::Unanchored,
        &[(0, 4), (1, 3)],
        &[(0, 4), (2, 3)],
    ),
    (
        "(a??(?U)*)+",
        "aa",
        Anchor::Both,
        &[(0, 2); 2],
        &[(0, 2), (1, 2)],
    ),
    (
        "(?U:((?:(a)?)+)*)",
        "aa",
        Anchor::Both,
        &[(0, 2), (0, 2), (1, 2)],
        &[(0, 2), (1, 2), (1, 2)],
    ),
    (
        "((((?U:a*a{0,})))){2,}",
        "aa",
        Anchor::Both,
        &[(0, 2); 4],
        &[(0, 2), (1, 2), (1, 2), (1, 2)],
    ),
    (
        "((?:((x)?a)+?)??)+",
        "aa",
        Anchor::Both,
        &[(0, 2), (0, 2), (1, 2), UNSET],
        &[(0, 2), (1, 2), (1, 2), UNSET],
    ),
];

/// Require agreement with Go on every capture, including under `never_nl`
/// when the input contains no newline.
#[test]
fn go_decides_where_it_answers() {
    for (pattern, text, anchor, re2, ours) in GO_DECIDES {
        for (options, string) in [(DEFAULT, false), (DEFAULT, true), (NEVER_NL, false)] {
            let search = (text.as_bytes(), 0..text.len(), anchor);
            let searched = Searched::new((pattern, &options), search, string);
            assert_eq!(searched.re2, Some(spans(re2)), "{pattern}");
            assert_eq!(searched.ours, Some(spans(ours)), "{pattern}");
            assert!(
                searched.explains(searched.ours.as_ref()),
                "{pattern} {string}"
            );
            let mut wrong = spans(ours);
            let last = wrong.len() - 1;
            wrong[last] = if last == 0 { Some(0..2) } else { Some(1..1) };
            assert!(!searched.explains(Some(&wrong)), "{pattern} {string}");
            assert!(!searched.explains(None), "{pattern} {string}");
        }
    }
}

#[test]
fn partial_search_keeps_the_priority_and_groups_of_the_matching_branch() {
    for anchor in [Anchor::Unanchored, Anchor::Start] {
        let search = (b"ab!".as_slice(), 0..2, anchor);
        let captured = Searched::new(("a(b)|z(?:a?)*", &DEFAULT), search.clone(), true);
        assert_eq!(captured.ours, Some(spans(&[(0, 2), (1, 2)])));
        assert!(!captured.explains(Some(&spans(&[(0, 2), (0, 1)]))));
        assert!(!captured.explains(Some(&spans(&[(0, 2), UNSET]))));

        let alternatives = Searched::new(("ab|a|z(?:a?)*", &DEFAULT), search, false);
        assert_eq!(alternatives.ours, Some(spans(&[(0, 2)])));
        assert!(!alternatives.explains(Some(&spans(&[(0, 1)]))));
    }
}

#[test]
fn bounded_full_match_rejects_a_prefix_when_go_abstains() {
    let search = (b"a b\xFF".as_slice(), 0..1, Anchor::Both);
    let searched = Searched::new((r"((?:(^)*|(.)*)*)$", &DEFAULT), search, false);
    assert_eq!(searched.re2, None);
    assert_eq!(searched.ours, None);
    let prefix = spans(&[(0, 1), (0, 1), UNSET, (0, 1)]);
    assert!(!searched.explains(Some(&prefix)));
}

#[test]
fn partial_search_keeps_assertion_context() {
    for pattern in [r"a\b", r"a\B", "a$", r"a\z"] {
        for anchor in [Anchor::Unanchored, Anchor::Start, Anchor::Both] {
            let search = (b"ab".as_slice(), 0..1, anchor);
            let searched = Searched::new((pattern, &DEFAULT), search, true);
            let cut = (pattern != r"a\B").then(|| spans(&[(0, 1)]));
            assert_ne!(searched.ours, cut, "{pattern}");
            assert!(!searched.explains(cut.as_ref()), "{pattern}");
        }
    }
}

#[test]
fn unrelated_loop_cannot_excuse_an_invalid_capture_without_go() {
    // The final invalid byte makes Go abstain even on a whole-text search.
    let text = b"ab\xff";
    let pattern = r"a(b)|z(?:a?)*";
    let search = (text.as_slice(), 0..text.len(), Anchor::Unanchored);
    let searched = Searched::new((pattern, &DEFAULT), search, false);
    assert_eq!(searched.re2, Some(spans(&[(0, 2), (1, 2)])));
    // The original branch also agrees with the marked VM. That alone
    // cannot justify an exception unless the loop participated.
    assert!(!searched.explains(searched.ours.as_ref()));
    for wrong in [spans(&[(0, 2), (0, 1)]), spans(&[(0, 2), UNSET])] {
        with_subject(pattern, DEFAULT, text, false, |subject| {
            let re2 = re2_compile(subject.unicode).unwrap();
            assert!(!subject.explains_iter(&re2, 2, std::slice::from_ref(&wrong)));
        });
        assert!(!searched.explains(Some(&wrong)));
    }
}

#[test]
fn loop_markers_track_the_selected_branch_and_preserve_group_numbers() {
    let pattern = r"(a){0}(b)|z(?P<n>c?)*|x(d?)*";
    let mut marked =
        differences::nullable_loop_priority(pattern, &DEFAULT, Anchor::Unanchored).unwrap();
    for (text, selected) in [("b", false), ("zcc", true), ("x", true), ("b", false)] {
        let expected = Searched::new(
            (pattern, &DEFAULT),
            (text.as_bytes(), 0..text.len(), Anchor::Unanchored),
            false,
        );
        assert_eq!(
            marked.search(text.as_bytes(), 0..text.len(), false),
            Some((expected.ours.unwrap(), selected)),
            "{text:?}",
        );
    }
}

#[test]
fn participating_loop_still_requires_its_own_captures() {
    let text = b"xaay\xff";
    let pattern = r"x((?:a??)*?)+y";
    let search = (text.as_slice(), 0..text.len(), Anchor::Unanchored);
    let searched = Searched::new((pattern, &DEFAULT), search, false);
    assert_eq!(searched.re2, Some(spans(&[(0, 4), (1, 3)])));
    assert_eq!(searched.ours, Some(spans(&[(0, 4), (2, 3)])));
    assert!(searched.explains(searched.ours.as_ref()));
    assert!(!searched.explains(Some(&spans(&[(0, 4), (0, 1)]))));
    assert!(!searched.explains(Some(&spans(&[(0, 4), UNSET]))));
}

/// An impossible class in a lazy loop must not change capture priority
/// (rust-lang/regex#1432), even when the extra byte makes Go abstain.
#[test]
fn empty_class_in_lazy_loop() {
    let pattern = r"((([^\x00-\x{10FFFF}])?a)*?)+";
    let expected = Some(spans(&[(0, 2), (0, 2), (1, 2), UNSET]));
    let wrong = spans(&[(0, 2), (1, 2), (1, 2), UNSET]);
    for string in [false, true] {
        let search = (b"aa".as_slice(), 0..2, Anchor::Both);
        let searched = Searched::new((pattern, &DEFAULT), search, string);
        assert_eq!(searched.re2, expected);
        assert_eq!(searched.ours, expected);
        assert!(!searched.explains(Some(&wrong)));
    }
    let search = (b"aa\xFF".as_slice(), 0..2, Anchor::Both);
    assert_eq!(
        Searched::new((pattern, &DEFAULT), search, false).ours,
        expected
    );
}

/// A case where Go abstains, with the expected ru-re2 result and a flag
/// indicating whether the string API can search the input.
type Silent = (
    &'static str,
    Options,
    (&'static [u8], Range<usize>, Anchor),
    bool,
    &'static [Pair],
);

#[test]
fn without_go_re2_must_accept_the_reported_span() {
    let folded = "\u{A7DC}\u{A7DC}x".as_bytes();
    let cases: [Silent; 7] = [
        // Go abstains for invalid UTF-8, a newline with `never_nl`, or a
        // shortened range that requires context after the end.
        (
            r"(?:(?:^|a)*)+?",
            DEFAULT,
            (b"ab\xFF", 0..3, Anchor::Unanchored),
            false,
            &[(0, 0)],
        ),
        (
            r"(?:(?:^|a)*)+?",
            NEVER_NL,
            (b"ab\n", 0..3, Anchor::Unanchored),
            true,
            &[(0, 0)],
        ),
        (
            r"((?:^*|a*)*)",
            DEFAULT,
            (b"abc", 0..2, Anchor::Unanchored),
            true,
            &[(0, 0); 2],
        ),
        // In Unicode 16.0.0 `ƛ` folds to U+A7DC, which RE2 does not
        // match.
        (
            "(?:(?:^|(?i:ƛ))*)+?(?i:ƛ)",
            DEFAULT,
            (folded, 0..6, Anchor::Start),
            true,
            &[(0, 3)],
        ),
        // `(y){0}` never matches.
        (
            r"(?:(x)*?(?:^*|a*?)+)*(y){0}",
            DEFAULT,
            (b"abc", 0..2, Anchor::Start),
            true,
            &[(0, 0), UNSET, UNSET],
        ),
        // Only group 0 is compared.
        (
            r"(?P<n>((?:^*|a*)*))",
            NEVER_CAPTURE,
            (b"abc", 0..2, Anchor::Start),
            true,
            &[(0, 0)],
        ),
        (
            r"(?:(?:()|a)*)*?b",
            DEFAULT,
            (b"ab\xFF", 0..3, Anchor::Start),
            false,
            &[(0, 2), UNSET],
        ),
    ];
    for (pattern, options, search, utf8, ours) in cases {
        let (text, range, anchor) = search.clone();
        let go = Go::new(pattern, &options).search(text, range, anchor);
        assert_eq!(go, None, "{pattern}");
        for string in [false, true] {
            if string && !utf8 {
                continue;
            }
            let searched = Searched::new((pattern, &options), search.clone(), string);
            assert_eq!(searched.ours, Some(spans(ours)), "{pattern} {string}");
            assert_ne!(searched.re2, searched.ours, "{pattern} {string}");
            assert!(
                searched.explains(searched.ours.as_ref()),
                "{pattern} {string}"
            );
            assert!(!searched.explains(None), "{pattern} {string}");
            let mut elsewhere = spans(ours);
            elsewhere[0] = Some(1..2);
            assert!(!searched.explains(Some(&elsewhere)), "{pattern} {string}");
        }
    }
    // RE2 matches from inside the `é`, and the `&str` type starts at
    // the next character.
    let (pattern, text) = (r"(?:(?:\b|a)*)+?", "éab".as_bytes());
    let ours = Str(ru_re2::Regex::new(pattern).expect("valid"));
    let found = Api::captures_at(&ours, text, 1);
    assert_eq!(found, Some(spans(&[(2, 2)])));
    let search = (text, 1..4, Anchor::Unanchored);
    let searched = Searched::new((pattern, &DEFAULT), search, true);
    assert!(searched.explains(found.as_ref()));
    assert!(!searched.explains(Some(&spans(&[(3, 3)]))));
    // The loop rule requires an operand that can match the empty string.
    let search = (b"ab\xFF".as_slice(), 0..3, Anchor::Unanchored);
    let searched = Searched::new(("(?:a+)*", &DEFAULT), search, false);
    assert!(!searched.explains(Some(&spans(&[(0, 0)]))));

    let search = (b"ab\xFF".as_slice(), 0..3, Anchor::Unanchored);
    let searched = Searched::new((r"((?:^*|a*)*)", &DEFAULT), search, false);
    assert!(!searched.explains(Some(&spans(&[(0, 0)]))));
    assert!(!searched.explains(Some(&spans(&[(0, 2), (0, 2)]))));
    assert!(!searched.explains(Some(&spans(&[(0, 0), (0, 1)]))));
    let search = (b"aa\xFF".as_slice(), 0..1, Anchor::Both);
    let searched = Searched::new((r"(?:^*|a*)*", &DEFAULT), search, false);
    assert!(!searched.explains(Some(&spans(&[(0, 2)]))));
    assert!(!searched.explains(Some(&spans(&[(0, 0)]))));
}

/// Check every span even after a different match end. A replacement must
/// use exactly those matches.
#[test]
fn without_go_iterating_and_replacing() {
    let (pattern, text, rewrite) = (
        r"(?:(x)*?(?:^*|a*?)+)*",
        b"aab\xFF".as_slice(),
        br"<\0|\1>".as_slice(),
    );
    with_subject(pattern, DEFAULT, text, false, |subject| {
        let re2 = re2_compile(subject.unicode).expect("valid");
        let ours = ru_re2_test::Pair::new(pattern).expect("valid");
        assert_eq!(subject.go.matches(text), None);
        let mut found = ours.captures_iter(text);
        assert_ne!(re2_matches(&re2, text, false), found);
        assert!(subject.explains_iter(&re2, 2, &found));
        assert!(!subject.explains_iter(&re2, 2, &found[..found.len() - 1]));
        assert!(!subject.explains_iter(&re2, 2, &found[1..]));
        assert!(!subject.explains_iter(&re2, 2, &[]));

        let first = groups(ours.captures(text), 2);
        let rewrite_ours = ours.rewrite(rewrite).expect("a rewrite");
        let replaced = ours.replace_first(text, &rewrite_ours);
        assert_ne!(re2.replace(text, rewrite).as_ref(), Some(&replaced));
        assert!(subject.explains_replace(&re2, rewrite, &replaced, (&first, 2)));
        assert!(!subject.explains_replace(&re2, rewrite, b"<>", (&first, 2)));

        let (all, count) = ours.replace_all(text, &rewrite_ours);
        let explains = |output: (&[u8], usize)| {
            subject.explains_global_replace(&re2, rewrite, output, (&found, 2))
        };
        assert!(explains((&all, count)));
        assert!(!explains((&all, count + 1)));
        assert!(!explains((b"<>", count)));
        assert_ne!(re2.global_replace(text, rewrite), (all, count));

        found[1][0] = Some(1..3);
        assert!(!subject.explains_iter(&re2, 2, &found));
    });
}

/// Suppressing an empty match at the previous end can change the next
/// start position. RE2 consumes the `a` after `x` while ru-re2 skips
/// an empty match there.
#[test]
fn without_go_a_discarded_match_counts() {
    let (pattern, text) = (r"x|(?:(?:|a)*)+?", b"xab\xFF".as_slice());
    with_subject(pattern, DEFAULT, text, false, |subject| {
        let re2 = re2_compile(subject.unicode).expect("valid");
        let ours = ru_re2_test::Pair::new(pattern).expect("valid");
        let found = ours.captures_iter(text);
        let theirs = re2_matches(&re2, text, false);
        assert_eq!(
            (&theirs[1], &found[1]),
            (&spans(&[(1, 2)]), &spans(&[(2, 2)]))
        );
        assert!(subject.explains_iter(&re2, 1, &found));
    });
    // No empty match can be discarded where the pattern cannot match an empty
    // string.
    with_subject(r"x|(?:|a)+b", DEFAULT, text, false, |subject| {
        let re2 = re2_compile(subject.unicode).expect("valid");
        assert_eq!(
            re2_matches(&re2, text, false),
            [spans(&[(0, 1)]), spans(&[(1, 3)])]
        );
        let late = [spans(&[(0, 1)]), spans(&[(2, 3)])];
        assert!(!subject.explains_iter(&re2, 1, &late));
        // The start is right, but the match needs the trailing b.
        let short = [spans(&[(0, 1)]), spans(&[(1, 2)])];
        assert!(!subject.explains_iter(&re2, 1, &short));
    });
}

#[test]
fn nullable_loops() {
    let looped = |pattern, options| {
        differences::nullable_loop_priority(pattern, options, Anchor::Unanchored).is_some()
    };
    for pattern in [
        "(?:^|a)*",
        "(?:a*)+",
        "(?:a?b?){3,}",
        "x(y(?:|a)+?)?",
        "(?U)(a??)*",
        r"a??\Q\E+",
        r"(?:(?:\b|[^\x00-\x{10FFFF}])a?)*",
    ] {
        assert!(looped(pattern, &DEFAULT), "{pattern}");
    }
    for pattern in [
        "a*b",
        "(?:a|b)*",
        "(?:a+)*",
        "a{0}",
        "x|^",
        "a*b*",
        "(?:a*b)*",
        "(?:^a?b)+",
        "(?:a?){3}",
        "(?:^|$)*",
        r"\(^|a\)*",
        r"\Q(?:|a)*\E",
        "[(?:|a)*]",
    ] {
        assert!(!looped(pattern, &DEFAULT), "{pattern}");
    }
    let literal = Options {
        literal: true,
        ..DEFAULT
    };
    assert!(!looped("(?:^|a)*", &literal));
    // `\n` matches nothing under `never_nl`, so the other branches of the
    // alternation decide.
    assert!(looped(r"(?:\n|a*)*", &NEVER_NL));
    assert!(!looped(r"(?:\n|a)*", &NEVER_NL));
    // This is RE2's syntax, which `regex` would read differently. The check
    // runs on ru-re2's translation of the pattern.
    assert!(looped(r"(?:\Q[[a]]\E|)*[[a]", &DEFAULT));
}

#[test]
fn posix_syntax_has_loops_and_the_longest_match_does_not() {
    let posix = Options {
        posix_syntax: true,
        ..DEFAULT
    };
    let longest = Options {
        longest_match: true,
        ..posix
    };
    let witness = |pattern: &str, options: &Options| {
        differences::nullable_loop_priority(pattern, options, Anchor::Unanchored)
    };
    // Operators stack without a group, and `^` is multi-line.
    let mut stacked = witness("a{0,2}*", &posix).expect("a nullable loop");
    let found = stacked.search(b"aaa", 0..3, false);
    assert_eq!(found, Some((vec![Some(0..3)], true)));
    let mut line = witness("(^|a)*b", &posix).expect("a nullable loop");
    let found = line.search(b"x\nb", 0..3, false);
    assert_eq!(found, Some((vec![Some(2..3), Some(2..2)], true)));
    // One operator over a character cannot match empty in its loop.
    assert!(witness("a**", &posix).is_none());
    assert!(witness("(^|a)*b", &longest).is_none());
}
