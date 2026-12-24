// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

// Includes work from:
//
// Copyright 2006 The RE2 Authors.  All Rights Reserved.
// Use of this source code is governed by a BSD-style
// license that can be found in the LICENSE file.

//! Port of RE2's `re2/testing/parse_test.cc`.
//!
//! The tables have the parse tree that RE2 expects for each pattern, but only
//! compilation is checked. The comparisons of trees and of `ToString` are
//! skipped because ru-re2 has no `Regexp` (DIFFERENCES.md#c). `syntax.rs`
//! checks how patterns like these match.

use std::ffi::CStr;

use ru_re2::__re2::{self, Encoding, Error, ErrorCode, Options};

use super::{ANY_BYTE, GROUP_NAMES, assert_skipped};

// The values of `Regexp::ParseFlags`.
const NO_PARSE_FLAGS: u32 = 0;
const FOLD_CASE: u32 = 1 << 0;
const LITERAL: u32 = 1 << 1;
const CLASS_NL: u32 = 1 << 2;
const DOT_NL: u32 = 1 << 3;
const MATCH_NL: u32 = CLASS_NL | DOT_NL;
const ONE_LINE: u32 = 1 << 4;
const LATIN1: u32 = 1 << 5;
const PERL_CLASSES: u32 = 1 << 7;
const PERL_B: u32 = 1 << 8;
const PERL_X: u32 = 1 << 9;
const UNICODE_GROUPS: u32 = 1 << 10;
const NEVER_NL: u32 = 1 << 11;
const LIKE_PERL: u32 = CLASS_NL | ONE_LINE | PERL_CLASSES | PERL_B | PERL_X | UNICODE_GROUPS;
const WAS_DOLLAR: u32 = 1 << 13;

const TEST_ZERO_FLAGS: u32 = WAS_DOLLAR;

/// A pattern, its parse tree in RE2 and its flags, or 0 for the default flags
/// of the test.
type Test = (&'static CStr, &'static CStr, u32);

const TEST_FLAGS: u32 = MATCH_NL | PERL_X | PERL_CLASSES | UNICODE_GROUPS;

const TESTS: &[Test] = &[
    // Base cases
    (c"a", c"lit{a}", 0),
    (c"a.", c"cat{lit{a}dot{}}", 0),
    (c"a.b", c"cat{lit{a}dot{}lit{b}}", 0),
    (c"ab", c"str{ab}", 0),
    (c"a.b.c", c"cat{lit{a}dot{}lit{b}dot{}lit{c}}", 0),
    (c"abc", c"str{abc}", 0),
    (c"a|^", c"alt{lit{a}bol{}}", 0),
    (c"a|b", c"cc{0x61-0x62}", 0),
    (c"(a)", c"cap{lit{a}}", 0),
    (c"(a)|b", c"alt{cap{lit{a}}lit{b}}", 0),
    (c"a*", c"star{lit{a}}", 0),
    (c"a+", c"plus{lit{a}}", 0),
    (c"a?", c"que{lit{a}}", 0),
    (c"a{2}", c"rep{2,2 lit{a}}", 0),
    (c"a{2,3}", c"rep{2,3 lit{a}}", 0),
    (c"a{2,}", c"rep{2,-1 lit{a}}", 0),
    (c"a*?", c"nstar{lit{a}}", 0),
    (c"a+?", c"nplus{lit{a}}", 0),
    (c"a??", c"nque{lit{a}}", 0),
    (c"a{2}?", c"nrep{2,2 lit{a}}", 0),
    (c"a{2,3}?", c"nrep{2,3 lit{a}}", 0),
    (c"a{2,}?", c"nrep{2,-1 lit{a}}", 0),
    (c"", c"emp{}", 0),
    (c"|", c"alt{emp{}emp{}}", 0),
    (c"|x|", c"alt{emp{}lit{x}emp{}}", 0),
    (c".", c"dot{}", 0),
    (c"^", c"bol{}", 0),
    (c"$", c"eol{}", 0),
    (cr"\|", c"lit{|}", 0),
    (cr"\(", c"lit{(}", 0),
    (cr"\)", c"lit{)}", 0),
    (cr"\*", c"lit{*}", 0),
    (cr"\+", c"lit{+}", 0),
    (cr"\?", c"lit{?}", 0),
    (c"{", c"lit{{}", 0),
    (c"}", c"lit{}}", 0),
    (cr"\.", c"lit{.}", 0),
    (cr"\^", c"lit{^}", 0),
    (cr"\$", c"lit{$}", 0),
    (cr"\\", cr"lit{\}", 0),
    (c"[ace]", c"cc{0x61 0x63 0x65}", 0),
    (c"[abc]", c"cc{0x61-0x63}", 0),
    (c"[a-z]", c"cc{0x61-0x7a}", 0),
    (c"[a]", c"lit{a}", 0),
    (cr"\-", c"lit{-}", 0),
    (c"-", c"lit{-}", 0),
    (cr"\_", c"lit{_}", 0),
    // Posix and Perl extensions
    (c"[[:lower:]]", c"cc{0x61-0x7a}", 0),
    (c"[a-z]", c"cc{0x61-0x7a}", 0),
    (c"[^[:lower:]]", c"cc{0-0x60 0x7b-0x10ffff}", 0),
    (c"[[:^lower:]]", c"cc{0-0x60 0x7b-0x10ffff}", 0),
    (
        c"(?i)[[:lower:]]",
        c"cc{0x41-0x5a 0x61-0x7a 0x17f 0x212a}",
        0,
    ),
    (c"(?i)[a-z]", c"cc{0x41-0x5a 0x61-0x7a 0x17f 0x212a}", 0),
    (
        c"(?i)[^[:lower:]]",
        c"cc{0-0x40 0x5b-0x60 0x7b-0x17e 0x180-0x2129 0x212b-0x10ffff}",
        0,
    ),
    (
        c"(?i)[[:^lower:]]",
        c"cc{0-0x40 0x5b-0x60 0x7b-0x17e 0x180-0x2129 0x212b-0x10ffff}",
        0,
    ),
    (cr"\d", c"cc{0x30-0x39}", 0),
    (cr"\D", c"cc{0-0x2f 0x3a-0x10ffff}", 0),
    (cr"\s", c"cc{0x9-0xa 0xc-0xd 0x20}", 0),
    (cr"\S", c"cc{0-0x8 0xb 0xe-0x1f 0x21-0x10ffff}", 0),
    (cr"\w", c"cc{0x30-0x39 0x41-0x5a 0x5f 0x61-0x7a}", 0),
    (
        cr"\W",
        c"cc{0-0x2f 0x3a-0x40 0x5b-0x5e 0x60 0x7b-0x10ffff}",
        0,
    ),
    (
        cr"(?i)\w",
        c"cc{0x30-0x39 0x41-0x5a 0x5f 0x61-0x7a 0x17f 0x212a}",
        0,
    ),
    (
        cr"(?i)\W",
        c"cc{0-0x2f 0x3a-0x40 0x5b-0x5e 0x60 0x7b-0x17e 0x180-0x2129 0x212b-0x10ffff}",
        0,
    ),
    (cr"[^\\]", c"cc{0-0x5b 0x5d-0x10ffff}", 0),
    (cr"\C", c"byte{}", 0),
    // Unicode, negatives, and a double negative.
    (cr"\p{Braille}", c"cc{0x2800-0x28ff}", 0),
    (cr"\P{Braille}", c"cc{0-0x27ff 0x2900-0x10ffff}", 0),
    (cr"\p{^Braille}", c"cc{0-0x27ff 0x2900-0x10ffff}", 0),
    (cr"\P{^Braille}", c"cc{0x2800-0x28ff}", 0),
    // More interesting regular expressions.
    (c"a{,2}", c"str{a{,2}}", 0),
    (cr"\.\^\$\\", cr"str{.^$\}", 0),
    (c"[a-zABC]", c"cc{0x41-0x43 0x61-0x7a}", 0),
    (c"[^a]", c"cc{0-0x60 0x62-0x10ffff}", 0),
    // utf-8
    (c"[α-ε☺]", c"cc{0x3b1-0x3b5 0x263a}", 0),
    (c"a*{", c"cat{star{lit{a}}lit{{}}", 0),
    // Test precedences
    (c"(?:ab)*", c"star{str{ab}}", 0),
    (c"(ab)*", c"star{cap{str{ab}}}", 0),
    (c"ab|cd", c"alt{str{ab}str{cd}}", 0),
    (c"a(b|c)d", c"cat{lit{a}cap{cc{0x62-0x63}}lit{d}}", 0),
    // Test squashing of **, ++, ?? et cetera.
    (c"(?:(?:a)*)*", c"star{lit{a}}", 0),
    (c"(?:(?:a)+)+", c"plus{lit{a}}", 0),
    (c"(?:(?:a)?)?", c"que{lit{a}}", 0),
    (c"(?:(?:a)*)+", c"star{lit{a}}", 0),
    (c"(?:(?:a)*)?", c"star{lit{a}}", 0),
    (c"(?:(?:a)+)*", c"star{lit{a}}", 0),
    (c"(?:(?:a)+)?", c"star{lit{a}}", 0),
    (c"(?:(?:a)?)*", c"star{lit{a}}", 0),
    (c"(?:(?:a)?)+", c"star{lit{a}}", 0),
    // Test flattening.
    (c"(?:a)", c"lit{a}", 0),
    (c"(?:ab)(?:cd)", c"str{abcd}", 0),
    (c"(?:a|b)|(?:c|d)", c"cc{0x61-0x64}", 0),
    (c"a|c", c"cc{0x61 0x63}", 0),
    (c"a|[cd]", c"cc{0x61 0x63-0x64}", 0),
    (c"a|.", c"dot{}", 0),
    (c"[ab]|c", c"cc{0x61-0x63}", 0),
    (c"[ab]|[cd]", c"cc{0x61-0x64}", 0),
    (c"[ab]|.", c"dot{}", 0),
    (c".|c", c"dot{}", 0),
    (c".|[cd]", c"dot{}", 0),
    (c".|.", c"dot{}", 0),
    // Test Perl quoted literals
    (cr"\Q+|*?{[\E", c"str{+|*?{[}", 0),
    (cr"\Q+\E+", c"plus{lit{+}}", 0),
    (cr"\Q\\E", cr"lit{\}", 0),
    (cr"\Q\\\E", cr"str{\\}", 0),
    (cr"\Qa\E*", c"star{lit{a}}", 0),
    (cr"\Qab\E*", c"cat{lit{a}star{lit{b}}}", 0),
    (cr"\Qabc\E*", c"cat{str{ab}star{lit{c}}}", 0),
    // Test Perl \A and \z
    (c"(?m)^", c"bol{}", 0),
    (c"(?m)$", c"eol{}", 0),
    (c"(?-m)^", c"bot{}", 0),
    (c"(?-m)$", c"eot{}", 0),
    (cr"(?m)\A", c"bot{}", 0),
    (cr"(?m)\z", cr"eot{\z}", 0),
    (cr"(?-m)\A", c"bot{}", 0),
    (cr"(?-m)\z", cr"eot{\z}", 0),
    // Test named captures
    (c"(?P<name>a)", c"cap{name:lit{a}}", 0),
    (c"(?P<中文>a)", c"cap{中文:lit{a}}", 0),
    (c"(?<name>a)", c"cap{name:lit{a}}", 0),
    (c"(?<中文>a)", c"cap{中文:lit{a}}", 0),
    // Case-folded literals
    (c"[Aa]", c"litfold{a}", 0),
    // Strings
    (c"abcde", c"str{abcde}", 0),
    (c"[Aa][Bb]cd", c"cat{strfold{ab}str{cd}}", 0),
    // Reported bug involving \n leaking in despite use of NeverNL.
    (
        c"[^ ]",
        c"cc{0-0x9 0xb-0x1f 0x21-0x10ffff}",
        TEST_ZERO_FLAGS,
    ),
    (c"[^ ]", c"cc{0-0x9 0xb-0x1f 0x21-0x10ffff}", FOLD_CASE),
    (c"[^ ]", c"cc{0-0x9 0xb-0x1f 0x21-0x10ffff}", NEVER_NL),
    (
        c"[^ ]",
        c"cc{0-0x9 0xb-0x1f 0x21-0x10ffff}",
        NEVER_NL | FOLD_CASE,
    ),
    (
        c"[^ \x0c]",
        c"cc{0-0x9 0xb 0xd-0x1f 0x21-0x10ffff}",
        TEST_ZERO_FLAGS,
    ),
    (
        c"[^ \x0c]",
        c"cc{0-0x9 0xb 0xd-0x1f 0x21-0x10ffff}",
        FOLD_CASE,
    ),
    (
        c"[^ \x0c]",
        c"cc{0-0x9 0xb 0xd-0x1f 0x21-0x10ffff}",
        NEVER_NL,
    ),
    (
        c"[^ \x0c]",
        c"cc{0-0x9 0xb 0xd-0x1f 0x21-0x10ffff}",
        NEVER_NL | FOLD_CASE,
    ),
    (
        c"[^ \r]",
        c"cc{0-0x9 0xb-0xc 0xe-0x1f 0x21-0x10ffff}",
        TEST_ZERO_FLAGS,
    ),
    (
        c"[^ \r]",
        c"cc{0-0x9 0xb-0xc 0xe-0x1f 0x21-0x10ffff}",
        FOLD_CASE,
    ),
    (
        c"[^ \r]",
        c"cc{0-0x9 0xb-0xc 0xe-0x1f 0x21-0x10ffff}",
        NEVER_NL,
    ),
    (
        c"[^ \r]",
        c"cc{0-0x9 0xb-0xc 0xe-0x1f 0x21-0x10ffff}",
        NEVER_NL | FOLD_CASE,
    ),
    (
        c"[^ \x0b]",
        c"cc{0-0x9 0xc-0x1f 0x21-0x10ffff}",
        TEST_ZERO_FLAGS,
    ),
    (c"[^ \x0b]", c"cc{0-0x9 0xc-0x1f 0x21-0x10ffff}", FOLD_CASE),
    (c"[^ \x0b]", c"cc{0-0x9 0xc-0x1f 0x21-0x10ffff}", NEVER_NL),
    (
        c"[^ \x0b]",
        c"cc{0-0x9 0xc-0x1f 0x21-0x10ffff}",
        NEVER_NL | FOLD_CASE,
    ),
    (
        c"[^ \t]",
        c"cc{0-0x8 0xb-0x1f 0x21-0x10ffff}",
        TEST_ZERO_FLAGS,
    ),
    (c"[^ \t]", c"cc{0-0x8 0xb-0x1f 0x21-0x10ffff}", FOLD_CASE),
    (c"[^ \t]", c"cc{0-0x8 0xb-0x1f 0x21-0x10ffff}", NEVER_NL),
    (
        c"[^ \t]",
        c"cc{0-0x8 0xb-0x1f 0x21-0x10ffff}",
        NEVER_NL | FOLD_CASE,
    ),
    (
        c"[^ \r\x0c\x0b]",
        c"cc{0-0x9 0xe-0x1f 0x21-0x10ffff}",
        NEVER_NL,
    ),
    (
        c"[^ \r\x0c\x0b]",
        c"cc{0-0x9 0xe-0x1f 0x21-0x10ffff}",
        NEVER_NL | FOLD_CASE,
    ),
    (
        c"[^ \r\x0c\t\x0b]",
        c"cc{0-0x8 0xe-0x1f 0x21-0x10ffff}",
        NEVER_NL,
    ),
    (
        c"[^ \r\x0c\t\x0b]",
        c"cc{0-0x8 0xe-0x1f 0x21-0x10ffff}",
        NEVER_NL | FOLD_CASE,
    ),
    (
        c"[^ \r\n\x0c\t\x0b]",
        c"cc{0-0x8 0xe-0x1f 0x21-0x10ffff}",
        NEVER_NL,
    ),
    (
        c"[^ \r\n\x0c\t\x0b]",
        c"cc{0-0x8 0xe-0x1f 0x21-0x10ffff}",
        NEVER_NL | FOLD_CASE,
    ),
    (
        c"[^ \r\n\x0c\t]",
        c"cc{0-0x8 0xb 0xe-0x1f 0x21-0x10ffff}",
        NEVER_NL,
    ),
    (
        c"[^ \r\n\x0c\t]",
        c"cc{0-0x8 0xb 0xe-0x1f 0x21-0x10ffff}",
        NEVER_NL | FOLD_CASE,
    ),
    (
        c"[^\t-\n\x0c-\r ]",
        c"cc{0-0x8 0xb 0xe-0x1f 0x21-0x10ffff}",
        PERL_CLASSES,
    ),
    (
        c"[^\t-\n\x0c-\r ]",
        c"cc{0-0x8 0xb 0xe-0x1f 0x21-0x10ffff}",
        PERL_CLASSES | FOLD_CASE,
    ),
    (
        c"[^\t-\n\x0c-\r ]",
        c"cc{0-0x8 0xb 0xe-0x1f 0x21-0x10ffff}",
        PERL_CLASSES | NEVER_NL,
    ),
    (
        c"[^\t-\n\x0c-\r ]",
        c"cc{0-0x8 0xb 0xe-0x1f 0x21-0x10ffff}",
        PERL_CLASSES | NEVER_NL | FOLD_CASE,
    ),
    (
        cr"\S",
        c"cc{0-0x8 0xb 0xe-0x1f 0x21-0x10ffff}",
        PERL_CLASSES,
    ),
    (
        cr"\S",
        c"cc{0-0x8 0xb 0xe-0x1f 0x21-0x10ffff}",
        PERL_CLASSES | FOLD_CASE,
    ),
    (
        cr"\S",
        c"cc{0-0x8 0xb 0xe-0x1f 0x21-0x10ffff}",
        PERL_CLASSES | NEVER_NL,
    ),
    (
        cr"\S",
        c"cc{0-0x8 0xb 0xe-0x1f 0x21-0x10ffff}",
        PERL_CLASSES | NEVER_NL | FOLD_CASE,
    ),
    // Bug in Regexp::ToString() that emitted [^], which
    // would (obviously) fail to parse when fed back in.
    (cr"[\s\S]", c"cc{0-0x10ffff}", 0),
    // As per https://github.com/google/re2/issues/477,
    // there were long-standing bugs involving Latin-1.
    // Here, we exercise it WITHOUT case folding...
    (c"\xa5d\xd1", c"str{\xa5d\xd1}", LATIN1),
    (c"\xa5\xd1d", c"str{\xa5\xd1d}", LATIN1),
    (c"\xa5d[\xd1\xd2]", c"cat{str{\xa5d}cc{0xd1-0xd2}}", LATIN1),
    (
        c"\xa5[\xd1\xd2]d",
        c"cat{lit{\xa5}cc{0xd1-0xd2}lit{d}}",
        LATIN1,
    ),
    (c"\xa5d|\xa5\xd1", c"cat{lit{\xa5}cc{0x64 0xd1}}", LATIN1),
    (c"\xa5\xd1|\xa5d", c"cat{lit{\xa5}cc{0x64 0xd1}}", LATIN1),
    (
        c"\xa5d|\xa5[\xd1\xd2]",
        c"cat{lit{\xa5}cc{0x64 0xd1-0xd2}}",
        LATIN1,
    ),
    (
        c"\xa5[\xd1\xd2]|\xa5d",
        c"cat{lit{\xa5}cc{0x64 0xd1-0xd2}}",
        LATIN1,
    ),
    // Here, we exercise it WITH case folding...
    // 0x64 should fold to 0x44, but neither 0xD1 nor 0xD2
    // should fold to 0xF1 and 0xF2, respectively.
    (c"\xa5d\xd1", c"strfold{\xa5d\xd1}", LATIN1 | FOLD_CASE),
    (c"\xa5\xd1d", c"strfold{\xa5\xd1d}", LATIN1 | FOLD_CASE),
    (
        c"\xa5d[\xd1\xd2]",
        c"cat{strfold{\xa5d}cc{0xd1-0xd2}}",
        LATIN1 | FOLD_CASE,
    ),
    (
        c"\xa5[\xd1\xd2]d",
        c"cat{lit{\xa5}cc{0xd1-0xd2}litfold{d}}",
        LATIN1 | FOLD_CASE,
    ),
    (
        c"\xa5d|\xa5\xd1",
        c"cat{lit{\xa5}cc{0x44 0x64 0xd1}}",
        LATIN1 | FOLD_CASE,
    ),
    (
        c"\xa5\xd1|\xa5d",
        c"cat{lit{\xa5}cc{0x44 0x64 0xd1}}",
        LATIN1 | FOLD_CASE,
    ),
    (
        c"\xa5d|\xa5[\xd1\xd2]",
        c"cat{lit{\xa5}cc{0x44 0x64 0xd1-0xd2}}",
        LATIN1 | FOLD_CASE,
    ),
    (
        c"\xa5[\xd1\xd2]|\xa5d",
        c"cat{lit{\xa5}cc{0x44 0x64 0xd1-0xd2}}",
        LATIN1 | FOLD_CASE,
    ),
];

/// The cases of the tables that ru-re2 rejects.
const SKIPPED: &[(&CStr, &str)] = &[
    (cr"\C", ANY_BYTE),
    (c"(?P<中文>a)", GROUP_NAMES),
    (c"(?<中文>a)", GROUP_NAMES),
    (cr"\Cc|\Cd", ANY_BYTE),
    (cr"a\C*?c|a\C*?b", ANY_BYTE),
];

/// `Regexp::Parse`, with the options that set these flags. `RE2::Options` has
/// no equivalent of a missing `ClassNL`, which only changes the parse tree. It
/// also cannot turn off the other Perl flags under `PerlX`, which no pattern
/// here depends on.
fn parse(regexp: &CStr, flags: u32) -> Result<(), Error> {
    __re2::compile(regexp.to_bytes(), &options(flags)).map(|_| ())
}

fn options(flags: u32) -> Options {
    let has = |flag| flags & flag != 0;
    Options {
        case_sensitive: !has(FOLD_CASE),
        literal: has(LITERAL),
        dot_nl: has(DOT_NL),
        encoding: if has(LATIN1) {
            Encoding::Latin1
        } else {
            Encoding::Utf8
        },
        never_nl: has(NEVER_NL),
        posix_syntax: !has(PERL_X),
        perl_classes: has(PERL_CLASSES),
        word_boundary: has(PERL_B),
        one_line: has(ONE_LINE),
        multi_line: has(PERL_X) && !has(ONE_LINE),
        ..Options::default()
    }
}

fn test_parse(tests: &[Test], flags: u32) {
    for &(regexp, _, test_flags) in tests {
        let flags = if test_flags == 0 {
            flags
        } else {
            test_flags & !TEST_ZERO_FLAGS
        };
        if let Some((_, difference)) = SKIPPED.iter().find(|skipped| skipped.0 == regexp) {
            assert_skipped(regexp.to_bytes(), &options(flags), difference);
            continue;
        }
        let result = parse(regexp, flags);
        assert!(result.is_ok(), "{regexp:?} with {flags:#x}: {result:?}");
    }
}

#[test]
fn simple_regexps() {
    test_parse(TESTS, TEST_FLAGS);
}

const FOLDCASE_TESTS: &[Test] = &[
    (c"AbCdE", c"strfold{abcde}", 0),
    (c"[Aa]", c"litfold{a}", 0),
    (c"a", c"litfold{a}", 0),
    // 0x17F is an old English long s (looks like an f) and folds to s.
    // 0x212A is the Kelvin symbol and folds to k.
    // [Aa][A-z...]
    (c"A[F-g]", c"cat{litfold{a}cc{0x41-0x7a 0x17f 0x212a}}", 0),
    (c"[[:upper:]]", c"cc{0x41-0x5a 0x61-0x7a 0x17f 0x212a}", 0),
    (c"[[:lower:]]", c"cc{0x41-0x5a 0x61-0x7a 0x17f 0x212a}", 0),
];

#[test]
fn fold_case() {
    test_parse(FOLDCASE_TESTS, FOLD_CASE);
}

const LITERAL_TESTS: &[Test] = &[(cr"(|)^$.[*+?]{5,10},\", cr"str{(|)^$.[*+?]{5,10},\}", 0)];

#[test]
fn literal() {
    test_parse(LITERAL_TESTS, LITERAL);
}

const MATCHNL_TESTS: &[Test] = &[
    (c".", c"dot{}", 0),
    (c"\n", c"lit{\n}", 0),
    (c"[^a]", c"cc{0-0x60 0x62-0x10ffff}", 0),
    (cr"[a\n]", c"cc{0xa 0x61}", 0),
];

#[test]
fn match_nl() {
    test_parse(MATCHNL_TESTS, MATCH_NL);
}

const NOMATCHNL_TESTS: &[Test] = &[
    (c".", c"cc{0-0x9 0xb-0x10ffff}", 0),
    (c"\n", c"lit{\n}", 0),
    (c"[^a]", c"cc{0-0x9 0xb-0x60 0x62-0x10ffff}", 0),
    (cr"[a\n]", c"cc{0xa 0x61}", 0),
];

#[test]
fn no_match_nl() {
    test_parse(NOMATCHNL_TESTS, NO_PARSE_FLAGS);
}

const PREFIX_TESTS: &[Test] = &[
(c"abc|abd", c"cat{str{ab}cc{0x63-0x64}}", 0),
(c"a(?:b)c|abd", c"cat{str{ab}cc{0x63-0x64}}", 0),
(c"abc|abd|aef|bcx|bcy", c"alt{cat{lit{a}alt{cat{lit{b}cc{0x63-0x64}}str{ef}}}cat{str{bc}cc{0x78-0x79}}}", 0),
(c"abc|x|abd", c"alt{str{abc}lit{x}str{abd}}", 0),
(c"(?i)abc|ABD", c"cat{strfold{ab}cc{0x43-0x44 0x63-0x64}}", 0),
(c"[ab]c|[ab]d", c"cat{cc{0x61-0x62}cc{0x63-0x64}}", 0),
(c".c|.d", c"cat{cc{0-0x9 0xb-0x10ffff}cc{0x63-0x64}}", 0),
(cr"\Cc|\Cd", c"cat{byte{}cc{0x63-0x64}}", 0),
(c"x{2}|x{2}[0-9]", c"cat{rep{2,2 lit{x}}alt{emp{}cc{0x30-0x39}}}", 0),
(c"x{2}y|x{2}[0-9]y", c"cat{rep{2,2 lit{x}}alt{lit{y}cat{cc{0x30-0x39}lit{y}}}}", 0),
(c"n|r|rs", c"alt{lit{n}cat{lit{r}alt{emp{}lit{s}}}}", 0),
(c"n|rs|r", c"alt{lit{n}cat{lit{r}alt{lit{s}emp{}}}}", 0),
(c"r|rs|n", c"alt{cat{lit{r}alt{emp{}lit{s}}}lit{n}}", 0),
(c"rs|r|n", c"alt{cat{lit{r}alt{lit{s}emp{}}}lit{n}}", 0),
(cr"a\C*?c|a\C*?b", c"cat{lit{a}alt{cat{nstar{byte{}}lit{c}}cat{nstar{byte{}}lit{b}}}}", 0),
(c"^/a/bc|^/a/de", c"cat{bol{}cat{str{/a/}alt{str{bc}str{de}}}}", 0),
// In the past, factoring was limited to kFactorAlternationMaxDepth (8).
(c"a|aa|aaa|aaaa|aaaaa|aaaaaa|aaaaaaa|aaaaaaaa|aaaaaaaaa|aaaaaaaaaa", c"cat{lit{a}alt{emp{}cat{lit{a}alt{emp{}cat{lit{a}alt{emp{}cat{lit{a}alt{emp{}cat{lit{a}alt{emp{}cat{lit{a}alt{emp{}cat{lit{a}alt{emp{}cat{lit{a}alt{emp{}cat{lit{a}alt{emp{}lit{a}}}}}}}}}}}}}}}}}}}", 0),
(c"a|aardvark|aardvarks|abaci|aback|abacus|abacuses|abaft|abalone|abalones", c"cat{lit{a}alt{emp{}cat{str{ardvark}alt{emp{}lit{s}}}cat{str{ba}alt{cat{lit{c}alt{cc{0x69 0x6b}cat{str{us}alt{emp{}str{es}}}}}str{ft}cat{str{lone}alt{emp{}lit{s}}}}}}}", 0),
// As per https://github.com/google/re2/issues/467,
// these should factor identically, but they didn't
// because AddFoldedRange() terminated prematurely.
(c"0A|0[aA]", c"cat{lit{0}cc{0x41 0x61}}", 0),
(c"0a|0[aA]", c"cat{lit{0}cc{0x41 0x61}}", 0),
(c"0[aA]|0A", c"cat{lit{0}cc{0x41 0x61}}", 0),
(c"0[aA]|0a", c"cat{lit{0}cc{0x41 0x61}}", 0),
];

#[test]
fn prefix() {
    test_parse(PREFIX_TESTS, PERL_X);
}

const NESTED_TESTS: &[Test] = &[
(c"((((((((((x{2}){2}){2}){2}){2}){2}){2}){2}){2}))", c"cap{cap{rep{2,2 cap{rep{2,2 cap{rep{2,2 cap{rep{2,2 cap{rep{2,2 cap{rep{2,2 cap{rep{2,2 cap{rep{2,2 cap{rep{2,2 lit{x}}}}}}}}}}}}}}}}}}}}", 0),
(c"((((((((((x{1}){2}){2}){2}){2}){2}){2}){2}){2}){2})", c"cap{rep{2,2 cap{rep{2,2 cap{rep{2,2 cap{rep{2,2 cap{rep{2,2 cap{rep{2,2 cap{rep{2,2 cap{rep{2,2 cap{rep{2,2 cap{rep{1,1 lit{x}}}}}}}}}}}}}}}}}}}}}", 0),
(c"((((((((((x{0}){2}){2}){2}){2}){2}){2}){2}){2}){2})", c"cap{rep{2,2 cap{rep{2,2 cap{rep{2,2 cap{rep{2,2 cap{rep{2,2 cap{rep{2,2 cap{rep{2,2 cap{rep{2,2 cap{rep{2,2 cap{rep{0,0 lit{x}}}}}}}}}}}}}}}}}}}}}", 0),
(c"((((((x{2}){2}){2}){5}){5}){5})", c"cap{rep{5,5 cap{rep{5,5 cap{rep{5,5 cap{rep{2,2 cap{rep{2,2 cap{rep{2,2 lit{x}}}}}}}}}}}}}", 0),
];

#[test]
fn nested() {
    test_parse(NESTED_TESTS, PERL_X);
}

/// Invalid regular expressions.
const BADTESTS: &[&CStr] = &[
    c"(",
    c")",
    c"(a",
    c"(a|b|",
    c"(a|b",
    c"[a-z",
    c"([a-z)",
    c"x{1001}",
    c"\xff", // Invalid UTF-8
    c"[\xff]",
    c"[\\\xff]",
    c"\\\xff",
    c"(?P<name>a",
    c"(?P<name>",
    c"(?P<name",
    c"(?P<x y>a)",
    c"(?P<>a)",
    c"(?<name>a",
    c"(?<name>",
    c"(?<name",
    c"(?<x y>a)",
    c"(?<>a)",
    c"[a-Z]",
    c"(?i)[a-Z]",
    c"a{100000}",
    c"a{100000,}",
    c"((((((((((x{2}){2}){2}){2}){2}){2}){2}){2}){2}){2})",
    c"(((x{7}){11}){13})",
    cr"\Q\E*",
];

/// Valid in Perl, bad in POSIX.
const ONLY_PERL: &[&CStr] = &[
    c"[a-b-c]",
    cr"\Qabc\E",
    cr"\Q*+?{[\E",
    cr"\Q\\E",
    cr"\Q\\\E",
    cr"\Q\\\\E",
    cr"\Q\\\\\E",
    c"(?:a)",
    c"(?P<name>a)",
    c"(?<name>a)",
];

/// Valid in POSIX, bad in Perl.
const ONLY_POSIX: &[&CStr] = &[c"a++", c"a**", c"a?*", c"a+*", c"a{1}*"];

#[test]
fn invalid_regexps() {
    for regexp in BADTESTS {
        assert!(parse(regexp, PERL_X).is_err(), "{regexp:?}");
        assert!(parse(regexp, NO_PARSE_FLAGS).is_err(), "{regexp:?}");
    }
    for regexp in ONLY_POSIX {
        assert!(parse(regexp, PERL_X).is_err(), "{regexp:?}");
        assert!(parse(regexp, NO_PARSE_FLAGS).is_ok(), "{regexp:?}");
    }
    for regexp in ONLY_PERL {
        assert!(parse(regexp, NO_PARSE_FLAGS).is_err(), "{regexp:?}");
        assert!(parse(regexp, PERL_X).is_ok(), "{regexp:?}");
    }
}

#[test]
#[ignore = "no Regexp::ToString: DIFFERENCES.md#c"]
fn to_string_equivalent_parse() {}

#[test]
fn named_captures_error_args() {
    for (regexp, arg) in [
        (c"test(?P<name", "(?P<name"),
        (c"test(?P<space bar>z)", "(?P<space bar>"),
        (c"test(?<name", "(?<name"),
        (c"test(?<space bar>z)", "(?<space bar>"),
    ] {
        let error = parse(regexp, LIKE_PERL).unwrap_err();
        assert_eq!(error.code(), ErrorCode::ErrorBadNamedCapture, "{regexp:?}");
        assert_eq!(error.arg(), arg.as_bytes(), "{regexp:?}");
    }
}

#[test]
fn look_around_error_args() {
    for (regexp, arg) in [
        (c"(?=foo).*", "(?="),
        (c"(?!foo).*", "(?!"),
        (c"(?<=foo).*", "(?<="),
        (c"(?<!foo).*", "(?<!"),
    ] {
        let error = parse(regexp, LIKE_PERL).unwrap_err();
        assert_eq!(error.code(), ErrorCode::ErrorBadPerlOp, "{regexp:?}");
        assert_eq!(error.arg(), arg.as_bytes(), "{regexp:?}");
    }
}
