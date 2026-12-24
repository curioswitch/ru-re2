// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! Set construction, options and incremental updates.

use ru_re2::__re2::{self, Anchor, set_builder};
use ru_re2::{Error, RegexSet, RegexSetBuilder, bytes};

fn matches(set: &RegexSet, haystack: &str) -> Vec<usize> {
    set.matches(haystack).into_iter().collect()
}

#[test]
fn keeps_re2_patterns() {
    let set = RegexSet::new([r"[[a]]", r"\d+"]).unwrap();
    assert_eq!(set.patterns(), [r"[[a]]", r"\d+"]);
    assert_eq!(format!("{set:?}"), r#"RegexSet(["[[a]]", "\\d+"])"#);
    assert_eq!(set.len(), 2);
    assert_eq!(matches(&set, "[a] 1"), [0, 1]);
    assert_eq!(matches(&set, "a]"), [0]);
    let borrowed: &regex::RegexSet = set.as_ref();
    assert_eq!(borrowed.len(), set.len());
    let owned: regex::RegexSet = set.into();
    assert_eq!(owned.len(), 2);
}

#[test]
fn invalid_pattern() {
    let error = RegexSet::new(["a", "b**"]).unwrap_err();
    assert_eq!(error, Error::Syntax("bad repetition operator: **".into()));
    // Go's error where RE2 accepts the pattern, over bytes too.
    for error in [
        RegexSet::new([r"\C"]).unwrap_err(),
        bytes::RegexSet::new(["a", r"\C"]).unwrap_err(),
    ] {
        assert_eq!(error, Error::Syntax(r"invalid escape sequence: \C".into()));
    }
}

#[test]
fn add() {
    let mut builder = RegexSetBuilder::new(["a"]);
    assert_eq!(builder.add("b").unwrap(), 1);
    let error = builder.add("(c").unwrap_err();
    assert_eq!(error, Error::Syntax("missing ): (c".into()));
    // A pattern `regex` rejects fails here, naming the pattern.
    let nested = format!("{}c{}", "(".repeat(300), ")".repeat(300));
    let error = builder.add(&nested).unwrap_err().to_string();
    assert!(error.contains(&nested), "{error}");
    assert_eq!(builder.add("c").unwrap(), 2);
    let set = builder.build().unwrap();
    assert_eq!(set.patterns(), ["a", "b", "c"]);
    assert_eq!(matches(&set, "cab"), [0, 1, 2]);
}

#[test]
fn adding_after_build_keeps_earlier_sets_unchanged() {
    let mut builder = RegexSetBuilder::new(["a"]);
    let first = builder.build().unwrap();
    let mut other = builder.clone();
    assert!(builder.add("(").is_err());
    assert_eq!(builder.add("b").unwrap(), 1);
    assert_eq!(other.add("c").unwrap(), 1);
    let second = builder.build().unwrap();
    let third = other.build().unwrap();
    assert_eq!(first.patterns(), ["a"]);
    assert_eq!(second.patterns(), ["a", "b"]);
    assert_eq!(third.patterns(), ["a", "c"]);
    assert_eq!(matches(&first, "bc"), []);
    assert_eq!(matches(&second, "b"), [1]);
    assert_eq!(matches(&third, "c"), [1]);
}

#[test]
fn add_uses_options() {
    let mut builder = RegexSetBuilder::new([] as [&str; 0]);
    builder.nest_limit(1);
    assert!(builder.add("((a))").is_err());
    builder.literal(true);
    assert_eq!(builder.add("((a").unwrap(), 0);
    assert!(builder.build().unwrap().is_match("x((a"));
}

#[test]
fn size_limit_from_build() {
    let mut builder = RegexSetBuilder::new([] as [&str; 0]);
    builder.size_limit(1000);
    assert_eq!(builder.add(r"\pL{100}").unwrap(), 0);
    assert!(matches!(builder.build(), Err(Error::CompiledTooBig(1000))));
}

fn anchored(patterns: &[&str], anchor: Anchor) -> bytes::RegexSetBuilder {
    let mut builder = set_builder(&__re2::Options::default(), anchor);
    for pattern in patterns {
        builder.add(pattern).unwrap();
    }
    builder
}

#[test]
fn anchors() {
    let patterns = ["a", "ab", "b", "a$"];
    let matches = |anchor, haystack: &str| -> Vec<usize> {
        let set = anchored(&patterns, anchor).build().unwrap();
        assert_eq!(set.patterns(), patterns);
        set.matches(haystack.as_bytes()).into_iter().collect()
    };
    assert_eq!(matches(Anchor::Unanchored, "ab"), [0, 1, 2]);
    assert_eq!(matches(Anchor::Start, "ab"), [0, 1]);
    assert_eq!(matches(Anchor::Both, "ab"), [1]);
    assert_eq!(matches(Anchor::Both, "a"), [0, 3]);
    // The anchors match only at the ends of the text, not of a line.
    assert_eq!(matches(Anchor::Start, "x\nab"), []);
    assert_eq!(matches(Anchor::Both, "ab\n"), []);
}

#[test]
fn options() {
    let set = RegexSetBuilder::new(["^B.", "x"])
        .case_insensitive(true)
        .multi_line(true)
        .dot_matches_new_line(true)
        .build()
        .unwrap();
    assert_eq!(matches(&set, "a\nb\n"), [0]);
    let set = RegexSetBuilder::new(["a.b", r"a\nb"])
        .never_nl(true)
        .dot_matches_new_line(true)
        .build()
        .unwrap();
    assert!(!set.is_match("a\nb"));
    let set = RegexSetBuilder::new(["(?P<n>a)"])
        .never_capture(true)
        .swap_greed(true)
        .dfa_size_limit(1 << 20)
        .build()
        .unwrap();
    assert!(set.is_match("a"));
}

#[test]
fn names_that_start_with_a_digit() {
    let patterns = ["(?P<1x>a)", "(?<1x>b)(?<1x>c)"];
    let set = RegexSet::new(patterns).unwrap();
    assert_eq!(set.patterns(), patterns);
    assert_eq!(matches(&set, "abc"), [0, 1]);
    let mut builder = bytes::RegexSetBuilder::new([] as [&str; 0]);
    assert_eq!(builder.add("(?P<1x>a)").unwrap(), 0);
    assert!(builder.build().unwrap().is_match(b"a"));
}

#[test]
fn bytes_sets() {
    let mut builder = bytes::RegexSetBuilder::new([r"a\z"]);
    assert_eq!(builder.add("^b").unwrap(), 1);
    let set = builder.build().unwrap();
    let found: Vec<usize> = set.matches(b"a").into_iter().collect();
    assert_eq!(found, [0]);
    // The haystack need not be UTF-8.
    let found: Vec<usize> = set.matches(b"b\xFF").into_iter().collect();
    assert_eq!(found, [1]);
    assert_eq!(set.patterns(), [r"a\z", "^b"]);
    assert!(format!("{set:?}").starts_with("RegexSet("));
    let owned: regex::bytes::RegexSet = set.into();
    assert_eq!(owned.len(), 2);
}

// Wrapping a set pattern in \A(?:...)\z must not change the nesting
// limit that applies to the original pattern.
#[test]
fn anchors_preserve_default_nest_limit() {
    for depth in [250, 251] {
        let pattern = format!("{}a{}", "(?:".repeat(depth), ")".repeat(depth));
        let set = RegexSetBuilder::new([&pattern]).build();
        if depth == 250 {
            assert!(set.unwrap().is_match("a"));
        } else {
            assert!(matches!(set, Err(Error::Syntax(_))));
        }
        for anchor in [Anchor::Unanchored, Anchor::Start, Anchor::Both] {
            let mut builder = set_builder(&__re2::Options::default(), anchor);
            if depth == 250 {
                assert_eq!(builder.add(&pattern).unwrap(), 0);
                assert!(builder.build().unwrap().is_match(b"a"));
            } else {
                assert!(matches!(builder.add(&pattern), Err(Error::Syntax(_))));
            }
        }
    }
}

#[test]
fn anchors_preserve_custom_nest_limit() {
    for pattern in [
        "a", "ab", "a|b", "a*", "[a]", "(?:a)", "(?:ab)", "(a|b)*", r"\B", r"(\B|é)",
    ] {
        for limit in 0..=4 {
            let expected = ru_re2::RegexBuilder::new(pattern)
                .nest_limit(limit)
                .build()
                .err();
            let mut string = RegexSetBuilder::new([pattern]);
            assert_eq!(
                string.nest_limit(limit).build().err(),
                expected,
                "{pattern:?}, limit {limit}"
            );
            for anchor in [Anchor::Unanchored, Anchor::Start, Anchor::Both] {
                let mut builder = anchored(&[pattern], anchor);
                builder.nest_limit(limit);
                let context = format!("{pattern:?}, limit {limit}, {anchor:?}");
                assert_eq!(builder.build().err(), expected, "{context}");
                assert_eq!(builder.add(pattern).err(), expected, "add: {context}");
            }
        }
    }
}

#[test]
fn generated_assertions_do_not_raise_the_limit_for_other_patterns() {
    let patterns = [r"\B", "((a))"];
    let mut builder = RegexSetBuilder::new(patterns);
    assert!(builder.nest_limit(1).build().is_err());
    assert!(builder.nest_limit(2).build().is_ok());
    for anchor in [Anchor::Unanchored, Anchor::Start, Anchor::Both] {
        let mut builder = anchored(&patterns, anchor);
        assert!(builder.nest_limit(1).build().is_err());
        assert!(builder.nest_limit(2).build().is_ok());
    }
}

#[test]
fn overlapping_repetitions() {
    let patterns: Vec<String> = (10..14).map(|n| format!("a[ab]{{{n}}}c")).collect();
    let text = "ab".repeat(5000) + &"a".repeat(15) + "c";
    let set = RegexSetBuilder::new(&patterns).build().unwrap();
    assert_eq!(
        set.matches(&text).into_iter().collect::<Vec<_>>(),
        [0, 1, 2, 3]
    );
}
