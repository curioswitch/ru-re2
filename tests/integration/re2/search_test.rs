// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

// Includes work from:
//
// Copyright 2006-2007 The RE2 Authors.  All Rights Reserved.
// Use of this source code is governed by a BSD-style
// license that can be found in the LICENSE file.

//! Port of RE2's `re2/testing/search_test.cc` and of the parts of
//! `re2/testing/tester.cc` that it uses. RE2 compares its engines with each
//! other. This port compares the string, byte and range searches, and checks
//! them against the matches that RE2 finds.

use ru_re2::__re2::{Encoding, Options};
use ru_re2_test::{Anchor, Pair};

use super::{ANY_BYTE, assert_skipped, check, check_context, check_range};

/// A pattern and a text, with RE2's leftmost match and its match of the whole
/// text.
type RegexpTest = (&'static str, &'static str, &'static str, &'static str);

const SIMPLE_TESTS: &[RegexpTest] = &[
    ("a", "a", "0-1", "0-1"),
    ("a", "zyzzyva", "6-7", "-"),
    ("a+", "aa", "0-2", "0-2"),
    ("(a+|b)+", "ab", "0-2 1-2", "0-2 1-2"),
    ("ab|cd", "xabcdx", "1-3", "-"),
    ("h.*od?", "hello\ngoodbye\n", "0-5", "-"),
    ("h.*o", "hello\ngoodbye\n", "0-5", "-"),
    ("h.*o", "goodbye\nhello\n", "8-13", "-"),
    ("h.*o", "hello world", "0-8", "-"),
    ("h.*o", "othello, world", "2-11", "-"),
    (r"[^\s\S]", "aaaaaaa", "-", "-"),
    ("a", "aaaaaaa", "0-1", "-"),
    ("a*", "aaaaaaa", "0-7", "0-7"),
    ("a*", "", "0-0", "0-0"),
    ("ab|cd", "xabcdx", "1-3", "-"),
    ("a", "cab", "1-2", "-"),
    ("a*b", "cab", "1-3", "-"),
    (
        "((((((((((((((((((((x))))))))))))))))))))",
        "x",
        "0-1 0-1 0-1 0-1 0-1 0-1 0-1 0-1 0-1 0-1 0-1 0-1 0-1 0-1 0-1 0-1 0-1 0-1 0-1 0-1 0-1",
        "0-1 0-1 0-1 0-1 0-1 0-1 0-1 0-1 0-1 0-1 0-1 0-1 0-1 0-1 0-1 0-1 0-1 0-1 0-1 0-1 0-1",
    ),
    ("[abcd]", "xxxabcdxxx", "3-4", "-"),
    ("[^x]", "xxxabcdxxx", "3-4", "-"),
    ("[abcd]+", "xxxabcdxxx", "3-7", "-"),
    ("[^x]+", "xxxabcdxxx", "3-7", "-"),
    ("(fo|foo)", "fo", "0-2 0-2", "0-2 0-2"),
    ("(foo|fo)", "foo", "0-3 0-3", "0-3 0-3"),
    ("aa", "aA", "-", "-"),
    ("a", "Aa", "1-2", "-"),
    ("a", "A", "-", "-"),
    ("ABC", "abc", "-", "-"),
    ("abc", "XABCY", "-", "-"),
    ("ABC", "xabcy", "-", "-"),
    // Make sure ^ and $ work.
    // The pathological cases didn't work
    // in the original grep code.
    ("foo|bar|[A-Z]", "foo", "0-3", "0-3"),
    ("^(foo|bar|[A-Z])", "foo", "0-3 0-3", "0-3 0-3"),
    ("(foo|bar|[A-Z])$", "foo\n", "-", "-"),
    ("(foo|bar|[A-Z])$", "foo", "0-3 0-3", "0-3 0-3"),
    ("^(foo|bar|[A-Z])$", "foo\n", "-", "-"),
    ("^(foo|bar|[A-Z])$", "foo", "0-3 0-3", "0-3 0-3"),
    ("^(foo|bar|[A-Z])$", "bar", "0-3 0-3", "0-3 0-3"),
    ("^(foo|bar|[A-Z])$", "X", "0-1 0-1", "0-1 0-1"),
    ("^(foo|bar|[A-Z])$", "XY", "-", "-"),
    ("^(fo|foo)$", "fo", "0-2 0-2", "0-2 0-2"),
    ("^(fo|foo)$", "foo", "0-3 0-3", "0-3 0-3"),
    ("^^(fo|foo)$", "fo", "0-2 0-2", "0-2 0-2"),
    ("^^(fo|foo)$", "foo", "0-3 0-3", "0-3 0-3"),
    ("^$", "", "0-0", "0-0"),
    ("^$", "x", "-", "-"),
    ("^^$", "", "0-0", "0-0"),
    ("^$$", "", "0-0", "0-0"),
    ("^^$", "x", "-", "-"),
    ("^$$", "x", "-", "-"),
    ("^^$$", "", "0-0", "0-0"),
    ("^^$$", "x", "-", "-"),
    ("^^^^^^^^$$$$$$$$", "", "0-0", "0-0"),
    ("^", "x", "0-0", "-"),
    ("$", "x", "1-1", "-"),
    // Word boundaries.
    (r"\bfoo\b", "nofoo foo that", "6-9", "-"),
    (r"a\b", "faoa x", "3-4", "-"),
    (r"\bbar", "bar x", "0-3", "-"),
    (r"\bbar", "foo\nbar x", "4-7", "-"),
    (r"bar\b", "foobar", "3-6", "-"),
    (r"bar\b", "foobar\nxxx", "3-6", "-"),
    (r"(foo|bar|[A-Z])\b", "foo", "0-3 0-3", "0-3 0-3"),
    (r"(foo|bar|[A-Z])\b", "foo\n", "0-3 0-3", "-"),
    (r"\b", "", "-", "-"),
    (r"\b", "x", "0-0", "-"),
    (r"\b(foo|bar|[A-Z])", "foo", "0-3 0-3", "0-3 0-3"),
    (r"\b(foo|bar|[A-Z])\b", "X", "0-1 0-1", "0-1 0-1"),
    (r"\b(foo|bar|[A-Z])\b", "XY", "-", "-"),
    (r"\b(foo|bar|[A-Z])\b", "bar", "0-3 0-3", "0-3 0-3"),
    (r"\b(foo|bar|[A-Z])\b", "foo", "0-3 0-3", "0-3 0-3"),
    (r"\b(foo|bar|[A-Z])\b", "foo\n", "0-3 0-3", "-"),
    (r"\b(foo|bar|[A-Z])\b", "ffoo bbar N x", "10-11 10-11", "-"),
    (r"\b(fo|foo)\b", "fo", "0-2 0-2", "0-2 0-2"),
    (r"\b(fo|foo)\b", "foo", "0-3 0-3", "0-3 0-3"),
    (r"\b\b", "", "-", "-"),
    (r"\b\b", "x", "0-0", "-"),
    (r"\b$", "", "-", "-"),
    (r"\b$", "x", "1-1", "-"),
    (r"\b$", "y x", "3-3", "-"),
    (r"\b.$", "x", "0-1", "0-1"),
    (r"^\b(fo|foo)\b", "fo", "0-2 0-2", "0-2 0-2"),
    (r"^\b(fo|foo)\b", "foo", "0-3 0-3", "0-3 0-3"),
    (r"^\b", "", "-", "-"),
    (r"^\b", "x", "0-0", "-"),
    (r"^\b\b", "", "-", "-"),
    (r"^\b\b", "x", "0-0", "-"),
    (r"^\b$", "", "-", "-"),
    (r"^\b$", "x", "-", "-"),
    (r"^\b.$", "x", "0-1", "0-1"),
    (r"^\b.\b$", "x", "0-1", "0-1"),
    (r"^^^^^^^^\b$$$$$$$", "", "-", "-"),
    (r"^^^^^^^^\b.$$$$$$", "x", "0-1", "0-1"),
    (r"^^^^^^^^\b$$$$$$$", "x", "-", "-"),
    // Non-word boundaries.
    (r"\Bfoo\B", "n foo xfoox that", "7-10", "-"),
    (r"a\B", "faoa x", "1-2", "-"),
    (r"\Bbar", "bar x", "-", "-"),
    (r"\Bbar", "foo\nbar x", "-", "-"),
    (r"bar\B", "foobar", "-", "-"),
    (r"bar\B", "foobar\nxxx", "-", "-"),
    (r"(foo|bar|[A-Z])\B", "foox", "0-3 0-3", "-"),
    (r"(foo|bar|[A-Z])\B", "foo\n", "-", "-"),
    (r"\B", "", "0-0", "0-0"),
    (r"\B", "x", "-", "-"),
    (r"\B(foo|bar|[A-Z])", "foo", "-", "-"),
    (r"\B(foo|bar|[A-Z])\B", "xXy", "1-2 1-2", "-"),
    (r"\B(foo|bar|[A-Z])\B", "XY", "-", "-"),
    (r"\B(foo|bar|[A-Z])\B", "XYZ", "1-2 1-2", "-"),
    (r"\B(foo|bar|[A-Z])\B", "abara", "1-4 1-4", "-"),
    (r"\B(foo|bar|[A-Z])\B", "xfoo_", "1-4 1-4", "-"),
    (r"\B(foo|bar|[A-Z])\B", "xfoo\n", "-", "-"),
    (r"\B(foo|bar|[A-Z])\B", "foo bar vNx", "9-10 9-10", "-"),
    (r"\B(fo|foo)\B", "xfoo", "1-3 1-3", "-"),
    (r"\B(foo|fo)\B", "xfooo", "1-4 1-4", "-"),
    (r"\B\B", "", "0-0", "0-0"),
    (r"\B\B", "x", "-", "-"),
    (r"\B$", "", "0-0", "0-0"),
    (r"\B$", "x", "-", "-"),
    (r"\B$", "y x", "-", "-"),
    (r"\B.$", "x", "-", "-"),
    (r"^\B(fo|foo)\B", "fo", "-", "-"),
    (r"^\B(fo|foo)\B", "foo", "-", "-"),
    (r"^\B", "", "0-0", "0-0"),
    (r"^\B", "x", "-", "-"),
    (r"^\B\B", "", "0-0", "0-0"),
    (r"^\B\B", "x", "-", "-"),
    (r"^\B$", "", "0-0", "0-0"),
    (r"^\B$", "x", "-", "-"),
    (r"^\B.$", "x", "-", "-"),
    (r"^\B.\B$", "x", "-", "-"),
    (r"^^^^^^^^\B$$$$$$$", "", "0-0", "0-0"),
    (r"^^^^^^^^\B.$$$$$$", "x", "-", "-"),
    (r"^^^^^^^^\B$$$$$$$", "x", "-", "-"),
    // PCRE uses only ASCII for \b computation.
    // All non-ASCII are *not* word characters.
    (r"\bx\b", "x", "0-1", "0-1"),
    (r"\bx\b", "x>", "0-1", "-"),
    (r"\bx\b", "<x", "1-2", "-"),
    (r"\bx\b", "<x>", "1-2", "-"),
    (r"\bx\b", "ax", "-", "-"),
    (r"\bx\b", "xb", "-", "-"),
    (r"\bx\b", "axb", "-", "-"),
    (r"\bx\b", "«x", "2-3", "-"),
    (r"\bx\b", "x»", "0-1", "-"),
    (r"\bx\b", "«x»", "2-3", "-"),
    (r"\bx\b", "axb", "-", "-"),
    (r"\bx\b", "áxβ", "2-3", "-"),
    (r"\Bx\B", "axb", "1-2", "-"),
    (r"\Bx\B", "áxβ", "-", "-"),
    // Weird boundary cases.
    ("^$^$", "", "0-0", "0-0"),
    ("^$^", "", "0-0", "0-0"),
    ("$^$", "", "0-0", "0-0"),
    ("^$^$", "x", "-", "-"),
    ("^$^", "x", "-", "-"),
    ("$^$", "x", "-", "-"),
    ("^$^$", "x\ny", "-", "-"),
    ("^$^", "x\ny", "-", "-"),
    ("$^$", "x\ny", "-", "-"),
    ("^$^$", "x\n\ny", "-", "-"),
    ("^$^", "x\n\ny", "-", "-"),
    ("$^$", "x\n\ny", "-", "-"),
    (r"^(foo\$)$", "foo$bar", "-", "-"),
    (r"(foo\$)", "foo$bar", "0-4 0-4", "-"),
    ("^...$", "abc", "0-3", "0-3"),
    // UTF-8
    ("^本$", "本", "0-3", "0-3"),
    ("^...$", "日本語", "0-9", "0-9"),
    ("^...$", ".本.", "0-5", "0-5"),
    (r"^\C\C\C$", "本", "0-3", "0-3"),
    (r"^\C$", "本", "-", "-"),
    (r"^\C\C\C$", "日本語", "-", "-"),
    // Latin1
    ("^...$", "日本語", "0-9", "0-9"),
    ("^.........$", "日本語", "-", "-"),
    ("^...$", ".本.", "0-5", "0-5"),
    ("^.....$", ".本.", "-", "-"),
    // Perl v Posix
    (r"\B(fo|foo)\B", "xfooo", "1-3 1-3", "-"),
    ("(fo|foo)", "foo", "0-2 0-2", "0-3 0-3"),
    // Octal escapes.
    (r"\141", "a", "0-1", "0-1"),
    (r"\060", "0", "0-1", "0-1"),
    (r"\0600", "00", "0-2", "0-2"),
    (r"\608", "08", "0-2", "0-2"),
    (r"\01", "\x01", "0-1", "0-1"),
    (r"\018", "\x018", "0-2", "0-2"),
    // Hexadecimal escapes
    (r"\x{61}", "a", "0-1", "0-1"),
    (r"\x61", "a", "0-1", "0-1"),
    (r"\x{00000061}", "a", "0-1", "0-1"),
    // Unicode scripts.
    (r"\p{Greek}+", "aαβb", "1-5", "-"),
    (r"\P{Greek}+", "aαβb", "0-1", "-"),
    (r"\p{^Greek}+", "aαβb", "0-1", "-"),
    (r"\P{^Greek}+", "aαβb", "1-5", "-"),
    // Unicode properties.  Nd is decimal number.  N is any number.
    ("[^0-9]+", "abc123", "0-3", "-"),
    (r"\p{Nd}+", "abc123²³¼½¾₀₉", "3-6", "-"),
    (r"\p{^Nd}+", "abc123²³¼½¾₀₉", "0-3", "-"),
    (r"\P{Nd}+", "abc123²³¼½¾₀₉", "0-3", "-"),
    (r"\P{^Nd}+", "abc123²³¼½¾₀₉", "3-6", "-"),
    (r"\pN+", "abc123²³¼½¾₀₉", "3-22", "-"),
    (r"\p{N}+", "abc123²³¼½¾₀₉", "3-22", "-"),
    (r"\p{^N}+", "abc123²³¼½¾₀₉", "0-3", "-"),
    (r"\p{Any}+", "abc123", "0-6", "0-6"),
    // Character classes & case folding.
    // matches @Aa but not B
    ("(?i)[@-A]+", "@AaB", "0-3", "-"),
    ("(?i)[A-Z]+", "aAzZ", "0-4", "0-4"),
    // \\ is between A-Z and a-z -
    (r"(?i)[^\\]+", r"Aa\", "0-2", "-"),
    // splits the ranges in an interesting way.

    // would like to use, but PCRE mishandles in full-match, non-greedy mode
    // { "(?i)[\\\\]+", "Aa" },
    (
        "(?i)[acegikmoqsuwy]+",
        "acegikmoqsuwyACEGIKMOQSUWY",
        "0-26",
        "0-26",
    ),
    // Character classes & case folding.
    ("[@-A]+", "@AaB", "0-2", "-"),
    ("[A-Z]+", "aAzZ", "1-2", "-"),
    (r"[^\\]+", r"Aa\", "0-2", "-"),
    (
        "[acegikmoqsuwy]+",
        "acegikmoqsuwyACEGIKMOQSUWY",
        "0-13",
        "-",
    ),
    // Anchoring.  (^abc in aabcdef was a former bug)
    // The tester checks for a match in the text and
    // subpieces of the text with a byte removed on either side.
    ("^abc", "abcdef", "0-3", "-"),
    ("^abc", "aabcdef", "-", "-"),
    ("^[ay]*[bx]+c", "abcdef", "0-3", "-"),
    ("^[ay]*[bx]+c", "aabcdef", "0-4", "-"),
    ("def$", "abcdef", "3-6", "-"),
    ("def$", "abcdeff", "-", "-"),
    ("d[ex][fy]$", "abcdef", "3-6", "-"),
    ("d[ex][fy]$", "abcdeff", "-", "-"),
    ("[dz][ex][fy]$", "abcdef", "3-6", "-"),
    ("[dz][ex][fy]$", "abcdeff", "-", "-"),
    ("(?m)^abc", "abcdef", "0-3", "-"),
    ("(?m)^abc", "aabcdef", "-", "-"),
    ("(?m)^[ay]*[bx]+c", "abcdef", "0-3", "-"),
    ("(?m)^[ay]*[bx]+c", "aabcdef", "0-4", "-"),
    ("(?m)def$", "abcdef", "3-6", "-"),
    ("(?m)def$", "abcdeff", "-", "-"),
    ("(?m)d[ex][fy]$", "abcdef", "3-6", "-"),
    ("(?m)d[ex][fy]$", "abcdeff", "-", "-"),
    ("(?m)[dz][ex][fy]$", "abcdef", "3-6", "-"),
    ("(?m)[dz][ex][fy]$", "abcdeff", "-", "-"),
    ("^", "a", "0-0", "-"),
    ("^^", "a", "0-0", "-"),
    // Context.
    // The tester checks for a match in the text and
    // subpieces of the text with a byte removed on either side.
    ("a", "a", "0-1", "0-1"),
    ("ab*", "a", "0-1", "0-1"),
    (r"a\C*", "a", "0-1", "0-1"),
    (r"a\C+", "a", "-", "-"),
    (r"a\C?", "a", "0-1", "0-1"),
    (r"a\C*?", "a", "0-1", "0-1"),
    (r"a\C+?", "a", "-", "-"),
    (r"a\C??", "a", "0-1", "0-1"),
    // Former bugs.
    (r"a\C*|ba\C", "baba", "0-3", "-"),
    (r"\w*I\w*", "Inc.", "0-3", "-"),
    ("(?:|a)*", "aaa", "0-0", "0-3"),
    ("(?:|a)+", "aaa", "0-0", "0-3"),
];

/// The cases above that RE2 matches differently in multiline mode.
const MULTI_LINE: &[RegexpTest] = &[
    ("(foo|bar|[A-Z])$", "foo\n", "0-3 0-3", "-"),
    ("^(foo|bar|[A-Z])$", "foo\n", "0-3 0-3", "-"),
    ("^$^$", "x\n\ny", "2-2", "-"),
    ("^$^", "x\n\ny", "2-2", "-"),
    ("$^$", "x\n\ny", "2-2", "-"),
];

/// The cases above that RE2 matches differently in nongreedy mode.
const NON_GREEDY: &[RegexpTest] = &[
    ("a+", "aa", "0-1", "0-2"),
    ("(a+|b)+", "ab", "0-1 0-1", "0-2 1-2"),
    ("h.*o", "hello world", "0-5", "-"),
    ("h.*o", "othello, world", "2-7", "-"),
    ("a*", "aaaaaaa", "0-0", "0-7"),
    ("[abcd]+", "xxxabcdxxx", "3-4", "-"),
    ("[^x]+", "xxxabcdxxx", "3-4", "-"),
    (r"\p{Greek}+", "aαβb", "1-3", "-"),
    (r"\P{^Greek}+", "aαβb", "1-3", "-"),
    ("[^0-9]+", "abc123", "0-1", "-"),
    (r"\p{Nd}+", "abc123²³¼½¾₀₉", "3-4", "-"),
    (r"\p{^Nd}+", "abc123²³¼½¾₀₉", "0-1", "-"),
    (r"\P{Nd}+", "abc123²³¼½¾₀₉", "0-1", "-"),
    (r"\P{^Nd}+", "abc123²³¼½¾₀₉", "3-4", "-"),
    (r"\pN+", "abc123²³¼½¾₀₉", "3-4", "-"),
    (r"\p{N}+", "abc123²³¼½¾₀₉", "3-4", "-"),
    (r"\p{^N}+", "abc123²³¼½¾₀₉", "0-1", "-"),
    (r"\p{Any}+", "abc123", "0-1", "0-6"),
    ("(?i)[@-A]+", "@AaB", "0-1", "-"),
    ("(?i)[A-Z]+", "aAzZ", "0-1", "0-4"),
    (r"(?i)[^\\]+", r"Aa\", "0-1", "-"),
    (
        "(?i)[acegikmoqsuwy]+",
        "acegikmoqsuwyACEGIKMOQSUWY",
        "0-1",
        "0-26",
    ),
    ("[@-A]+", "@AaB", "0-1", "-"),
    (r"[^\\]+", r"Aa\", "0-1", "-"),
    ("[acegikmoqsuwy]+", "acegikmoqsuwyACEGIKMOQSUWY", "0-1", "-"),
    (r"\w*I\w*", "Inc.", "0-1", "-"),
];

/// The cases above that RE2 matches differently in Latin-1.
const LATIN1: &[RegexpTest] = &[
    ("^...$", "日本語", "-", "-"),
    ("^...$", ".本.", "-", "-"),
    ("^.........$", "日本語", "0-9", "0-9"),
    ("^.....$", ".本.", "0-5", "0-5"),
    (r"\p{Greek}+", "aαβb", "-", "-"),
    (r"\P{Greek}+", "aαβb", "0-6", "0-6"),
    (r"\p{^Greek}+", "aαβb", "0-6", "0-6"),
    (r"\P{^Greek}+", "aαβb", "-", "-"),
    (r"\pN+", "abc123²³¼½¾₀₉", "3-6", "-"),
    (r"\p{N}+", "abc123²³¼½¾₀₉", "3-6", "-"),
];

/// The cases above whose longest match in RE2 is not the first one.
const LONGEST_MATCH: &[RegexpTest] = &[
    (r"\B(fo|foo)\B", "xfooo", "1-4 1-4", "-"),
    ("(fo|foo)", "foo", "0-3 0-3", "0-3 0-3"),
    ("(?:|a)*", "aaa", "0-3", "0-3"),
    ("(?:|a)+", "aaa", "0-3", "0-3"),
];

/// `parse_modes`: whether each mode is multiline, nongreedy and Latin-1.
const PARSE_MODES: &[(bool, bool, bool)] = &[
    (false, false, false),
    (false, false, true),
    (true, false, false),
    (true, true, false),
    (true, false, true),
];

/// `TestRegexpOnText`.
fn test_regexp_on_text(regexp: &str, text: &str) {
    for &(multi_line, non_greedy, latin1) in PARSE_MODES {
        // The tester adds the flags to the pattern in the same way.
        let mut pattern = regexp.to_owned();
        if multi_line {
            pattern.insert_str(0, "(?m)");
        }
        if non_greedy {
            pattern.insert_str(0, "(?U)");
        }
        for longest_match in [false, true] {
            let mut options = Options {
                longest_match,
                ..Options::default()
            };
            let mut pattern = pattern.clone();
            if latin1 {
                options.encoding = Encoding::Latin1;
                pattern = pattern.bytes().map(char::from).collect();
            } else if regexp.contains(r"\C") {
                assert_skipped(pattern.as_bytes(), &options, ANY_BYTE);
                continue;
            }

            let &(_, _, found, full) = [
                (longest_match, LONGEST_MATCH),
                (non_greedy && !longest_match, NON_GREEDY),
                (latin1, LATIN1),
                (multi_line, MULTI_LINE),
                (true, SIMPLE_TESTS),
            ]
            .into_iter()
            .filter(|&(applies, _)| applies)
            .flat_map(|(_, tests)| tests)
            .find(|test| (test.0, test.1) == (regexp, text))
            .expect("the last table has every case");
            check(&options, &pattern, text, found, full);
            // Search without the first or the last byte.
            if !text.is_empty() {
                check_context(&options, &pattern, text, 1..text.len());
                check_context(&options, &pattern, text, 0..text.len() - 1);
            }
        }
    }
}

#[test]
fn search_tests() {
    for &(regexp, text, _, _) in SIMPLE_TESTS {
        test_regexp_on_text(regexp, text);
    }
}

/// RE2's matches in some of the texts above without the first or last byte.
#[test]
fn context() {
    for (pattern, text, range, found, full) in [
        ("^", "a", 1..1, "-", "-"),
        ("$", "x", 0..0, "-", "-"),
        ("^$", "x", 0..0, "-", "-"),
        ("^$", "x", 1..1, "-", "-"),
        ("^abc", "aabcdef", 1..7, "-", "-"),
        ("(?m)^abc", "aabcdef", 1..7, "-", "-"),
        ("^[ay]*[bx]+c", "abcdef", 1..6, "-", "-"),
        ("def$", "abcdeff", 0..6, "-", "-"),
        ("(?m)def$", "abcdeff", 0..6, "-", "-"),
        ("(foo|bar|[A-Z])$", "foo\n", 0..3, "-", "-"),
        ("^(fo|foo)$", "foo", 0..2, "-", "-"),
        (r"\b", "x", 0..0, "0-0", "0-0"),
        (r"\b", "x", 1..1, "1-1", "1-1"),
        (r"\b$", "x", 1..1, "1-1", "1-1"),
        (r"^\b", "x", 0..0, "0-0", "0-0"),
        (r"\bx\b", "ax", 1..2, "-", "-"),
        (r"\bx\b", "xb", 0..1, "-", "-"),
        (r"\b(fo|foo)\b", "foo", 0..2, "-", "-"),
        (
            r"\b(foo|bar|[A-Z])\b",
            "ffoo bbar N x",
            1..13,
            "10-11 10-11",
            "-",
        ),
        (r"\B", "x", 0..0, "-", "-"),
        (r"\B", "x", 1..1, "-", "-"),
        (r"\Bx\B", "axb", 0..2, "1-2", "-"),
        (r"\Bx\B", "axb", 1..3, "1-2", "-"),
        (r"(foo|bar|[A-Z])\B", "foox", 0..3, "0-3 0-3", "0-3 0-3"),
        (r"\B(foo|fo)\B", "xfooo", 0..4, "1-4 1-4", "-"),
        (r"\B(fo|foo)\B", "xfooo", 1..5, "1-3 1-3", "-"),
    ] {
        let re = Pair::new(pattern).unwrap();
        let text = text.as_bytes();
        for (anchor, expected) in [(Anchor::Unanchored, found), (Anchor::Both, full)] {
            check_range(&re, text, range.clone(), anchor, expected, pattern);
        }
    }
}
