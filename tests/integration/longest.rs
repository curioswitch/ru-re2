// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! The leftmost-longest types. `fuzz/tests` compares their matches with RE2.

use std::borrow::Cow;
use std::fmt::Debug;

use ru_re2::{Error, NoExpand, Regex, RegexBuilder, bytes, longest};

/// Formats captures. The leftmost-first type wraps the one of `regex` and shows
/// both names.
fn groups(captures: impl IntoIterator<Item = impl Debug>) -> String {
    let captures: Vec<_> = captures.into_iter().collect();
    format!("{captures:?}")
        .replace("Captures(Captures(", "Captures(")
        .replace("))", ")")
}

/// Runs every method of a leftmost-first and a leftmost-longest regex on a
/// pattern that has the same matches either way, and compares the results.
macro_rules! compare {
    ($first:expr, $longest:expr, $text:expr, $templates:expr) => {{
        let (first, longest, text) = ($first, $longest, $text);
        let context = format!("{first:?} on {text:?}");
        macro_rules! same {
            (|$re:ident| $result:expr) => {{
                let expected = {
                    let $re = &first;
                    $result
                };
                let $re = &longest;
                assert_eq!($result, expected, "{context}");
            }};
        }
        same!(|re| re.as_str().to_owned());
        same!(|re| format!("{re} {re:?}"));
        same!(|re| re.captures_len());
        same!(|re| re.static_captures_len());
        same!(|re| re
            .capture_names()
            .map(|n| n.map(str::to_owned))
            .collect::<Vec<_>>());
        same!(|re| format!("{:?}", re.find_iter(text).collect::<Vec<_>>()));
        same!(|re| groups(re.captures_iter(text)));
        same!(|re| re.split(text).collect::<Vec<_>>());
        for limit in 0..5 {
            same!(|re| re.splitn(text, limit).collect::<Vec<_>>());
            same!(|re| re.splitn(text, limit).size_hint());
            for template in $templates {
                same!(|re| re.replacen(text, limit, template));
            }
        }
        for at in 0..=text.len() + 1 {
            same!(|re| re.is_match_at(text, at));
            same!(|re| format!("{:?}", re.find_at(text, at)));
            same!(|re| groups(re.captures_at(text, at)));
            same!(|re| {
                let mut locs = re.capture_locations();
                let found = re.captures_read_at(&mut locs, text, at).map(|m| m.range());
                let groups: Vec<_> = (0..=locs.len()).map(|i| locs.get(i)).collect();
                (found, groups)
            });
        }
    }};
}

#[test]
fn same_results_as_leftmost_first() {
    let templates = [r"<\0>", r"\1$1\\", r"\2", "$1", "", r"\9", r"\x"];
    for pattern in [
        "",
        "b*",
        "x",
        r"(?P<word>[a-z]+)(\d)?",
        r"(a)|(é)",
        r"\b",
        r"\B",
        "(?m)^",
        "$",
        r"(\w+)\z",
        "é|",
        // The first group never matches, but still has its number.
        r"(\d){0}([a-z])",
    ] {
        for text in ["", "a", "abba", "ab1 é cd2\nbé", "ééé", "bbb"] {
            compare!(
                Regex::new(pattern).unwrap(),
                longest::Regex::new(pattern).unwrap(),
                text,
                templates
            );
            compare!(
                bytes::Regex::new(pattern).unwrap(),
                bytes::longest::Regex::new(pattern).unwrap(),
                text.as_bytes(),
                templates.map(str::as_bytes)
            );
        }
        compare!(
            bytes::Regex::new(pattern).unwrap(),
            bytes::longest::Regex::new(pattern).unwrap(),
            &b"a\xFFb \xC3"[..],
            templates.map(str::as_bytes)
        );
    }
}

/// Every method that returns a match must return the longest one.
#[test]
fn every_method_finds_the_longest_match() {
    macro_rules! check {
        ($regex:expr, $($text:tt)*) => {{
            let re = $regex;
            let text = $($text)*("ab-a-abc");
            assert_eq!(re.find(text).unwrap().range(), 0..2);
            assert_eq!(re.find_at(text, 1).unwrap().range(), 3..4);
            assert_eq!(re.find_at(text, 5).unwrap().range(), 5..8);
            assert_eq!(&re.captures(text).unwrap()[1], $($text)*("ab"));
            assert_eq!(&re.captures_at(text, 5).unwrap()["x"], $($text)*("abc"));
            let ranges = [0..2, 3..4, 5..8];
            assert!(re.find_iter(text).map(|m| m.range()).eq(ranges.clone()));
            assert!(re.captures_iter(text).map(|c| c.get_match().range()).eq(ranges));
            let mut locs = re.capture_locations();
            assert_eq!(re.captures_read(&mut locs, text).unwrap().range(), 0..2);
            assert_eq!(locs.get(1), Some((0, 2)));
            assert!(re.split(text).eq(["", "-", "-", ""].map($($text)*)));
            assert!(re.splitn(text, 2).eq(["", "-a-abc"].map($($text)*)));
            assert_eq!(re.replace(text, $($text)*(r"<\1>")), $($text)*("<ab>-a-abc"));
            assert_eq!(re.replace_all(text, $($text)*("$")), $($text)*("$-$-$"));
            assert_eq!(re.replacen(text, 2, $($text)*("")), $($text)*("--abc"));
        }};
    }
    let pattern = "(?P<x>a|ab|a.c)";
    check!(longest::Regex::new(pattern).unwrap(), str::trim);
    check!(bytes::longest::Regex::new(pattern).unwrap(), str::as_bytes);
}

#[test]
fn builder_options() {
    let find = |builder: &RegexBuilder, text: &str| {
        let re = builder.build_longest().unwrap();
        re.find(text).map(|m| m.as_str().to_owned())
    };
    let mut builder = RegexBuilder::new("^(b|bc*?)$");
    assert_eq!(find(&builder, "a\nBcc"), None);
    builder.multi_line(true).case_insensitive(true);
    assert_eq!(find(&builder, "a\nBcc").as_deref(), Some("Bcc"));
    let mut builder = RegexBuilder::new("(a|ab)*?b");
    builder.posix_syntax(true);
    assert_eq!(find(&builder, "xaabb").as_deref(), Some("aabb"));
    let error = RegexBuilder::new(r"\d").posix_syntax(true).build_longest();
    let expected = Error::Syntax(r"invalid escape sequence: \d".into());
    assert_eq!(error.unwrap_err(), expected);
    let error = RegexBuilder::new(r"\pL{100}")
        .size_limit(1000)
        .build_longest();
    assert_eq!(error.unwrap_err(), Error::CompiledTooBig(1000));

    let mut builder = bytes::RegexBuilder::new("é|é.");
    let re = builder.latin1(true).build_longest().unwrap();
    assert_eq!(re.find(b"\xE9\xFF").unwrap().as_bytes(), b"\xE9\xFF");
    assert_eq!(re.replace(b"\xE9\xFF", b"\xFE"), &b"\xFE"[..]);
}

#[test]
fn replacers() {
    let re = longest::Regex::new("(a|ab)").unwrap();
    let upper = |caps: &longest::Captures<'_>| caps[1].to_uppercase();
    assert_eq!(re.replace_all("ab a", upper), "AB A");
    let expand = |caps: &longest::Captures<'_>| {
        let mut dst = String::from(">");
        caps.expand(r"\1$1", &mut dst);
        caps.expand(r"\2", &mut dst);
        dst
    };
    assert_eq!(re.replace_all("ab a", expand), ">ab$1 >a$1");
    assert_eq!(re.replace("ab", NoExpand(r"\1")), r"\1");
    let mut template = String::from(r"\1\1");
    assert_eq!(
        re.replace("ab", longest::Replacer::by_ref(&mut template)),
        "abab"
    );
    assert!(matches!(re.replace("x", r"\1"), Cow::Borrowed("x")));
    assert!(matches!(re.replace("ab", r"\2"), Cow::Borrowed("ab")));
}

#[test]
fn matches_and_groups() {
    let re: longest::Regex = "(?P<x>a|ab)(c)?".parse().unwrap();
    let caps = re.captures("-ab").unwrap();
    let m = caps.get_match();
    assert_eq!(
        (m.start(), m.end(), m.len(), m.is_empty()),
        (1, 3, 2, false)
    );
    assert_eq!((<&str>::from(m), m.range()), ("ab", 1..3));
    assert_eq!(caps.name("x"), caps.get(1));
    assert_eq!(
        (caps.name("y"), caps.get(2), caps.get(3)),
        (None, None, None)
    );
    assert_eq!(caps.iter().len(), 3);
    let re = longest::Regex::new("(a|ab)(b?)").unwrap();
    let (all, [first, second]) = re.captures("abb").unwrap().extract();
    assert_eq!((all, first, second), ("abb", "ab", "b"));
}

#[test]
#[should_panic(expected = "no group at index '2'")]
fn missing_group() {
    let _ = &longest::Regex::new("(a)|(b)")
        .unwrap()
        .captures("a")
        .unwrap()[2];
}

#[test]
fn shared_between_threads() {
    fn assert_send_sync<T: Send + Sync + Clone + std::panic::UnwindSafe>() {}
    assert_send_sync::<longest::Regex>();
    assert_send_sync::<bytes::longest::Regex>();
}
