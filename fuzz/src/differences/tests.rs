// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! Tests that each filter fires on an instance of its rule, and does not fire
//! on a similar answer that the rule does not explain.

use std::ops::Range;

use super::{
    ANY_BYTE, RE2_TOO_LARGE, inside_character, latin1_paren_message, limits, loose_utf8,
    loose_utf8_step, mask_loose_utf8, name_ranges, rejects_any_byte, rune_len, set_out_of_memory,
    str_char_boundary, unassigned_c, unicode_version,
};
use crate::compare::same_groups;
use crate::input::Options;
use crate::unicode::Unicode16;
use re2_oracle::{Regex as Re2, SetMatchError};
use ru_re2::Regex;

/// ru-re2's error for `pattern`.
fn error_of(pattern: &str) -> String {
    Regex::new(pattern).expect_err("invalid").to_string()
}

#[test]
fn unicode_class_and_case_fold_changes() {
    // The rewrite decides the rules. A `C` escape gives `unassigned_c`. Another
    // escape or a changed case fold gives `unicode_version`. A pattern with
    // both gives both.
    let rules = |pattern: &str| {
        let rules = Unicode16::new(pattern, &Options::default()).rules();
        (unassigned_c(rules), unicode_version(rules))
    };
    assert_eq!(rules(r"\pC"), (true, false));
    assert_eq!(rules(r"[^\P{C}]"), (true, false));
    assert_eq!(rules(r"\pL"), (false, true));
    assert_eq!(rules(r"(?i)\x{1C89}"), (false, true));
    assert_eq!(rules(r"\pC\p{Greek}"), (true, true));
    assert_eq!(rules(r"a\x{1C89}"), (false, false));
    // A capture name belongs to neither rule. ru-re2 rejects every name
    // outside `[A-Za-z0-9_]`, as Go does, so no name depends on the Unicode
    // tables.
    assert_eq!(rules("(?P<\u{1C89}>a)"), (false, false));
    assert!(Regex::new("(?P<\u{1C89}>a)").is_err());
}

#[test]
fn compile_limits() {
    let too_big = error_of(r"\pL{245}");
    let too_deep = error_of(&format!("{}a{}", "(".repeat(300), ")".repeat(300)));
    assert!(limits(Ok(()), Err(&too_big)));
    assert!(limits(Ok(()), Err(&too_deep)));
    assert!(limits(Err(RE2_TOO_LARGE), Ok(())));
    assert!(limits(Err(RE2_TOO_LARGE), Err(&too_big)));
    // The nesting limit must be the default.
    assert!(!limits(Ok(()), Err(&too_deep.replace("(250)", "(25)"))));
    // Other errors, on either side, do not fire the filter.
    let unclosed = error_of("(a");
    assert!(!limits(Ok(()), Err(&unclosed)));
    assert!(!limits(Err("missing ): (a"), Ok(())));
    assert!(!limits(Err("missing ): (a"), Err(&too_big)));
    assert!(!limits(Ok(()), Ok(())));
}

/// Returns RE2's group count and ru-re2's for `pattern` with `options`.
fn counts(pattern: &str, options: Options) -> (usize, usize) {
    let re2 = Re2::with_options(pattern.as_bytes(), &crate::oracle::re2_options(&options));
    let re2 = re2.expect("RE2 compiles the pattern");
    let mut ours = ru_re2::bytes::RegexBuilder::new(pattern);
    let ours = crate::configure!(&mut ours, &options, latin1).build();
    let ours = ours.expect("ru-re2 compiles the pattern");
    (re2.number_of_capturing_groups(), ours.captures_len() - 1)
}

#[test]
fn groups_repeated_zero_times() {
    // `regex` drops these groups. ru-re2 keeps them, as RE2 does.
    for (pattern, groups) in [
        ("(?:(a){0})", 1),
        ("(a)(b){0,0}", 2),
        ("(a)((b)|c){0}", 3),
        ("(a)(?i){0}", 1),
        (r"(a)\Q\E{0}", 1),
        ("(?P<n>a){0}(b)", 2),
        (r"[\x41-[:](a){0}", 1),
        // RE2 reads `{00}` as text, because it does not allow leading zeros.
        ("(a){00}", 1),
        ("(a){,0}", 1),
    ] {
        assert_eq!(
            counts(pattern, Options::default()),
            (groups, groups),
            "{pattern}"
        );
    }
}

#[test]
fn assertions_after_range() {
    use super::looks_ahead;

    assert!(looks_ahead(r"a\b"));
    assert!(looks_ahead("^(fo|foo)$"));
    for pattern in [r"a\z", r"a\B", "(?m)a$", r"[\]]$", r"\Q$\E\b", "[[:a]$"] {
        assert!(looks_ahead(pattern), "{pattern}");
    }
    // None of these has an assertion that looks ahead.
    for pattern in [
        "a",
        r"\Aa",
        "(?m)^a",
        "[$]",
        "[]$]",
        "[^]$]",
        "[[:alpha:]$]",
        r"\$",
        r"\\b",
        r"\Q$\E",
    ] {
        assert!(!looks_ahead(pattern), "{pattern}");
    }
}

#[test]
fn set_memory_budget() {
    assert!(set_out_of_memory(false, &Err(SetMatchError::NotCompiled)));
    assert!(set_out_of_memory(true, &Err(SetMatchError::OutOfMemory)));
    // None of these fire: a set reported as compiled that returns
    // `NotCompiled`, an inconsistent search, a match, and an out-of-memory
    // error from a set that was not compiled.
    assert!(!set_out_of_memory(true, &Err(SetMatchError::NotCompiled)));
    assert!(!set_out_of_memory(true, &Err(SetMatchError::Inconsistent)));
    assert!(!set_out_of_memory(true, &Ok(vec![0])));
    assert!(!set_out_of_memory(false, &Err(SetMatchError::OutOfMemory)));
}

#[test]
fn rune_lengths_are_re2s() {
    assert_eq!(rune_len(b""), 1);
    assert_eq!(rune_len(b"a"), 1);
    assert_eq!(rune_len("é".as_bytes()), 2);
    assert_eq!(rune_len("\u{1F600}x".as_bytes()), 4);
    // RE2 decodes a surrogate.
    assert_eq!(rune_len(b"\xED\xA0\x80"), 3);
    // Each of these has length 1: an overlong form, a truncated sequence, a
    // value past U+10FFFF and a lone continuation byte.
    assert_eq!(rune_len(b"\xC0\x80"), 1);
    assert_eq!(rune_len(b"\xE2\x82"), 1);
    assert_eq!(rune_len(b"\xF4\x90\x80\x80"), 1);
    assert_eq!(rune_len(b"\x80"), 1);
}

#[test]
fn step_over_a_surrogate() {
    // `x*`: RE2 steps over the surrogate, and into the masked bytes.
    let text = b"\xED\xA0\x80";
    let masked = [0..0, 1..1, 2..2, 3..3];
    assert!(loose_utf8_step(text, &[0..0, 3..3], &masked));
    // None of these fire: a one-byte step over ASCII, identical matches, and
    // a differing match that is not inside the rune.
    assert!(!loose_utf8_step(b"abc", &[0..0, 3..3], &masked));
    let only = std::slice::from_ref(&(0..0));
    assert!(!loose_utf8_step(text, only, only));
    let whole = std::slice::from_ref(&(0..3));
    assert!(!loose_utf8_step(text, &[0..0, 3..3], whole));
}

#[test]
fn any_byte_escape() {
    let options = Options::default();
    let rejects = |pattern: &str, re2, ours: &str| rejects_any_byte(pattern, &options, re2, ours);
    // RE2 accepts this pattern, and both types reject it.
    let ours = error_of(r"^\C$");
    assert_eq!(ours, ANY_BYTE);
    let bytes = ru_re2::bytes::Regex::new(r"^\C$").expect_err("invalid");
    assert_eq!(bytes.to_string(), ANY_BYTE);
    assert!(rejects(r"^\C$", Ok(()), &ours));
    assert!(rejects(r"^\C$", Err(RE2_TOO_LARGE), &ours));
    assert!(rejects(r"[a]\C\Qb\E", Ok(()), &ours));
    // The `\C` is not the first error if there is another error before it
    // or RE2 rejects the pattern. ru-re2 then reports RE2's error (`\C(`) or
    // Go's.
    assert!(!rejects(r"^\C$", Ok(()), r"invalid escape sequence: \q"));
    let unclosed = Re2::new(r"\C(").expect_err("RE2 rejects it");
    assert_eq!(error_of(r"\C("), ANY_BYTE);
    assert!(!rejects(r"\C(", Err(unclosed.message()), ANY_BYTE));
    // A `\C` after a `[:` with no `:]`. The `[:` is literal in a class. The
    // `set` target found this case.
    let pattern = r"[[:alph]\C";
    assert!(Re2::new(pattern).is_ok());
    assert_eq!(error_of(pattern), ANY_BYTE);
    assert!(rejects(pattern, Ok(()), ANY_BYTE));
    // These have no `\C` escape: literal text in `\Q...\E`, a class (RE2
    // gives the same message for `[\C]`), an escaped backslash, or a pattern
    // taken literally.
    let in_class = Re2::new(r"[\C]").expect_err("RE2 rejects it");
    assert_eq!(in_class.message(), ANY_BYTE);
    for pattern in [
        r"\Q\C\E",
        r"\Qa\Cb",
        r"[\C]",
        r"[^]\C]",
        r"[[:word:]\C]",
        r"\\C",
        "C",
    ] {
        assert!(!rejects(pattern, Ok(()), ANY_BYTE), "{pattern}");
    }
    let literal = Options {
        literal: true,
        ..Options::default()
    };
    assert!(!rejects_any_byte(r"\C", &literal, Ok(()), ANY_BYTE));
}

#[test]
fn name_ranges_are_the_names_re2_reads() {
    // A class, `\Q...\E`, and a name that follows a group with no `>` hold
    // no names. A `>` ends a name, and the scan then continues outside a
    // class.
    assert_eq!(name_ranges("(?P<a>x)(?<bc>y)"), [4..5, 11..13]);
    assert_eq!(name_ranges("[(?<a>]"), [] as [std::ops::Range<usize>; 0]);
    assert_eq!(name_ranges(r"\Q(?<a>\E"), [] as [std::ops::Range<usize>; 0]);
    assert_eq!(name_ranges("(?<a(?<b"), [] as [std::ops::Range<usize>; 0]);
    assert_eq!(name_ranges("(?<[>[a](?<\u{1C89}>)"), [3..4, 11..14]);
}

#[test]
fn named_groups_under_never_capture() {
    let never_capture = Options {
        never_capture: true,
        ..Options::default()
    };
    for pattern in ["(?P<n>a)(b)", "(?<n>a)"] {
        let (re2, ours) = counts(pattern, never_capture);
        assert_eq!((re2, ours), (1, 0), "{pattern}");
        assert!(same_groups(re2, ours, &never_capture).is_some());
        assert!(same_groups(re2, ours, &Options::default()).is_none());
    }
    // RE2 reads no name in these, so it counts no group.
    for pattern in ["\\Q(?P<n>\\E(a)", "[(?P<n>)](a)", "(a)(b)"] {
        assert_eq!(counts(pattern, never_capture), (0, 0), "{pattern}");
    }
}

#[test]
fn utf8_boundaries() {
    let text = "x\u{e9}x".as_bytes();
    // RE2's `\B` matches at 2..2, where `Regex` finds
    // nothing.
    let none: Option<Range<usize>> = None;
    assert!(str_char_boundary(true, text, &[Some(2..2)], &none, || None));
    assert!(str_char_boundary(
        true,
        text,
        &[Some(0..4), Some(0..2)],
        &Some(0..4),
        || { Some(0..4) }
    ));
    // None of these fire: ru-re2's answer differs from the prediction, the
    // type is not `&str`, or none of RE2's positions is inside a character.
    assert!(!str_char_boundary(
        true,
        text,
        &[Some(2..2)],
        &Some(4..4),
        || None
    ));
    assert!(!str_char_boundary(
        false,
        text,
        &[Some(2..2)],
        &none,
        || None
    ));
    assert!(!str_char_boundary(
        true,
        text,
        &[Some(1..3), None],
        &none,
        || None
    ));
    assert!(!str_char_boundary(true, text, &[], &none, || None));
    assert!(inside_character(text, &[Some(0..4), Some(0..2)]));
    assert!(!inside_character(text, &[Some(1..3), None]));
}

#[test]
fn incomplete_and_overlong_utf8() {
    // RE2's `.` matches ED A0 80 at 0..3.
    assert!(loose_utf8(b"\xED\xA0\x80", &[Some(0..3)], false));
    assert!(loose_utf8(
        b"a\xF4\x90\x80\x80b",
        &[Some(0..6), None],
        false
    ));
    assert!(loose_utf8(
        b"a\xF0\x80\x80\x80",
        &[Some(0..1), Some(1..5)],
        false
    ));
    // None of these fire: the `&str` type, a span that holds only part of
    // the sequence or none of it, or a valid character.
    assert!(!loose_utf8(b"\xED\xA0\x80", &[Some(0..3)], true));
    assert!(!loose_utf8(
        b"\xED\xA0\x80",
        &[Some(0..2), Some(1..3)],
        false
    ));
    assert!(!loose_utf8(b"a\xED\xA0\x80", &[Some(0..1)], false));
    assert!(!loose_utf8("é€".as_bytes(), &[Some(0..5)], false));
    assert!(!loose_utf8(b"\xED\xA0\x80", &[None], false));
}

#[test]
fn masks_loose_sequences() {
    let cases: [(&[u8], &[u8]); 5] = [
        (b"a\xE0\x97\xA5", b"a\xFF\x97\xA5"),
        (b"\xED\xA0\x80", b"\xFF\xA0\x80"),
        (b"\xF0\x8F\xBF\xBF", b"\xFF\x8F\xBF\xBF"),
        (b"\xF4\xBC\xBC\xBCx", b"\xFF\xBC\xBC\xBCx"),
        (b"\xED\xBF\xBF\xE0\x80\x80", b"\xFF\xBF\xBF\xFF\x80\x80"),
    ];
    for (text, masked) in cases {
        assert_eq!(mask_loose_utf8(text).as_deref(), Some(masked), "{text:?}");
    }
    // These have nothing to mask: valid UTF-8, truncated sequences, and
    // malformed sequences that RE2 does not match either (C0, C1 and F5
    // lead bytes).
    for text in [
        "é€\u{1F600}\u{10FFFF}\u{D7FF}\u{E000}".as_bytes(),
        b"\xF4\x90\x80",
        b"\xED\xA0",
        b"\xC0\x80",
        b"\xC1\xBF",
        b"\xF5\x80\x80\x80",
        b"\xE0\xA0\x80",
    ] {
        assert_eq!(mask_loose_utf8(text), None, "{text:?}");
    }
}

#[test]
fn class_ends_where_re2_ends_it() {
    // Found by a fuzz run. In `[A-[:print:]`, the `[` ends the range `A-[`.
    // So `[:` does not start a class name, and the `]` of `:]` ends the
    // class. The name and the assertion after it are outside the class.
    let re2 = Re2::new("[A-[:print:]-(?P<1x>a)$").expect("valid");
    assert_eq!(re2.number_of_capturing_groups(), 1);
    assert!(re2.is_match("[-a"));
    let pattern = "[A-[:print:]-(?P<1x>a)";
    let ours = Regex::new(pattern).expect("valid");
    assert_eq!(ours.capture_names().nth(1), Some(Some("1x")));
    assert!(super::looks_ahead("[A-[:x:]$"));
    assert_eq!(name_ranges("[A-[:x:](?<n>a)").first(), Some(&(11..12)));
    // A class name where an item starts, and escapes that hold a `]` or
    // `[:`, must not end the class early.
    for class in [
        r"[[:alpha:]\]]",
        r"[\x{5D}[:digit:]-(]",
        r"[\x41-[:]",
        r"[\d-[:alpha:]]",
    ] {
        let pattern = format!("{class}(?<n>a)");
        let start = class.len() + 3;
        assert_eq!(
            name_ranges(&pattern).first(),
            Some(&(start..start + 1)),
            "{pattern}"
        );
        assert_eq!(counts(&pattern, Options::default()), (1, 1), "{pattern}");
    }
}

#[test]
fn latin1_parenthesis_errors() {
    let latin1 = Options {
        latin1: true,
        ..Options::default()
    };
    let re2 = crate::oracle::re2_options(&latin1);
    let error = Re2::with_options(b"(\xE9", &re2).expect_err("RE2 rejects it");
    let theirs = Err(error.message());
    let ours = ru_re2::bytes::RegexBuilder::new("(\u{E9}")
        .latin1(true)
        .build();
    let ours = ours.expect_err("invalid").to_string();
    let explains =
        |options: &Options, re2, ours: &str| latin1_paren_message("(\u{E9}", options, re2, ours);
    assert!(explains(&latin1, theirs, &ours));
    // None of these fire: the options are not Latin-1, or the message
    // differs.
    assert!(!explains(&Options::default(), theirs, &ours));
    assert!(!explains(&latin1, Err(&ours), error.message()));
}
