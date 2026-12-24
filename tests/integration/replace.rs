// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! RE2 templates work directly on string and byte regexes.

use ru_re2::{Captures, NoExpand, Regex, Replacer, bytes};
use std::borrow::Cow;

#[test]
fn replaces_groups() {
    let re = Regex::new(r"(\d+)-(\d+)").unwrap();
    let rewrite = r"\2/\1";
    assert_eq!(re.replace_all("1-2 33-44", rewrite), "2/1 44/33");
    assert_eq!(re.replace("1-2 33-44", rewrite), "2/1 33-44");
    assert_eq!(re.replacen("1-2 33-44 5-6", 2, rewrite), "2/1 44/33 5-6");
    assert_eq!(re.replacen("1-2 33-44", 0, rewrite), "2/1 44/33");
    assert_eq!(re.replace_all("a 1-2 b", r"<\0>"), "a <1-2> b");
    assert!(matches!(re.replace("abc", rewrite), Cow::Borrowed("abc")));
}

#[test]
fn backslashes_and_dollars() {
    let re = Regex::new("(?P<x>b)").unwrap();
    assert_eq!(re.replace("abc", r"\\1$1${1}\1"), r"a\1$1${1}bc");
    assert_eq!(re.replace("abc", "[$1]"), "a[$1]c");
    assert_eq!(re.replace("b", r"$x${x}$$\1$\10\1xyz"), "$x${x}$$b$b0bxyz");
    assert_eq!(re.replace("b", NoExpand(r"\1$1")), r"\1$1");
    assert_eq!(re.replace("b", |_: &Captures<'_>| r"\1$1"), r"\1$1");
    assert_eq!(re.replace("b", r"α\\\1\0\\β"), r"α\bb\β");
}

#[test]
fn literal_rewrites_skip_captures() {
    let re = Regex::new("(a)").unwrap();
    for (mut source, expected) in [
        ("", ""),
        ("$1", "$1"),
        (r"\\x", r"\x"),
        (r"α\\β\\$1", r"α\β\$1"),
    ] {
        assert_eq!(source.no_expansion().as_deref(), Some(expected));
        assert_eq!(source.by_ref().no_expansion().as_deref(), Some(expected));
        assert_eq!(re.replace_all("aa", source), expected.repeat(2));
    }
    let mut group = r"$1\1";
    assert!(group.no_expansion().is_none());
    assert_eq!(re.replace("a", group), "$1a");
    let re = bytes::Regex::new("(a)").unwrap();
    let mut rewrite = b"\xff\\\\$1";
    assert_eq!(
        bytes::Replacer::no_expansion(&mut rewrite).as_deref(),
        Some(&b"\xff\\$1"[..])
    );
    assert_eq!(re.replace_all(b"a", rewrite).as_ref(), b"\xff\\$1");
}

#[test]
fn groups_that_do_not_participate_are_empty() {
    let re = Regex::new("(a)|(b)").unwrap();
    assert_eq!(re.replace_all("ab", r"[\1\2]"), "[a][b]");
}

#[test]
fn invalid_templates_leave_the_input_and_destination_unchanged() {
    let re = Regex::new("(a)").unwrap();
    for bad in [r"\2", r"\9\x", r"bad\", r"\n", r"\1\q"] {
        assert!(matches!(re.replace("aa", bad), Cow::Borrowed("aa")));
        assert_eq!(re.replace_all("aa", bad), "aa");
        assert_eq!(re.replacen("aa", 2, bad), "aa");
        let mut dst = String::from("before");
        re.captures("a").unwrap().expand(bad, &mut dst);
        assert_eq!(dst, "before");
    }
}

#[test]
fn never_capture_counts_no_groups() {
    let re = ru_re2::RegexBuilder::new("(a)")
        .never_capture(true)
        .build()
        .unwrap();
    assert_eq!(re.replace("a", r"<\1>"), "a");
    assert_eq!(re.replace("a", r"<\0>"), "<a>");
}

#[test]
fn by_ref() {
    let re = Regex::new("(a)").unwrap();
    let mut rewrite = String::from(r"\1\1");
    assert_eq!(re.replace_all("aba", rewrite.by_ref()), "aabaa");
    assert_eq!(re.replace_all("aba", rewrite), "aabaa");
}

#[test]
fn expansion_in_all_capture_paths() {
    let re = Regex::new(r"(\d)(\d)").unwrap();
    let expand = |caps: &Captures<'_>| {
        let mut dst = String::from(">");
        caps.expand(r"\2$1\10", &mut dst);
        dst
    };
    assert_eq!(expand(&re.captures("12").unwrap()), ">2$110");
    assert_eq!(expand(&re.captures_at("12 34", 2).unwrap()), ">4$130");
    assert_eq!(expand(&re.captures_iter("12 34").nth(1).unwrap()), ">4$130");
    assert_eq!(re.replace_all("12 34", expand), ">2$110 >4$130");
    assert_eq!(re.replacen("12 34", 1, expand), ">2$110 34");
}

#[test]
fn bytes_rewrite() {
    let re = bytes::Regex::new(r"(b)-(a)").unwrap();
    assert_eq!(re.replace_all(b"\xFFb-a", br"\2\\\1").as_ref(), b"\xFFa\\b");
    assert_eq!(re.replace(b"b-a", b"\xff$1\\2\\10").as_ref(), b"\xff$1ab0");
    assert_eq!(re.replacen(b"b-a", 1, br"\3").as_ref(), b"b-a");
    assert_eq!(re.replace(b"b-a", bytes::NoExpand(br"\1")).as_ref(), br"\1");
    let mut dst = vec![0xff];
    re.captures_iter(b"b-a")
        .next()
        .unwrap()
        .expand(br"\2$\1", &mut dst);
    assert_eq!(dst, b"\xffa$b");
}

#[test]
fn custom_replacer_without_matches_returns_borrowed_text() {
    let re = Regex::new("a").unwrap();
    let result = re.replace_all("xyz", |_: &Captures<'_>| -> String {
        panic!("unexpected match")
    });
    assert!(matches!(result, Cow::Borrowed("xyz")));
}

#[test]
fn literal_expansion_appends_to_the_destination() {
    let caps = Regex::new("a").unwrap().captures("a").unwrap();
    let mut dst = "prefix: ".to_string();
    caps.expand(r"\\$1", &mut dst);
    assert_eq!(dst, r"prefix: \$1");
}
