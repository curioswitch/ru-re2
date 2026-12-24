// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! Tests that `regex` errors map to RE2's error codes. The code comes from
//! the kind of the `regex` error, not from its message, which quotes the
//! pattern.

use ru_re2_cpp::Options;

use super::set::ReSet;
use super::{BOTH, START, UNANCHORED, compile, error};

/// `ErrorPatternTooLarge`.
const PATTERN_TOO_LARGE: i32 = 15;

/// A pattern nested more deeply than `regex` allows. It quotes the words of
/// another error, which must not change the code.
fn nested() -> String {
    let (open, close) = ("(".repeat(300), ")".repeat(300));
    format!("{open}invalid named capture group{close}")
}

#[test]
fn nesting_codes() {
    let (code, message, arg) = error(&compile(&nested()));
    assert_eq!((code, &*arg), (PATTERN_TOO_LARGE, ""));
    assert!(
        message.contains("exceed the maximum number of nested"),
        "{message}"
    );
}

#[test]
fn set_nesting_codes() {
    for anchor in [UNANCHORED, START, BOTH] {
        let set = ReSet::new(&Options::default(), anchor);
        assert_eq!(set.add(nested().as_bytes()), -1);
        let (code, message, arg) = set.error();
        assert_eq!((code, &*arg), (PATTERN_TOO_LARGE, &b""[..]));
        let message = String::from_utf8(message).unwrap();
        assert!(
            message.contains("exceed the maximum number of nested"),
            "{message}"
        );
    }
}
