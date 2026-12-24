// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! Rust-specific behavior. The shared regex API is exercised in crates/api-parity.

use std::ops::Range;

use ru_re2::{Error, Regex, RegexBuilder, bytes, escape, longest, regex};

#[test]
fn keeps_re2_pattern() {
    // RE2 reads `[[a]]` as a class of `[` and `a`, then `]`.
    let re = Regex::new("[[a]]").unwrap();
    assert_eq!(re.as_str(), "[[a]]");
    assert_eq!(re.to_string(), "[[a]]");
    assert_eq!(format!("{re:?}"), r#"Regex("[[a]]")"#);
    // The underlying value shows the translated pattern.
    assert_eq!(re.as_ref().as_str(), r"[\[a]\]");
    assert_eq!(re.find("x[a]").map(|m| m.range()), Some(2..4));
}

#[test]
fn interop_with_regex() {
    fn first_digit(re: &regex::Regex, haystack: &str) -> Option<usize> {
        re.find(haystack).map(|m| m.start())
    }
    let re = Regex::new(r"\d").unwrap();
    assert_eq!(first_digit(re.as_ref(), "ab3"), Some(2));
    // The underlying values use `regex`'s template syntax.
    let named = Regex::new("(?P<n>b)").unwrap();
    assert_eq!(named.as_ref().replace("ab", r"$n\1"), r"ab\1");
    let caps = named.captures("ab").unwrap();
    let caps: &regex::Captures<'_> = caps.as_ref();
    let mut expanded = String::new();
    caps.expand(r"$n\1", &mut expanded);
    assert_eq!(expanded, r"b\1");
    let clone = re.clone();
    let owned: regex::Regex = re.into();
    assert_eq!(owned.find("x1").map(|m| m.start()), Some(1));
    assert_eq!(clone.as_str(), r"\d");
}

#[test]
fn regex_macro_caches_the_translated_pattern() {
    fn get() -> &'static Regex {
        regex!(r"\Qa+\E")
    }
    assert!(std::ptr::eq(get(), get()));
    assert_eq!(get().as_str(), r"\Qa+\E");
    assert!(get().is_match("a+"));
    assert!(!get().is_match("aa"));
}

#[test]
#[should_panic(expected = "invalid regex pattern")]
fn invalid_macro_pattern() {
    let _ = regex!("(");
}

#[test]
fn duplicate_capture_names_belong_to_the_first_group() {
    macro_rules! check {
        ($regex:ty, $text:expr, $a:expr, $b:expr) => {{
            let re = <$regex>::new("(?P<n>a)|(?<n>b)|(?P<n>c)").unwrap();
            assert_eq!(
                re.capture_names().collect::<Vec<_>>(),
                [None, Some("n"), Some("n"), Some("n")]
            );
            let mut found = re.captures_iter($text);
            let caps = found.next().unwrap();
            assert_eq!((&caps["n"], caps.get(2)), ($a, None));
            // The name does not fall back to a later group that matched.
            let caps = found.next().unwrap();
            assert!(caps.name("n").is_none());
            assert_eq!(&caps[2], $b);
            // The spelling given to `regex` is not a name.
            for name in ["_..1.n", "..1.n", ".1.n", "1.n"] {
                assert!(caps.name(name).is_none(), "{name}");
            }
        }};
    }
    check!(Regex, "ab", "a", "b");
    check!(longest::Regex, "ab", "a", "b");
    check!(bytes::Regex, b"ab", b"a".as_slice(), b"b");
    check!(bytes::longest::Regex, b"ab", b"a".as_slice(), b"b");
    // A name refers to its leftmost group even if that group is under `{0}`.
    let re = Regex::new("(?P<n>a){0}(?P<n>b)").unwrap();
    let names: Vec<_> = re.capture_names().collect();
    assert_eq!(names, [None, Some("n"), Some("n")]);
    assert!(re.captures("b").unwrap().name("n").is_none());
}

/// Checks a `Regex` type with names that `regex` rejects.
macro_rules! check_digit_names {
    ($regex:ty, $text:expr, $value:expr) => {{
        let re = <$regex>::new("(?P<1x>a)(?<2>b)(?P<1x>c)(?P<x1>d)").unwrap();
        let mut names = re.capture_names();
        assert_eq!(names.len(), 5);
        assert_eq!(names.next(), Some(None));
        assert_eq!(
            names.collect::<Vec<_>>(),
            [Some("1x"), Some("2"), Some("1x"), Some("x1")]
        );
        let caps = re.captures($text).unwrap();
        for (name, range) in [("1x", 0..1), ("2", 1..2), ("x1", 3..4)] {
            assert_eq!(caps.name(name).map(|m| m.range()), Some(range), "{name}");
        }
        assert_eq!((&caps["1x"], &caps["2"]), ($value(0..1), $value(1..2)));
        assert_eq!(&caps[2], $value(1..2));
        // Neither a missing name nor the spelling given to `regex` is a group.
        for name in ["", "1", "x", "_.1x", "_.2", "_.x1", "_._.1x", "_..1.1x"] {
            assert!(caps.name(name).is_none(), "{name}");
        }
    }};
}

#[test]
fn capture_names_can_start_with_a_digit() {
    let (text, bytes) = ("abcd", b"abcd".as_slice());
    check_digit_names!(Regex, text, |range: Range<usize>| &text[range]);
    check_digit_names!(longest::Regex, text, |range: Range<usize>| &text[range]);
    check_digit_names!(bytes::Regex, bytes, |range: Range<usize>| &bytes[range]);
    check_digit_names!(bytes::longest::Regex, bytes, |range: Range<usize>| {
        &bytes[range]
    });
    let re = Regex::new("(?P<1x>a)").unwrap();
    assert_eq!(re.as_str(), "(?P<1x>a)");
    assert_eq!(re.replace("a", r"\1${1x}"), "a${1x}");
    // The underlying value has the translated name.
    assert_eq!(re.as_ref().capture_names().nth(1), Some(Some("_.1x")));
    let caps = longest::Regex::new("(?P<1x>a)").unwrap();
    let caps = format!("{:?}", caps.captures("a").unwrap());
    assert!(caps.contains(r#"1/"1x""#), "{caps}");
}

#[test]
#[should_panic(expected = "no group named '1y'")]
fn missing_digit_name() {
    let _ = &Regex::new("(?P<1x>a)").unwrap().captures("a").unwrap()["1y"];
}

/// Checks that a `Regex` type keeps groups under `{0}`, which `regex` drops.
macro_rules! check_zero_repetitions {
    ($regex:ty, $text:expr) => {{
        for (pattern, names, found) in [
            ("(a){0}", vec![None], 0..0),
            ("(?:(?P<n>a){0})", vec![Some("n")], 0..0),
            ("(?P<n>b){0,0}?(b)", vec![Some("n"), None], 0..1),
            ("(b)((?P<1x>a)|c*){0}", vec![None, None, Some("1x")], 0..1),
            ("(?:(b)|(a){0})+", vec![None, None], 0..1),
        ] {
            let re = <$regex>::new(pattern).unwrap();
            assert_eq!(re.captures_len(), names.len() + 1, "{pattern}");
            let all: Vec<_> = re.capture_names().skip(1).collect();
            assert_eq!(all, names, "{pattern}");
            let caps = re.captures($text).unwrap();
            assert_eq!(caps.len(), names.len() + 1, "{pattern}");
            assert_eq!(caps.get(0).unwrap().range(), found, "{pattern}");
            if names[0] == Some("n") {
                assert!(caps.get(1).is_none(), "{pattern}");
                assert!(caps.name("n").is_none(), "{pattern}");
            }
        }
    }};
}

#[test]
fn groups_repeated_zero_times() {
    check_zero_repetitions!(Regex, "b");
    check_zero_repetitions!(longest::Regex, "b");
    check_zero_repetitions!(bytes::Regex, b"b");
    check_zero_repetitions!(bytes::longest::Regex, b"b");
    // A template can refer to the group.
    let re = Regex::new("(b)(a){0}").unwrap();
    assert_eq!(re.replace("b", r"<\1\2>"), "<b>");
    assert_eq!(re.static_captures_len(), None);
    // The contents of the group are not compiled.
    let mut builder = RegexBuilder::new(r"(\pL{1000}){0}");
    assert!(builder.size_limit(10_000).build().is_ok());
}

#[test]
fn escape_is_quote_meta() {
    assert_eq!(escape("a_1"), "a_1");
    assert_eq!(escape("1.5-2?"), r"1\.5\-2\?");
    assert_eq!(escape("a\0b"), r"a\x00b");
    assert_eq!(escape("é ü"), r"é\ ü");
    assert_eq!(escape(""), "");
    let tricky = "^$.|?*+()[]{}\\/ #&~-\0é";
    let re = Regex::new(&escape(tricky)).unwrap();
    assert_eq!(re.find(tricky).map(|m| m.range()), Some(0..tricky.len()));
}

#[test]
fn never_nl_overrides_dot_all() {
    // Each matches "a\nb" without `never_nl`; with it, nothing matches a
    // newline, and `never_nl` wins over `dot_matches_new_line`.
    for pattern in ["a.b", r"a\nb", "a[^x]b", r"a\sb", r"a\pCb"] {
        let mut builder = RegexBuilder::new(pattern);
        builder.dot_matches_new_line(true);
        assert!(builder.build().unwrap().is_match("a\nb"), "{pattern}");
        let re = builder.never_nl(true).build().unwrap();
        assert!(!re.is_match("a\nb"), "{pattern}");
        assert!(re.is_match("a\tb") || pattern == r"a\nb", "{pattern}");
    }
}

#[test]
fn literal_pattern() {
    let re = RegexBuilder::new("a.b(").literal(true).build().unwrap();
    assert!(re.is_match("xa.b("));
    assert!(!re.is_match("axb("));
    assert_eq!(re.as_str(), "a.b(");
    let folded = RegexBuilder::new("A+")
        .literal(true)
        .case_insensitive(true)
        .build()
        .unwrap();
    assert!(folded.is_match("a+"));
}

#[test]
fn never_capture_includes_named_groups() {
    // Named groups become non-capturing too, unlike RE2.
    let re = RegexBuilder::new(r"(a)(?P<n>b)(?P<m>c)")
        .never_capture(true)
        .build()
        .unwrap();
    assert_eq!(re.captures_len(), 1);
    assert_eq!(re.capture_names().collect::<Vec<_>>(), [None]);
    assert!(re.is_match("abc"));
}

#[test]
fn builder_is_reusable() {
    let mut builder = RegexBuilder::new("a");
    let first = builder.build().unwrap();
    let second = builder.case_insensitive(true).build().unwrap();
    assert!(!first.is_match("A"));
    assert!(second.is_match("A"));
}

#[test]
fn custom_size_limit() {
    let result = RegexBuilder::new(r"\pL{100}").size_limit(1000).build();
    assert!(
        matches!(result, Err(Error::CompiledTooBig(1000))),
        "{result:?}"
    );
    // The search expression for `\B` nests deeper than the limit. That must not
    // be reported instead.
    let result = RegexBuilder::new(r"(\B)")
        .nest_limit(2)
        .size_limit(0)
        .build();
    assert!(
        matches!(result, Err(Error::CompiledTooBig(0))),
        "{result:?}"
    );
}

#[test]
fn default_limits() {
    // `regex`'s default size limit of 10 MiB.
    assert!(Regex::new(r"\pL{244}").is_ok());
    let error = Regex::new(r"\pL{245}").expect_err("over regex's size limit");
    assert!(
        matches!(error, ru_re2::Error::CompiledTooBig(10_485_760)),
        "{error}"
    );
    // `regex`'s nesting limit of 250.
    let nested = format!("{}a{}", "(".repeat(300), ")".repeat(300));
    let error = Regex::new(&nested).expect_err("over regex's nesting limit");
    assert!(
        error
            .to_string()
            .contains("exceed the maximum number of nested parentheses/brackets (250)"),
        "{error}"
    );
}

#[test]
fn empty_matches_advance_by_character() {
    // As RE2's `GlobalReplace` does.
    let text = "é";
    let re = ru_re2::bytes::Regex::new("x*").unwrap();
    let found: Vec<_> = re.find_iter(text.as_bytes()).map(|m| m.range()).collect();
    assert_eq!(found, [0..0, 2..2]);
    assert_eq!(re.replace_all(text.as_bytes(), &b"-"[..]), "-é-".as_bytes());
    let re = Regex::new("x*").unwrap();
    let found: Vec<_> = re.find_iter(text).map(|m| m.range()).collect();
    assert_eq!(found, [0..0, 2..2]);
    assert_eq!(re.replace_all(text, "-"), "-é-");
}

#[test]
fn never_nl_excludes_newlines_in_classes_and_escapes() {
    for pattern in [
        "\n",
        r"\n",
        r"\x0A",
        r"\x{a}",
        r"\012",
        "\\Q\n\\E",
        ".",
        "(?s:.)",
        r"\s",
        r"\D",
        r"\W",
        r"\pC",
        r"\p{Cc}",
        r"\PL",
        r"\P{Lu}",
        r"\p{^L}",
        r"[\n]",
        r"[\na]",
        r"[\x00-\x7f]",
        "[^a]",
        r"[^\n]",
        r"[\s]",
        r"[^\S]",
        r"[\D]",
        "[[:space:]]",
        "[[:^alpha:]]",
        "[^[:alpha:]]",
        r"[\pC]",
        r"[\PL]",
        r"[^\pL]",
        r"[^\x{D800}]",
        r"\p{Any}",
        r"\P{Cs}",
        r"[a\P{Cs}]",
        r"[^\p{Cs}]",
    ] {
        let mut builder = RegexBuilder::new(pattern);
        builder.never_nl(true).dot_matches_new_line(true);
        for fold in [false, true] {
            let re = builder.case_insensitive(fold).build().unwrap();
            assert!(!re.is_match("\n"), "{pattern:?}, fold={fold}");
        }
    }
}

#[test]
fn never_nl_keeps_assertion_context() {
    for (pattern, expected) in [
        ("(.*)", Some(0..3)),
        ("^def", None),
        ("(?m)^def", Some(4..7)),
        (r"\bdef", Some(4..7)),
        ("abc[^x]*def", None),
        (r"abc\n?def", None),
    ] {
        let re = RegexBuilder::new(pattern).never_nl(true).build().unwrap();
        assert_eq!(
            re.find("abc\ndef").map(|m| m.range()),
            expected,
            "{pattern}"
        );
    }
}

#[test]
fn literal_with_never_nl() {
    for (pattern, text, matched) in [
        ("a\nb", "a\nb", false),
        ("a.b", "a.b", true),
        (r"\n", "\n", false),
        (r"\n", r"\n", true),
    ] {
        let re = RegexBuilder::new(pattern)
            .literal(true)
            .never_nl(true)
            .build()
            .unwrap();
        assert_eq!(re.is_match(text), matched, "{pattern:?}");
    }
}

#[test]
fn builder_flags_can_be_reset() {
    let mut builder = RegexBuilder::new("^a.+$");
    builder
        .case_insensitive(true)
        .dot_matches_new_line(true)
        .multi_line(true)
        .swap_greed(true);
    assert_eq!(
        builder.build().unwrap().find("Ab\ncd").unwrap().range(),
        0..2
    );
    builder
        .case_insensitive(false)
        .dot_matches_new_line(false)
        .multi_line(false)
        .swap_greed(false);
    let re = builder.build().unwrap();
    assert!(!re.is_match("Ab"));
    assert!(!re.is_match("ab\ncd"));
    assert_eq!(re.find("abc").unwrap().range(), 0..3);
}
