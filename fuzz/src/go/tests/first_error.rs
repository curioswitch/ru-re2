// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! Check error precedence. A later construct that only Go rejects must
//! never hide an earlier error reported by RE2.

use crate::differences::ANY_BYTE;
use crate::go::{Go, go_verdict_rule, re2_rejects_before, verdict_accepted};
use crate::input::Options;
use re2_oracle::Regex as Re2;

fn re2_verdict(pattern: &str) -> Result<(), String> {
    Re2::new(pattern)
        .map(drop)
        .map_err(|error| error.message().to_owned())
}

/// A ru-re2 that took up Go's loose `\p` names would give Go's error for
/// the rule's construct after one, as Go does. RE2 rejects the name first.
#[test]
fn earlier_re2_error_is_not_a_rule() {
    let options = Options::default();
    for pattern in [
        r"\p{greek}(?P<é>a)",
        r"\pl\C",
        r"\p{greek}a{1000000000}",
        r"\p{latin}x(?<ü>y)",
        r"(\p{Letter})\C",
        r"\p{greek}{1000000000}",
    ] {
        let re2 = re2_verdict(pattern);
        let go = Go::new(pattern, &options).verdict();
        let buggy = go.as_ref().map_err(String::as_str).copied();
        assert!(buggy.is_err(), "{pattern}");
        assert!(re2.is_err(), "{pattern}");
        let re2 = re2.as_ref().map_err(String::as_str).copied();
        assert_eq!(
            go_verdict_rule(pattern, &options, re2, buggy),
            None,
            "{pattern}"
        );
        let accepted = verdict_accepted((pattern, &options), re2, buggy, || go.clone());
        assert!(!accepted, "{pattern}");
    }
}

/// The construct is the first error, and the rule holds, if RE2's error
/// comes after the construct or is one that RE2 finds only at the end.
#[test]
fn later_re2_error_keeps_the_rule() {
    let options = Options::default();
    for (pattern, rule) in [
        (r"(?P<é>a)\p{greek}", "capture_names"),
        (r"(?P<é>a)**", "capture_names"),
        (r"\C\pl", "rejects_any_byte"),
        (r"(\C", "rejects_any_byte"),
        (r"a{1000000000}\p{greek}", "repeat_count_overflow"),
        (r"(a{1000000000}", "repeat_count_overflow"),
    ] {
        let re2 = re2_verdict(pattern);
        assert!(re2.is_err(), "{pattern}");
        let re2 = re2.as_ref().map_err(String::as_str).copied();
        let go = Go::new(pattern, &options).verdict();
        let ours = ru_re2::Regex::new(pattern)
            .map(drop)
            .map_err(|error| error.to_string());
        assert_eq!(ours, go, "{pattern}");
        let ours = ours.as_ref().map_err(String::as_str).copied();
        assert_eq!(
            go_verdict_rule(pattern, &options, re2, ours),
            Some(rule),
            "{pattern}"
        );
        let accepted = verdict_accepted((pattern, &options), re2, ours, || go.clone());
        assert!(accepted, "{pattern}");
    }
}

#[test]
fn rejects_before() {
    let options = Options::default();
    let pattern = r"\pl\C";
    let re2 = re2_verdict(pattern);
    let re2 = re2.as_ref().map_err(String::as_str).copied();
    assert!(re2_rejects_before(pattern, &options, re2, 3));
    // There is no text before the start, and nothing to reject where RE2
    // accepts the pattern.
    assert!(!re2_rejects_before(pattern, &options, re2, 0));
    assert!(!re2_rejects_before(r"a\C", &options, Ok(()), 1));
    // A missing `)` quotes the whole pattern in the message.
    let missing = re2_verdict(r"(a\C");
    let missing = missing.as_ref().map_err(String::as_str).copied();
    assert!(missing.is_err());
    assert!(!re2_rejects_before(r"(a\C", &options, missing, 2));
    assert_eq!(ANY_BYTE, r"invalid escape sequence: \C");
}
