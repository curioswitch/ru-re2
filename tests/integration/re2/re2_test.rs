// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

// Includes work from:
//
// Copyright 2002-2009 The RE2 Authors.  All Rights Reserved.
// Use of this source code is governed by a BSD-style
// license that can be found in the LICENSE file.

//! Port of RE2's `re2/testing/re2_test.cc` to the Rust API. The C++ library
//! runs the file itself, but for the tests in
//! `crates/ru-re2-cpp/tests/upstream/manifest.txt`.
//!
//! The Rust API returns the text of groups and has no `RE2::Arg` or null
//! strings, so the tests of converting and passing arguments run only in C++:
//! `HexTests`, `OctalTests`, `DecimalTests`, `ConsumeN`, `FindAndConsumeN`,
//! `PartialMatchN`, `FullMatchOneArg`, `FullMatchIntegerArg`,
//! `FullMatchStringViewArg`, `FullMatchMultiArg`, `FullMatchN`,
//! `FullMatchIgnoredArg`, `FullMatchTypedNullArg`, `NULTerminated`,
//! `FullMatchTypeTests`, `FloatingPointFullMatchTypes`,
//! `ImplicitConversions`, `LazyRE2`, `NullVsEmptyString`,
//! `NullVsEmptyStringSubmatches` and `InitNULL`.

use std::ffi::CStr;
use std::ops::Range;

use ru_re2::__re2::{self, Encoding, ErrorCode, Options};
use ru_re2::{Regex, RegexBuilder, bytes, escape};
use ru_re2_test::{Anchor, Pair};

use super::pair;

fn latin1() -> Options {
    Options {
        encoding: Encoding::Latin1,
        ..Options::default()
    }
}

/// Reads bytes as a Latin-1 pattern.
fn latin1_pattern(pattern: &[u8]) -> String {
    pattern.iter().copied().map(char::from).collect()
}

fn re2(pattern: &str) -> Pair {
    pair(pattern, &Options::default())
}

/// `RE2::Match` on the whole text. Returns the range of the match and the text
/// of each group, which is empty for a group that did not participate.
fn match_groups<'t>(
    text: &'t [u8],
    re: &Pair,
    anchor: Anchor,
) -> Option<(Range<usize>, Vec<&'t [u8]>)> {
    let groups = re.captures_range(text, 0..text.len(), anchor);
    if anchor == Anchor::Unanchored {
        let found = re
            .captures(text)
            .map(|caps| caps.iter().map(|m| m.map(|m| m.range())).collect());
        assert_eq!(groups, found);
    }
    let groups = groups?;
    let whole = groups[0].clone().expect("a match has a range");
    let groups = groups[1..]
        .iter()
        .map(|group| group.clone().map_or(&b""[..], |range| &text[range]))
        .collect();
    Some((whole, groups))
}

fn is_full_match(text: impl AsRef<[u8]>, re: &Pair) -> bool {
    match_groups(text.as_ref(), re, Anchor::Both).is_some()
}

fn is_partial_match(text: impl AsRef<[u8]>, re: &Pair) -> bool {
    match_groups(text.as_ref(), re, Anchor::Unanchored).is_some()
}

/// Returns the text of the groups, as `RE2::FullMatch` does through arguments.
fn full_match_groups<'t>(text: &'t str, re: &Pair) -> Option<Vec<&'t str>> {
    let groups = match_groups(text.as_bytes(), re, Anchor::Both)?.1;
    Some(strings(groups))
}

fn partial_match_groups<'t>(text: &'t str, re: &Pair) -> Option<Vec<&'t str>> {
    let groups = match_groups(text.as_bytes(), re, Anchor::Unanchored)?.1;
    Some(strings(groups))
}

fn strings(groups: Vec<&[u8]>) -> Vec<&str> {
    groups
        .into_iter()
        .map(|group| std::str::from_utf8(group).unwrap())
        .collect()
}

/// `RE2::Consume`, or `RE2::FindAndConsume` if the search is unanchored.
fn consume_match<'t>(input: &mut &'t str, re: &Pair, anchor: Anchor) -> Option<Vec<&'t str>> {
    let text = *input;
    let (whole, groups) = match_groups(text.as_bytes(), re, anchor)?;
    *input = &text[whole.end..];
    Some(strings(groups))
}

#[test]
fn replace() {
    for (regexp, rewrite, original, single, global, greplace_count) in [
        (
            "(qu|[b-df-hj-np-tv-z]*)([a-z]+)",
            r"\2\1ay",
            "the quick brown fox jumps over the lazy dogs.",
            "ethay quick brown fox jumps over the lazy dogs.",
            "ethay ickquay ownbray oxfay umpsjay overay ethay azylay ogsday.",
            9,
        ),
        (
            r"\w+",
            r"\0-NOSPAM",
            "abcd.efghi@google.com",
            "abcd-NOSPAM.efghi@google.com",
            "abcd-NOSPAM.efghi-NOSPAM@google-NOSPAM.com-NOSPAM",
            4,
        ),
        ("^", "(START)", "foo", "(START)foo", "(START)foo", 1),
        ("^", "(START)", "", "(START)", "(START)", 1),
        ("$", "(END)", "", "(END)", "(END)", 1),
        ("b", "bb", "ababababab", "abbabababab", "abbabbabbabbabb", 5),
        ("b", "bb", "bbbbbb", "bbbbbbb", "bbbbbbbbbbbb", 6),
        ("b+", "bb", "bbbbbb", "bb", "bb", 1),
        ("b*", "bb", "bbbbbb", "bb", "bb", 1),
        ("b*", "bb", "aaaaa", "bbaaaaa", "bbabbabbabbabbabb", 6),
        // Check newline handling
        ("a.*a", r"(\0)", "aba\naba", "(aba)\naba", "(aba)\n(aba)", 2),
    ] {
        let re = Regex::new(regexp).unwrap();
        assert_eq!(re.replace(original, rewrite), single, "{regexp}");
        assert_eq!(re.replace_all(original, rewrite), global, "{regexp}");
        assert_eq!(re.find_iter(original).count(), greplace_count, "{regexp}");
    }
}

/// The Rust API has no `CheckRewriteString`. Instead, an invalid rewrite
/// leaves the text unchanged.
#[test]
fn check_rewrite_string_all() {
    for (regexp, rewrite, expect_ok) in [
        ("abc", "foo", true),
        ("abc", r"foo\", false),
        ("abc", r"foo\0bar", true),
        ("a(b)c", "foo", true),
        ("a(b)c", r"foo\0bar", true),
        ("a(b)c", r"foo\1bar", true),
        ("a(b)c", r"foo\2bar", false),
        ("a(b)c", r"f\\2o\1o", true),
        ("a(b)(c)", r"foo\12", true),
        ("a(b)(c)", r"f\2o\1o", true),
        ("a(b)(c)", r"f\oo\1", false),
    ] {
        let replaced = Regex::new(regexp).unwrap().replace("abc", rewrite) != "abc";
        assert_eq!(replaced, expect_ok, "{regexp} with {rewrite}");
    }
}

#[test]
fn extract() {
    let extract = |text, pattern, rewrite, out: &mut String| {
        let re = Regex::new(pattern).unwrap();
        let Some(caps) = re.captures(text) else {
            return false;
        };
        out.clear();
        caps.expand(rewrite, out);
        true
    };
    let mut s = String::new();
    assert!(extract(
        "boris@kremvax.ru",
        "(.*)@([^.]*)",
        r"\2!\1",
        &mut s
    ));
    assert_eq!(s, "kremvax!boris");
    assert!(extract("foo", ".*", r"'\0'", &mut s));
    assert_eq!(s, "'foo'");
    // check that false match doesn't overwrite
    assert!(!extract("baz", "bar", r"'\0'", &mut s));
    assert_eq!(s, "'foo'");
}

#[test]
fn max_submatch_too_large() {
    let re = Regex::new("f(o+)").unwrap();
    let mut out = String::new();
    re.captures("foo").unwrap().expand(r"\1\2", &mut out);
    assert_eq!(out, "");
    assert_eq!(re.replace("foo", r"\1\2"), "foo");
    assert_eq!(re.replace_all("foo", r"\1\2"), "foo");
}

#[test]
fn consume() {
    // matches a word, possibly proceeded by whitespace
    let r = re2(r"\s*(\w+)");
    let mut input = "   aaa b!@#$@#$cccc";
    assert_eq!(
        consume_match(&mut input, &r, Anchor::Start).unwrap(),
        ["aaa"]
    );
    assert_eq!(consume_match(&mut input, &r, Anchor::Start).unwrap(), ["b"]);
    assert_eq!(consume_match(&mut input, &r, Anchor::Start), None);
}

#[test]
fn find_and_consume() {
    // matches a word
    let r = re2(r"(\w+)");
    let mut input = "   aaa b!@#$@#$cccc";
    for word in ["aaa", "b", "cccc"] {
        let groups = consume_match(&mut input, &r, Anchor::Unanchored);
        assert_eq!(groups.unwrap(), [word]);
    }
    assert_eq!(consume_match(&mut input, &r, Anchor::Unanchored), None);

    // Check that FindAndConsume works without any submatches.
    input = "aaa";
    assert!(consume_match(&mut input, &re2("aaa"), Anchor::Unanchored).is_some());
    assert_eq!(input, "");
}

#[test]
fn match_number_peculiarity() {
    let r = re2("(foo)|(bar)|(baz)");
    assert_eq!(partial_match_groups("foo", &r).unwrap(), ["foo", "", ""]);
    assert_eq!(partial_match_groups("bar", &r).unwrap(), ["", "bar", ""]);
    assert_eq!(partial_match_groups("baz", &r).unwrap(), ["", "", "baz"]);
    assert_eq!(partial_match_groups("f", &r), None);
    assert_eq!(
        full_match_groups("hello", &re2("(foo)|hello")).unwrap(),
        [""]
    );
}

#[test]
fn r#match() {
    // extracts host and port
    let re = re2(r"((\w+):([0-9]+))");
    assert!(!is_partial_match("zyzzyva", &re));

    let text = "a chrisr:9000 here";
    let (whole, groups) = match_groups(text.as_bytes(), &re, Anchor::Unanchored).unwrap();
    assert_eq!(&text[whole], "chrisr:9000");
    assert_eq!(strings(groups), ["chrisr:9000", "chrisr", "9000"]);
}

/// A meta-quoted string, interpreted as a pattern, should always match
/// the original unquoted string.
fn test_quote_meta(unquoted: &str) {
    let quoted = escape(unquoted);
    assert!(
        is_full_match(unquoted, &re2(&quoted)),
        "{unquoted}: {quoted}"
    );
}

fn negative_test_quote_meta(unquoted: &str, should_not_match: impl AsRef<[u8]>) {
    let quoted = escape(unquoted);
    assert!(
        !is_full_match(should_not_match, &re2(&quoted)),
        "{unquoted}: {quoted}"
    );
}

#[test]
fn quote_meta_simple() {
    test_quote_meta("foo");
    test_quote_meta("foo.bar");
    test_quote_meta(r"foo\.bar");
    test_quote_meta("[1-9]");
    test_quote_meta("1.5-2.0?");
    test_quote_meta(r"\d");
    test_quote_meta("Who doesn't like ice cream?");
    test_quote_meta("((a|b)c?d*e+[f-h]i)");
    test_quote_meta("((?!)xxx).*yyy");
    test_quote_meta("([");
}

#[test]
fn quote_meta_simple_negative() {
    negative_test_quote_meta("foo", "bar");
    negative_test_quote_meta("...", "bar");
    negative_test_quote_meta(r"\.", ".");
    negative_test_quote_meta(r"\.", "..");
    negative_test_quote_meta("(a)", "a");
    negative_test_quote_meta("(a|b)", "a");
    negative_test_quote_meta("(a|b)", "(a)");
    negative_test_quote_meta("(a|b)", "a|b");
    negative_test_quote_meta("[0-9]", "0");
    negative_test_quote_meta("[0-9]", "0-9");
    negative_test_quote_meta("[0-9]", "[9]");
    negative_test_quote_meta("((?!)xxx)", "xxx");
}

#[test]
fn quote_meta_latin1() {
    let unquoted = b"3\xb2 = 9";
    let quoted = escape(&latin1_pattern(unquoted));
    assert!(is_full_match(unquoted, &pair(&quoted, &latin1())));
}

#[test]
fn quote_meta_utf8() {
    test_quote_meta("Plácido Domingo");
    test_quote_meta("xyz"); // No fancy utf8.
    test_quote_meta("\u{b0}"); // 2-byte utf8 -- a degree symbol.
    test_quote_meta("27\u{b0} degrees"); // As a middle character.
    test_quote_meta("\u{2033}"); // 3-byte utf8 -- a double prime.
    test_quote_meta("\u{1d15f}"); // 4-byte utf8 -- a music note.
    test_quote_meta("27\u{b0}");
    negative_test_quote_meta("27\u{b0}", b"27\\\xc2\\\xb0"); // 2-byte utf8 -- a degree symbol.
}

#[test]
fn quote_meta_has_null() {
    // string with one null character
    test_quote_meta("\0");
    negative_test_quote_meta("\0", "");

    // Don't want null-followed-by-'1' to be interpreted as '\01'.
    test_quote_meta("\x001");
    negative_test_quote_meta("\x001", "\x01");
}

#[test]
fn program_size_big_program() {
    let simple = re2("simple regexp").engine;
    let medium = re2("medium.*regexp").engine;
    let complex = re2("complex.{1,128}regexp").engine;

    assert!(simple.program_size() > 0);
    assert!(medium.program_size() > simple.program_size());
    assert!(complex.program_size() > medium.program_size());

    assert!(simple.reverse_program_size() > 0);
    assert!(medium.reverse_program_size() > simple.reverse_program_size());
    assert!(complex.reverse_program_size() > medium.reverse_program_size());
}

#[test]
#[ignore = "no ProgramFanout: DIFFERENCES.md#c"]
fn program_fanout_big_program() {}

/// Issue 956519: handling empty character sets was causing NULL dereference.
#[test]
fn empty_charset_fuzz() {
    for empty in [r"[^\S\s]", r"[^\S[:space:]]", r"[^\D\d]", r"[^\D[:digit:]]"] {
        assert!(!is_partial_match("abc", &re2(empty)), "{empty}");
    }
}

/// Bitstate assumes that kInstFail instructions in alternations or capture
/// groups have been "compiled away".
#[test]
fn empty_charset_bitstate_assumptions() {
    for nop_empty in [
        r"((((()))))[^\S\s]?",
        r"((((()))))([^\S\s])?",
        r"((((()))))([^\S\s]|[^\S\s])?",
        r"((((()))))(([^\S\s]|[^\S\s])|)",
    ] {
        assert!(is_partial_match("", &re2(nop_empty)), "{nop_empty}");
    }
}

/// `CapturingGroupNames`.
fn numbered_group_names(re: &Regex) -> Vec<(usize, &str)> {
    re.capture_names()
        .enumerate()
        .filter_map(|(i, name)| Some((i, name?)))
        .collect()
}

#[test]
fn capture_named_groups() {
    let re = Regex::new("(hello world)").unwrap();
    assert_eq!(re.captures_len() - 1, 1);
    assert_eq!(numbered_group_names(&re), []);

    let re = Regex::new("(?P<A>expr(?P<B>expr)(?P<C>expr))((expr)(?P<D>expr))").unwrap();
    assert_eq!(re.captures_len() - 1, 6);
    // $4 and $5 are anonymous
    assert_eq!(
        numbered_group_names(&re),
        [(1, "A"), (2, "B"), (3, "C"), (6, "D")]
    );
}

#[test]
fn captured_group_test() {
    let pattern = "directions from (?P<S>.*) to (?P<D>.*)";
    let re = Regex::new(pattern).unwrap();
    assert_eq!(re.captures_len() - 1, 2);
    assert_eq!(numbered_group_names(&re), [(1, "S"), (2, "D")]);
    assert_eq!(
        full_match_groups("directions from mountain view to san jose", &re2(pattern)).unwrap(),
        ["mountain view", "san jose"]
    );
}

#[test]
fn full_match_with_no_args() {
    assert!(is_full_match("h", &re2("h")));
    assert!(is_full_match("hello", &re2("hello")));
    assert!(is_full_match("hello", &re2("h.*o")));
    assert!(!is_full_match("othello", &re2("h.*o"))); // Must be anchored at front
    assert!(!is_full_match("hello!", &re2("h.*o"))); // Must be anchored at end
}

#[test]
fn partial_match() {
    assert!(is_partial_match("x", &re2("x")));
    assert!(is_partial_match("hello", &re2("h.*o")));
    assert!(is_partial_match("othello", &re2("h.*o")));
    assert!(is_partial_match("hello!", &re2("h.*o")));
    assert!(is_partial_match(
        "x",
        &re2("((((((((((((((((((((x))))))))))))))))))))")
    ));
}

#[test]
fn full_match_zero_arg() {
    assert!(is_full_match("1001", &re2(r"\d+")));
}

#[test]
fn full_match_string_arg() {
    assert_eq!(full_match_groups("hello", &re2("h(.*)o")).unwrap(), ["ell"]);
}

#[test]
fn full_match_anchored() {
    // Check that matching is fully anchored
    assert_eq!(full_match_groups("x1001", &re2(r"(\d+)")), None);
    assert_eq!(full_match_groups("1001x", &re2(r"(\d+)")), None);
    assert_eq!(
        full_match_groups("x1001", &re2(r"x(\d+)")).unwrap(),
        ["1001"]
    );
    assert_eq!(
        full_match_groups("1001x", &re2(r"(\d+)x")).unwrap(),
        ["1001"]
    );
}

#[test]
fn full_match_braces() {
    assert!(is_full_match("0abcd", &re2("[0-9a-f+.-]{5,}")));
    assert!(is_full_match("0abcde", &re2("[0-9a-f+.-]{5,}")));
    assert!(!is_full_match("0abc", &re2("[0-9a-f+.-]{5,}")));
}

#[test]
fn complicated() {
    assert!(is_full_match("foo", &re2("foo|bar|[A-Z]")));
    assert!(is_full_match("bar", &re2("foo|bar|[A-Z]")));
    assert!(is_full_match("X", &re2("foo|bar|[A-Z]")));
    assert!(!is_full_match("XY", &re2("foo|bar|[A-Z]")));
}

#[test]
fn full_match_end() {
    // Check full-match handling (needs '$' tacked on internally)
    assert!(is_full_match("fo", &re2("fo|foo")));
    assert!(is_full_match("foo", &re2("fo|foo")));
    assert!(is_full_match("fo", &re2("fo|foo$")));
    assert!(is_full_match("foo", &re2("fo|foo$")));
    assert!(is_full_match("foo", &re2("foo$")));
    assert!(!is_full_match("foo$bar", &re2(r"foo\$")));
    assert!(!is_full_match("fox", &re2("fo|bar")));
}

#[test]
fn full_match_arg_count() {
    assert!(is_full_match("", &re2("")));
    assert_eq!(full_match_groups("1", &re2(r"(\d){1}")).unwrap(), ["1"]);
    for text in [
        "12",
        "123",
        "1234",
        "12345",
        "123456",
        "1234567",
        "1234567890123456",
    ] {
        let digits: Vec<_> = text.split_terminator("").skip(1).collect();
        let re = re2(&r"(\d)".repeat(text.len()));
        assert_eq!(full_match_groups(text, &re).unwrap(), digits);
    }
}

#[test]
fn accessors() {
    // Check the pattern() accessor
    let pattern = "http://([^/]+)/.*";
    assert_eq!(Regex::new(pattern).unwrap().as_str(), pattern);

    // Check RE2 error field.
    assert!(Regex::new("foo").is_ok());
}

#[test]
fn utf8() {
    // Three Japanese characters (nihongo)
    let utf8_string = "\u{65e5}\u{672c}\u{8a9e}";
    let utf8_pattern = ".\u{672c}.";

    // Both should match in either mode, bytes or UTF-8
    assert!(is_full_match(utf8_string, &pair(".........", &latin1())));
    assert!(is_full_match(utf8_string, &re2("...")));

    // Check that '.' matches one byte or UTF-8 character
    // according to the mode.
    let groups = |re| match_groups(utf8_string.as_bytes(), re, Anchor::Unanchored);
    let (byte_re, char_re) = (pair("(.)", &latin1()), re2("(.)"));
    assert_eq!(groups(&byte_re).unwrap().1, [b"\xe6"]);
    assert_eq!(groups(&char_re).unwrap().1, [b"\xe6\x97\xa5"]);

    // Check that string matches itself in either mode
    let pattern = latin1_pattern(utf8_string.as_bytes());
    assert!(is_full_match(utf8_string, &pair(&pattern, &latin1())));
    assert!(is_full_match(utf8_string, &re2(utf8_string)));

    // Check that pattern matches string only in UTF8 mode
    let pattern = latin1_pattern(utf8_pattern.as_bytes());
    assert!(!is_full_match(utf8_string, &pair(&pattern, &latin1())));
    assert!(is_full_match(utf8_string, &re2(utf8_pattern)));
}

/// Check that ungreedy, UTF8 regular expressions don't match when they
/// oughtn't -- see bug 82246.
#[test]
fn ungreedy_utf8() {
    for pattern in [r"\w+X", r"(?U)\w+X"] {
        let target = "a aX";
        assert!(
            !is_full_match(target, &pair(pattern, &latin1())),
            "{pattern}"
        );
        assert!(!is_full_match(target, &re2(pattern)), "{pattern}");
    }
}

#[test]
fn rejects() {
    for pattern in [r"a\1", "a[x", "a[z-a]", "a[[:foobar:]]", "a(b", r"a\"] {
        assert!(Regex::new(pattern).is_err(), "{pattern}");
    }
}

#[test]
fn no_crash() {
    // Test that using a bad regexp doesn't crash.
    assert!(Regex::new(r"a\").is_err());

    // Test that using an enormous regexp doesn't crash
    assert!(Regex::new("(((.{100}){100}){100}){100}").is_err());

    // Test that a crazy regexp still compiles and runs.
    let text = "c".repeat(515) + "x";
    assert!(is_partial_match(text, &re2(".{512}x")));
}

#[test]
fn recursion() {
    // Test that recursion is stopped.
    // This test is PCRE-legacy -- there's no recursion in RE2.
    let bytes = 15 * 1024; // enough to crash PCRE
    let re = re2(r"([a-zA-Z0-9]|-)+(\.([a-zA-Z0-9]|-)+)*(\.)?");
    for pattern in [".", "a", "a.", "ab.", "abc."] {
        // Fill up a string repeating the pattern given
        let domain: String = pattern.chars().cycle().take(bytes).collect();
        // Just make sure it doesn't crash due to too much recursion.
        is_full_match(domain, &re);
    }
}

#[test]
fn big_counted_repetition() {
    // Test that counted repetition works, given tons of memory.
    let options = Options {
        max_mem: 256 << 20,
        ..Options::default()
    };
    let engine = __re2::compile(b".{512}x", &options).unwrap();
    let text = "c".repeat(515) + "x";
    assert!(engine.is_match(text.as_bytes(), 0..text.len(), Anchor::Unanchored));
}

#[test]
fn deep_recursion() {
    // Test for deep stack recursion.  This would fail with a
    // segmentation violation due to stack overflow before pcre was
    // patched.
    // Again, a PCRE legacy test.  RE2 doesn't recurse.
    let comment = format!("x*{}*x", "a".repeat(131_072));
    let re = re2("((?:\\s|xx.*\n|x[*](?:\n|.)*?[*]x)*)");
    assert!(is_full_match(comment, &re));
}

// Suggested by Josh Hyman.  Failed when SearchOnePass was
// not implementing case-folding.
#[test]
fn case_insensitive_match_and_consume() {
    let mut text = "A fish named *Wanda*";
    let re = re2("(?i)([wand]{5})");
    assert!(is_partial_match(text, &re));
    assert!(consume_match(&mut text, &re, Anchor::Unanchored).is_some());
}

/// Bugs introduced by 8622304
#[test]
fn cl8622304() {
    // reported by ingow
    assert!(is_full_match("D", &re2(r"([^\\])")));
    assert!(full_match_groups("D", &re2(r"([^\\])")).is_some());

    // reported by jacobsa
    assert_eq!(
        partial_match_groups(
            "bar:1,0x2F,030,4,5;baz:true;fooby:false,true",
            &re2(r"(\w+)(?::((?:[^;\\]|\\.)*))?;?"),
        )
        .unwrap(),
        ["bar", "1,0x2F,030,4,5"]
    );
}

/// Check that RE2 returns correct regexp pieces on error.
/// In particular, make sure it returns whole runes
/// and that it always reports invalid UTF-8.
/// Also check that Perl error flag piece is big enough.
#[test]
fn error_code_and_arg() {
    let error_tests: [(&CStr, ErrorCode, &str); 18] = [
        (cr"ab\αcd", ErrorCode::ErrorBadEscape, r"\α"),
        (cr"ef\x☺01", ErrorCode::ErrorBadEscape, r"\x☺0"),
        (cr"gh\x1☺01", ErrorCode::ErrorBadEscape, r"\x1☺"),
        (cr"ij\x1", ErrorCode::ErrorBadEscape, r"\x1"),
        (cr"kl\x", ErrorCode::ErrorBadEscape, r"\x"),
        (cr"uv\x{0000☺}", ErrorCode::ErrorBadEscape, r"\x{0000☺"),
        (cr"wx\p{ABC", ErrorCode::ErrorBadCharRange, r"\p{ABC"),
        // used to return (?s but the error is X
        (c"yz(?smiUX:abc)", ErrorCode::ErrorBadPerlOp, "(?smiUX"),
        (c"aa(?sm☺i", ErrorCode::ErrorBadPerlOp, "(?sm☺"),
        (c"bb[abc", ErrorCode::ErrorMissingBracket, "[abc"),
        (c"abc(def", ErrorCode::ErrorMissingParen, "abc(def"),
        (c"abc)def", ErrorCode::ErrorUnexpectedParen, "abc)def"),
        // no argument string returned for invalid UTF-8
        (c"mn\\x1\xff", ErrorCode::ErrorBadUTF8, ""),
        (c"op\xffqr", ErrorCode::ErrorBadUTF8, ""),
        (c"st\\x{00000\xff", ErrorCode::ErrorBadUTF8, ""),
        (c"zz\\p{\xff}", ErrorCode::ErrorBadUTF8, ""),
        (c"zz\\x{00\xff}", ErrorCode::ErrorBadUTF8, ""),
        (c"zz(?P<name\xff>abc)", ErrorCode::ErrorBadUTF8, ""),
    ];
    for (regexp, error_code, error_arg) in error_tests {
        let error = __re2::compile(regexp.to_bytes(), &Options::default()).unwrap_err();
        assert_eq!(error.code(), error_code, "{regexp:?}");
        assert_eq!(error.arg(), error_arg.as_bytes(), "{regexp:?}");
    }
}

/// Check that "never match \n" mode never matches \n.
#[test]
fn never_newline() {
    let options = Options {
        never_nl: true,
        ..Options::default()
    };
    for (regexp, text, expected) in [
        ("(.*)", "abc\ndef\nghi\n", Some("abc")),
        ("(?s)(abc.*def)", "abc\ndef\n", None),
        ("(abc(.|\n)*def)", "abc\ndef\n", None),
        ("(abc[^x]*def)", "abc\ndef\n", None),
        ("(abc[^x]*def)", "abczzzdef\ndef\n", Some("abczzzdef")),
    ] {
        let groups = partial_match_groups(text, &pair(regexp, &options));
        assert_eq!(groups.map(|groups| groups[0]), expected, "{regexp:?}");
    }
}

// Check that dot_nl option works.
#[test]
fn dot_nl() {
    let mut options = Options {
        dot_nl: true,
        ..Options::default()
    };
    assert!(is_partial_match("\n", &pair(".", &options)));
    assert!(!is_partial_match("\n", &pair("(?-s).", &options)));
    options.never_nl = true;
    assert!(!is_partial_match("\n", &pair(".", &options)));
}

/// Check that there are no capturing groups in "never capture" mode.
#[test]
fn never_capture() {
    let re = RegexBuilder::new("(r)(e)").never_capture(true).build();
    assert_eq!(re.unwrap().captures_len() - 1, 0);
}

/// Bitstate bug was looking at submatch[0] even if nsubmatch == 0.
/// Triggered by a failed DFA search falling back to Bitstate when
/// using Match with a NULL submatch set.  Bitstate tried to read
/// the submatch[0] entry even if nsubmatch was 0.
#[test]
fn bitstate_capture_bug() {
    let options = Options {
        max_mem: 20000,
        ..Options::default()
    };
    let engine = __re2::compile(b"(_________$)", &options).unwrap();
    let text = b"xxxxxxxxxxxxxxxxxxxxxxxxxx_________x";
    assert!(!engine.is_match(text, 0..text.len(), Anchor::Unanchored));
}

/// C++ version of bug 609710.
#[test]
fn unicode_classes() {
    let text = "ABCDEFGHI譚永鋒";

    assert!(is_full_match("A", &re2(r"\p{L}")));
    assert!(is_full_match("A", &re2(r"\p{Lu}")));
    assert!(!is_full_match("A", &re2(r"\p{Ll}")));
    assert!(!is_full_match("A", &re2(r"\P{L}")));
    assert!(!is_full_match("A", &re2(r"\P{Lu}")));
    assert!(is_full_match("A", &re2(r"\P{Ll}")));

    for c in ["譚", "永", "鋒"] {
        assert!(is_full_match(c, &re2(r"\p{L}")));
        assert!(!is_full_match(c, &re2(r"\p{Lu}")));
        assert!(!is_full_match(c, &re2(r"\p{Ll}")));
        assert!(!is_full_match(c, &re2(r"\P{L}")));
        assert!(is_full_match(c, &re2(r"\P{Lu}")));
        assert!(is_full_match(c, &re2(r"\P{Ll}")));
    }

    let groups = |pattern| partial_match_groups(text, &re2(pattern));
    assert_eq!(groups("(.).*?(.).*?(.)").unwrap(), ["A", "B", "C"]);
    assert_eq!(groups(r"(.).*?([\p{L}]).*?(.)").unwrap(), ["A", "B", "C"]);
    assert_eq!(groups(r"\P{L}"), None);
    assert_eq!(groups(r"(.).*?([\p{Lu}]).*?(.)").unwrap(), ["A", "B", "C"]);
    assert_eq!(groups(r"[^\p{Lu}\p{Lo}]"), None);
    assert_eq!(
        groups(r".*(.).*?([\p{Lu}\p{Lo}]).*?(.)").unwrap(),
        ["譚", "永", "鋒"]
    );
}

#[test]
fn bug1816809() {
    let re = re2("(((((llx((-3)|(4)))(;(llx((-3)|(4))))*))))");
    let mut piece = "llx-3;llx4";
    assert!(consume_match(&mut piece, &re, Anchor::Start).is_some());
}

#[test]
fn bug3061120() {
    let re = re2(r"(?i)\W");
    assert!(!is_partial_match("x", &re)); // always worked
    assert!(!is_partial_match("k", &re)); // broke because of kelvin
    assert!(!is_partial_match("s", &re)); // broke because of latin long s
}

#[test]
fn capturing_group_names() {
    // Opening parentheses annotated with group IDs:
    //                    12    3        45   6         7
    let re = Regex::new("((abc)(?P<G2>)|((e+)(?P<G2>.*)(?P<G1>u+)))").unwrap();
    assert_eq!(numbered_group_names(&re), [(3, "G2"), (6, "G2"), (7, "G1")]);
}

#[test]
#[ignore = "no Regexp: DIFFERENCES.md#c"]
fn regexp_to_string_loss_of_anchor() {}

#[test]
fn bug10131674() {
    // Some of these escapes describe values that do not fit in a byte.
    let pattern = r"\140\440\174\271\150\656\106\201\004\332";
    let re = bytes::RegexBuilder::new(pattern).latin1(true).build();
    assert!(re.is_err());
}

#[test]
fn bug18391750() {
    // Stray write past end of match_ in nfa.cc, caught by fuzzing + address sanitizer.
    let t = b"\x28\x28\xfc\xfc\x08\x08\x26\x26\x28\xc2\x9b\xc5\xc5\xd4\x8f\x8f\x69\x69\
        \xe7\x29\x7b\x37\x31\x31\x7d\xae\x7c\x7c\xf3\x29\xae\xae\x2e\x2a\x29";
    let options = Options {
        longest_match: true,
        dot_nl: true,
        case_sensitive: false,
        ..latin1()
    };
    let engine = __re2::compile(t, &options).unwrap();
    engine.is_match(t, 0..t.len(), Anchor::Unanchored);
}

#[test]
fn bug18458852() {
    // Bug in parser accepting invalid (too large) rune,
    // causing compiler to fail in ABSL_DCHECK() in UTF-8
    // character class code.
    let b = b"\x28\x05\x05\x41\x41\x28\x24\x5b\x5e\xf5\x87\x87\x90\x29\x5d\x29\x29";
    assert!(__re2::compile(b, &Options::default()).is_err());
}

#[test]
fn bug18523943() {
    // Bug in BitState: case kFailInst failed the match entirely.
    let a = b"\x29\x29\x24";
    let b = b"\x28\x0a\x2a\x2a\x29";
    let options = Options {
        posix_syntax: true,
        longest_match: true,
        literal: false,
        never_nl: true,
        ..latin1()
    };
    let engine = __re2::compile(b, &options).unwrap();
    let mut slots = __re2::SlotBuf::new(4);
    assert!(engine.search_slot_buf(a, 0..a.len(), Anchor::Unanchored, &mut slots));
}

#[test]
fn bug21371806() {
    // Bug in parser accepting Unicode groups in Latin-1 mode,
    // causing compiler to fail in ABSL_DCHECK() in prog.cc.
    let re = bytes::RegexBuilder::new(r"g\p{Zl}]").latin1(true).build();
    assert!(re.is_ok());
}

#[test]
#[ignore = r"\C needs Latin-1: DIFFERENCES.md#c-works-only-in-latin-1-mode"]
fn bug26356109() {
    // Bug in parser caused by factoring of common prefixes in alternations.

    // In the past, this was factored to "a\\C*?[bc]". Thus, the automaton would
    // consume "ab" and then stop (when unanchored) whereas it should consume all
    // of "abc" as per first-match semantics.
    let re = re2(r"a\C*?c|a\C*?b");
    for anchor in [Anchor::Unanchored, Anchor::Both] {
        let (whole, _) = match_groups(b"abc", &re, anchor).unwrap();
        assert_eq!(whole, 0..3, "{anchor:?}");
    }
}

#[test]
fn issue104() {
    // RE2::GlobalReplace always advanced by one byte when the empty string was
    // matched, which would clobber any rune that is longer than one byte.
    for (text, pattern, rewrite, expected) in [
        ("bc", "a*", "d", "dbdcd"),
        ("ąć", "Ć*", "Ĉ", "ĈąĈćĈ"),
        ("人类", "大*", "小", "小人小类小"),
    ] {
        let re = Regex::new(pattern).unwrap();
        assert_eq!(re.find_iter(text).count(), 3);
        assert_eq!(re.replace_all(text, rewrite), expected);
    }
}

#[test]
fn issue310() {
    // (?:|a)* matched more text than (?:|a)+ did.
    for pattern in ["(?:|a)*", "(?:|a)+"] {
        let (whole, _) = match_groups(b"aaa", &re2(pattern), Anchor::Unanchored).unwrap();
        assert_eq!(whole, 0..0, "{pattern}");
    }
}

#[test]
fn issue477() {
    // Regexp::LeadingString didn't output Latin1 into flags.
    // In the given pattern, 0xA5 should be factored out, but
    // shouldn't lose its Latin1-ness in the process. Because
    // that was happening, the prefix for accel was 0xC2 0xA5
    // instead of 0xA5. Note that the former doesn't occur in
    // the given input and so replacements weren't occurring.
    let text = b"\xa5\xd1\xa5\xd1\x61\x63\xa5\x64";
    let re = pair(&latin1_pattern(b"\xa5\xd1|\xa5\x64"), &latin1());
    assert_eq!(re.find_iter(text).count(), 3);
    assert_eq!(re.replace_all(text, &b""[..]).as_ref(), b"\x61\x63");
}
