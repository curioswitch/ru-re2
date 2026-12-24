// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! Check that the filter for `\C` respects error order. An invalid capture
//! name or overflowing repetition earlier in the pattern takes precedence.

use super::{
    ANY_BYTE, first_any_byte, go_accepts_name, go_error_before, overflowing_repeats,
    rejects_any_byte,
};
use crate::input::Options;
use re2_oracle::Regex as Re2;
use ru_re2::{Regex, bytes};

fn errors(pattern: &str) -> [String; 2] {
    [
        Regex::new(pattern).expect_err(pattern).to_string(),
        bytes::Regex::new(pattern).expect_err(pattern).to_string(),
    ]
}

#[test]
fn rejects_any_byte_only_as_the_first_error() {
    let options = Options::default();
    // RE2 accepts each pattern. ru-re2 and Go report the earlier error, so a
    // `\C` error would be a regression, which the rule must not hide.
    for (pattern, first) in [
        (r"(?P<é>a)\C", "invalid named capture group: (?P<é>"),
        (r"(?P<中>x)(\C)", "invalid named capture group: (?P<中>"),
        (r"(?<aé>x)\C", "invalid named capture group: (?<aé>"),
        (r"a{1000000000}\C", "invalid repetition size: {1000000000}"),
        (
            r"a{2,1000000000}?\C",
            "invalid repetition size: {2,1000000000}",
        ),
    ] {
        assert!(Re2::new(pattern).is_ok(), "{pattern}");
        assert_eq!(errors(pattern), [first, first], "{pattern}");
        assert!(
            !rejects_any_byte(pattern, &options, Ok(()), ANY_BYTE),
            "{pattern}"
        );
    }
    // Here the `\C` comes first, because the other construct is after it or
    // is not an error.
    for pattern in [
        r"\C(?P<é>a)",
        r"\C{1000000000}",
        r"\Ca{1000000000}",
        r"(?P<a_1>x)\C",
        r"(?P<1>x)\C",
        r"a{0100000000}\C",
        r"a{1000000000\C",
        r"[(?P<é>]\C",
        r"\Q{1000000000}\E\C",
    ] {
        assert!(Re2::new(pattern).is_ok(), "{pattern}");
        assert_eq!(errors(pattern), [ANY_BYTE, ANY_BYTE], "{pattern}");
        assert!(
            rejects_any_byte(pattern, &options, Ok(()), ANY_BYTE),
            "{pattern}"
        );
    }
}

#[test]
fn scan_finds_any_byte_names_and_overflowing_counts() {
    assert_eq!(first_any_byte(r"a\C"), Some(1));
    assert_eq!(first_any_byte(r"[\C]\Q\C\E\\C(?P<\C>a)x\C"), Some(23));
    assert_eq!(first_any_byte(r"\Q\C"), None);
    assert_eq!(overflowing_repeats("a{1000000000}b{2}"), [1]);
    assert_eq!(overflowing_repeats("a{1,9999999999}{1000000000,}"), [1, 15]);
    for pattern in [
        "a{999999999}",
        "a{0100000000}",
        "a{1000000000",
        "a{1000000000,x}",
        "[{1000000000}]",
        r"\Q{1000000000}",
        "(?P<{1000000000}>a)",
    ] {
        assert!(overflowing_repeats(pattern).is_empty(), "{pattern}");
    }
    assert!(go_accepts_name("a_Z9"));
    for name in ["", "é", "a.b", "a-b", "\u{1C89}"] {
        assert!(!go_accepts_name(name), "{name:?}");
    }
    assert!(go_error_before(r"(?P<é>a)\C", 8));
    assert!(!go_error_before(r"\C(?P<é>a)", 0));
}
