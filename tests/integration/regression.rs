// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! Regression cases from differential testing and upstream regex issues.

use ru_re2::{Error, Regex, RegexBuilder, bytes};
use ru_re2_test::{Anchor, BuildPair, Pair};

// U+D7FF and U+E000 are adjacent Unicode scalars. Negating two ranges
// separated only by the surrogate block must exclude both endpoints.
#[test]
fn negated_classes_across_surrogates() {
    for pattern in [
        r"[^\x{D7FF}-\x{E000}]",
        r"[^\x{100}-\x{FFFF}]",
        r"[^\x{0}-\x{10FFFF}]",
        r"[^a-\x{FFFD}]",
        "[^-α-𑜞]",
        r"[^\p{Co}\x{D7FF}]",
    ] {
        let text = "\u{d7ff}\u{e000}";
        assert!(
            !ru_re2::Regex::new(pattern).unwrap().is_match(text),
            "{pattern}"
        );
        assert!(
            !ru_re2::bytes::Regex::new(pattern)
                .unwrap()
                .is_match(text.as_bytes()),
            "{pattern}"
        );
    }
    for (pattern, text, expected) in [
        (r"[^\P{Co}\x{E000}]", "\u{d7ff}\u{e000}\u{e001}", 6..9),
        (r"(?i)[^\x{D7FF}\x{E000}k]", "\u{212a}\u{e000}a", 6..7),
        (r"[\x{D7FF}\x{E000}]", "a\u{e000}", 1..4),
    ] {
        let re = ru_re2::Regex::new(pattern).unwrap();
        assert_eq!(re.find(text).unwrap().range(), expected, "{pattern}");
    }
    let re = RegexBuilder::new(r"[^\x{D7FF}\x{E000}]")
        .never_nl(true)
        .build()
        .unwrap();
    assert_eq!(re.find("\n\u{d7ff}b").unwrap().range(), 4..5);
}

// A repetition takes its greediness from flags at the operator, even
// when a flag group separates it from the preceding atom.
#[test]
fn flags_before_repetition() {
    for (pattern, text, expected) in [
        (r"\S(?U)+", "\nɤ𐇀^", 1..3),
        ("a(?U)*", "aa", 0..0),
        ("a(?U)*?", "aa", 0..2),
        ("(?U)a(?-U)+", "aa", 0..2),
        ("(?U)a(?-U)+?", "aa", 0..1),
        ("x(?U)|a{1,2}", "aa", 0..1),
        ("(?:a(?U)|b){1,2}", "ab", 0..2),
        ("(?:a(?U))+", "aa", 0..2),
        ("a(?i)*", "aA", 0..1),
    ] {
        let re = ru_re2::Regex::new(pattern).unwrap();
        let bytes = ru_re2::bytes::Regex::new(pattern).unwrap();
        assert_eq!(re.find(text).unwrap().range(), expected, "{pattern}");
        assert_eq!(
            bytes.find(text.as_bytes()).unwrap().range(),
            expected,
            "{pattern}"
        );
    }
    for (pattern, end) in [("a(?-U)*", 2), ("a(?U)*", 0), ("a(?i)+", 1)] {
        let re = RegexBuilder::new(pattern).swap_greed(true).build().unwrap();
        assert_eq!(re.find("aa").unwrap().range(), 0..end, "{pattern}");
    }
    for (pattern, end) in [(".(?U)?", 0), (".(?U)??", 1)] {
        let re = RegexBuilder::new(pattern).never_nl(true).build().unwrap();
        assert_eq!(re.find("K").unwrap().range(), 0..end, "{pattern}");
    }
    let re = ru_re2::Regex::new(r"(?<m>|\-){1,}(?U)?").unwrap();
    let caps = re.captures("--").unwrap();
    assert_eq!(caps.get_match().range(), 0..0);
    assert_eq!(caps.name("m"), None);
}

#[test]
fn mixed_class_nesting() {
    let mut builder = RegexBuilder::new(r"[ab\D]");
    builder.case_insensitive(true);
    let re = builder.nest_limit(4).build().unwrap();
    assert!(re.is_match("a"));
    assert!(!re.is_match("0"));
    assert!(matches!(
        builder.nest_limit(3).build(),
        Err(Error::Syntax(_))
    ));
    let re = RegexBuilder::new(r"[^\S]")
        .case_insensitive(true)
        .never_nl(true)
        .nest_limit(4)
        .build()
        .unwrap();
    assert!(re.is_match("\t"));
    assert!(!re.is_match("\n"));
}

#[test]
fn expanded_literals_keep_capture_priority() {
    // Expanding the two digits gives a hundred long literals with the
    // same suffix. The short alternative also overlaps a valid long one.
    let suffix = "ab".repeat(30);
    let pattern = format!(r"(\d\d)({suffix})|(12)");
    let re = Regex::new(&pattern).unwrap();
    let text = format!("00x12{suffix}");
    let end = text.len();
    assert_eq!(re.find(&text).unwrap().range(), 3..end);
    assert_eq!(re.captures(&text).unwrap().get(3), None);
    assert_eq!(re.find(&text[..end - 1]).unwrap().range(), 3..5);

    let bytes = Pair::new(&pattern).unwrap();
    assert_eq!(
        bytes
            .captures_range(&text, 0..end, Anchor::Unanchored)
            .unwrap(),
        [Some(3..end), Some(3..5), Some(5..end), None]
    );
    assert_eq!(
        bytes
            .captures_range(&text, 0..end - 1, Anchor::Unanchored)
            .unwrap(),
        [Some(3..5), None, None, Some(3..5)]
    );
    assert_eq!(bytes.match_range(&text, 0..end, Anchor::Start), None);
    assert_eq!(bytes.match_range(&text, 3..end, Anchor::Both), Some(3..end));

    // The byte matcher must skip invalid UTF-8 without losing the longer
    // alternative or changing its capture indices.
    let mut haystack = text.into_bytes();
    haystack[2] = 0xff;
    let caps = bytes.captures(&haystack).unwrap();
    assert_eq!(caps.get_match().range(), 3..end);
    assert_eq!(caps.get(2).unwrap().range(), 5..end);
    assert_eq!(bytes.find(&haystack[..end - 1]).unwrap().range(), 3..5);
}

// Both programs must respect the size limit at construction. An impossible
// branch used to be removed only when building the range matcher on first use.
#[test]
fn size_limit_with_impossible_branch() {
    let pattern = r"(?:ab|cd(?:\P{Any}|abc))+";
    let mut built = false;
    for limit in (512..=1024).step_by(8) {
        let mut builder = bytes::RegexBuilder::new(pattern);
        if let Ok(re) = builder.size_limit(limit).build_pair() {
            built = true;
            for anchor in [Anchor::Start, Anchor::Unanchored, Anchor::Both] {
                assert_eq!(re.match_range("ab", 0..2, anchor), Some(0..2));
                assert_eq!(re.captures_range("ab", 0..2, anchor).unwrap(), [Some(0..2)]);
            }
        }
    }
    assert!(built);
    let large = Pair::new(&r"(?:ab|cd(?:\P{Any}|abc)){1000}".repeat(24)).unwrap();
    assert_eq!(large.match_range("", 0..0, Anchor::Unanchored), None);
}

/// A rejected empty match between the bytes of é must not hide a match
/// starting earlier, even in a boolean or earliest search (regex#1425).
#[test]
fn earliest_search_respects_utf8_boundaries() {
    for (pattern, text, expected) in [
        (r"\B|é", "aéa", 1..3),
        (r"é|\B", "aéa", 1..3),
        (r"\B|[^a]+.+", "xéx", 0..4),
        (r"\B", "x\u{378}😀😀a", 3..3),
    ] {
        let re = Regex::new(pattern).unwrap();
        let set = ru_re2::RegexSet::new([pattern, "NEVER"]).unwrap();
        assert!(re.is_match(text));
        assert!(set.is_match(text));
        assert_eq!(re.shortest_match(text), Some(expected.end));
        assert_eq!(re.find(text).unwrap().range(), expected);
        for start in 0..=text.len() {
            let found = re.find_at(text, start);
            assert_eq!(re.is_match_at(text, start), found.is_some());
            assert_eq!(re.shortest_match_at(text, start).is_some(), found.is_some());
            assert_eq!(set.is_match_at(text, start), found.is_some());
            assert_eq!(set.matches_at(text, start).matched(0), found.is_some());
        }
    }
    assert!(!Regex::new(r"\B").unwrap().is_match("xéx"));
    let empty = Regex::new("(?:)").unwrap();
    assert_eq!(empty.find_at("é", 1).unwrap().range(), 2..2);
    assert!(bytes::Regex::new(r"\B").unwrap().is_match("xéx".as_bytes()));
    assert!(Regex::new(r"\Q\B\E").unwrap().is_match(r"\B"));
}

/// Keeping the dead group preserves capture numbering even in a lazy
/// repetition whose enclosing group can match empty (regex#1432).
#[test]
fn nested_loop_with_impossible_class() {
    for class in [r"[^\x00-\x{10FFFF}]", r"\P{Any}", r"[^\w\W]", r"\x{D800}"] {
        let pattern = format!(r"(((?P<dead>{class})?a)*?)+");
        let expected = [Some(0..2), Some(0..2), Some(1..2), None];
        let re = Pair::new(&pattern).unwrap();
        assert_eq!(
            re.captures_range("aa", 0..2, Anchor::Both).unwrap(),
            expected
        );
        let anchored = format!(r"\A{pattern}\z");
        let re = Regex::new(&anchored).unwrap();
        let caps = re.captures("aa").unwrap();
        assert_eq!(&caps[1], "aa");
        assert!(caps.name("dead").is_none());
        assert_eq!(re.replace("aa", r"<\1>"), "<aa>");
        let re = Pair::new(&anchored).unwrap();
        assert_eq!(
            re.captures_range(b"aa", 0..2, Anchor::Both).unwrap(),
            expected
        );
        assert_eq!(&re.captures(b"aa").unwrap()[1], b"aa");
    }
}

#[test]
fn empty_classes_in_loops_use_the_local_flags() {
    let re = bytes::RegexBuilder::new(r"(((\n)?a){0,}?)+")
        .never_nl(true)
        .build_pair()
        .unwrap();
    assert_eq!(
        re.captures_range("aa", 0..2, Anchor::Both).unwrap(),
        [Some(0..2), Some(0..2), Some(1..2), None]
    );

    // In Latin-1 the negated class contains just A. Folding a into A
    // before negation empties it. The next group restores case sensitivity.
    let re = ru_re2::bytes::RegexBuilder::new(
        r"(?i:(([^\x00-\x40\x42-\xFF])?a)*?)([^\x00-\x40\x42-\xFF])*",
    )
    .latin1(true)
    .build_pair()
    .unwrap();
    let spans = re.captures_range(b"aaA", 0..3, Anchor::Both).unwrap();
    assert_eq!(spans[2], None);
    assert_eq!(spans[3], Some(2..3));
}

// Exercise this with regex-automata/dfa-build enabled by a consumer too.
#[test]
fn small_dfa_cache() {
    let pattern = "[^a]*a+";
    for limit in [0, 1024] {
        let re = RegexBuilder::new(pattern)
            .dfa_size_limit(limit)
            .build()
            .unwrap();
        assert!(re.is_match("a"));
        assert_eq!(re.find("baaa").unwrap().range(), 0..4);
        let bytes = ru_re2::bytes::RegexBuilder::new(pattern)
            .dfa_size_limit(limit)
            .build_pair()
            .unwrap();
        assert!(bytes.is_match(b"a"));
        assert_eq!(
            bytes.match_range(b"a", 0..1, Anchor::Unanchored),
            Some(0..1)
        );
    }
    // A large class needs far more than a few KiB for its reverse DFA.
    let class: String = (0..800)
        .map(|i| char::from_u32(0x1000 + 64 * i).unwrap())
        .collect();
    let re = RegexBuilder::new(&format!("(?:[{class}]b|[{class}])*a+"))
        .dfa_size_limit(80_000)
        .build()
        .unwrap();
    assert!(re.is_match("xa"));
}

#[test]
fn small_dfa_cache_keeps_captures_and_limits() {
    let pattern = r"((?:\B|[^a])*)(?P<tail>a+)";
    let re = RegexBuilder::new(pattern)
        .dfa_size_limit(0)
        .build()
        .unwrap();
    assert_eq!(re.as_str(), pattern);
    assert_eq!(re.static_captures_len(), Some(3));
    let groups = re.captures("éaaa").unwrap();
    assert_eq!(&groups["tail"], "aaa");
    assert_eq!(groups.extract(), ("éaaa", ["é", "aaa"]));
    let bytes = bytes::RegexBuilder::new(pattern)
        .dfa_size_limit(0)
        .build_pair()
        .unwrap();
    assert_eq!(
        bytes
            .captures_range("éaaa", 0..5, Anchor::Unanchored)
            .unwrap(),
        [Some(0..5), Some(0..2), Some(2..5)]
    );
    let bytes = ru_re2::bytes::RegexBuilder::new(r"([^\xFF]*)\xFF+")
        .latin1(true)
        .swap_greed(true)
        .dfa_size_limit(0)
        .build_pair()
        .unwrap();
    assert_eq!(
        bytes.captures(b"a\xFF\xFF").unwrap().extract(),
        (&b"a\xFF"[..], [&b"a"[..]])
    );
    let mut builder = RegexBuilder::new("[^a]*a+");
    builder.dfa_size_limit(0);
    assert!(builder.nest_limit(3).build().unwrap().is_match("a"));
    assert!(matches!(
        builder.nest_limit(1).build(),
        Err(Error::Syntax(_))
    ));
    let end = RegexBuilder::new("a$").dfa_size_limit(0).build().unwrap();
    assert_eq!(
        end.as_ref().as_str(),
        Regex::new("a$").unwrap().as_ref().as_str()
    );
    let unicode = RegexBuilder::new(r"[\x80-\x{10FFFF}]+a+")
        .dfa_size_limit(0)
        .build()
        .unwrap();
    assert_eq!(unicode.find("éabc").unwrap().range(), 0..3);
}

// Empty and universal classes must retain their meaning under case folding.
// Translation uses small set operations so folding need not visit every scalar.
#[test]
fn folding_empty_and_universal_classes() {
    for (pattern, matches) in [
        (r"\P{Cs}", true),
        (r"\p{Any}", true),
        (r"[a\P{Cs}]", true),
        (r"[^\p{Cs}]", true),
        (r"\P{Any}", false),
        (r"\x{D800}", false),
        (r"[\x{D800}]", false),
        (r"\p{Cs}", false),
        (r"[^a\p{Any}]", false),
    ] {
        let mut builder = ru_re2::bytes::RegexBuilder::new(pattern);
        builder.case_insensitive(true);
        for never_nl in [false, true] {
            let re = builder.never_nl(never_nl).build().unwrap();
            for text in ["a", "A", "0", "\u{10400}", "\u{10FFFF}"] {
                assert_eq!(re.is_match(text.as_bytes()), matches, "{pattern} on {text}");
            }
            assert_eq!(re.is_match(b"\n"), matches && !never_nl, "{pattern}");
            assert!(!re.is_match(b"\xff"), "{pattern}");
        }
    }
}
