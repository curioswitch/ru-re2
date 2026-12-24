// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! Go's verdict counts only where a rule documents the
//! difference from RE2. Without a rule, a ru-re2 that takes up syntax that Go
//! accepts and RE2 rejects, or rejects syntax that RE2 accepts, fails.

use super::compiles;
use crate::differences::{ANY_BYTE, RE2_TOO_LARGE};
use crate::go::{Go, go_verdict_rule, undocumented, verdict_accepted};
use crate::input::{Anchor, Options};
use crate::oracle::re2_options;
use re2_oracle::Regex as Re2;

/// `\p` names that Go 1.27 accepts and RE2 rejects: Go folds case, drops
/// spaces and underscores, and knows long names, `ASCII`, `Assigned`,
/// `Cn` and `LC`, and Unicode 16.0.0 and 17.0.0 scripts.
const LOOSE_NAMES: [&str; 20] = [
    r"\p{greek}",
    r"\p{Letter}",
    r"\p{letter}",
    r"\p{ASCII}",
    r"\p{Assigned}",
    r"\p{LC}",
    r"\p{Cn}",
    r"\p{L_u}",
    r"\p{ Lu }",
    r"\p{lu}",
    r"\pl",
    r"\p{Garay}",
    r"\p{Sidetic}",
    r"\p{any}",
    r"[\p{letter}]",
    r"\P{letter}",
    r"\p{^letter}",
    r"(\p{lu})x",
    r"\p{common}",
    r"\p{Cased_Letter}",
];

#[test]
fn go_only_syntax_needs_a_rule() {
    let options = Options::default();
    for pattern in LOOSE_NAMES {
        let re2 = Re2::new(pattern).expect_err(pattern);
        let re2 = Err(re2.message());
        let go = Go::new(pattern, &options).verdict();
        assert_eq!(go, Ok(()), "{pattern}");
        // ru-re2 gives RE2's verdict, and compiling as a target does
        // accepts that.
        let ours = ru_re2::bytes::Regex::new(pattern).map(drop);
        let ours = ours.map_err(|error| error.to_string());
        assert_eq!(
            ours.as_ref().map_err(String::as_str).copied(),
            re2,
            "{pattern}"
        );
        assert!(!compiles(pattern, options), "{pattern}");
        // A ru-re2 that accepted the name as Go does would agree with Go.
        // No rule documents that, so it is not accepted.
        assert_eq!(go_verdict_rule(pattern, &options, re2, Ok(())), None);
        let accepted = verdict_accepted((pattern, &options), re2, Ok(()), || go.clone());
        assert!(!accepted, "{pattern}");
        assert_ne!(undocumented(Ok(()), &go), "");
    }
}

#[test]
fn compilation_differences_checked_against_go() {
    let options = Options::default();
    let too_large = r"\pL{1000}\C";
    for (pattern, rule) in [
        (r"\C", "rejects_any_byte"),
        (r"a\C{1000000000}", "rejects_any_byte"),
        ("(?P<é>a)", "capture_names"),
        ("(?<aé>a)(?P<n>b)", "capture_names"),
        ("a{1000000000}", "repeat_count_overflow"),
        ("a{2,1000000000}?", "repeat_count_overflow"),
        (too_large, "limits"),
    ] {
        let re2 = Re2::new(pattern).map(drop);
        let re2 = re2.as_ref().map_err(re2_oracle::Error::message);
        let ours = ru_re2::Regex::new(pattern).expect_err(pattern).to_string();
        let go = Go::new(pattern, &options).verdict();
        assert_eq!(go.as_ref(), Err(&ours), "{pattern}");
        assert_ne!(re2.copied(), Err(ours.as_str()), "{pattern}");
        let ours = Err(ours.as_str());
        assert_eq!(
            go_verdict_rule(pattern, &options, re2.copied(), ours),
            Some(rule)
        );
        let accepted = verdict_accepted((pattern, &options), re2.copied(), ours, || go.clone());
        assert!(accepted, "{pattern}");
        assert!(!compiles(pattern, options), "{pattern}");
    }
    assert_eq!(
        Re2::new(too_large)
            .map(drop)
            .map_err(|e| e.message().to_owned()),
        Err(RE2_TOO_LARGE.to_owned())
    );
    // The same errors are not documented where the pattern has nothing of
    // the rule's kind, or under `literal`, which has no syntax.
    let literal = Options {
        literal: true,
        ..Options::default()
    };
    let none =
        |pattern, options: &Options, ours| go_verdict_rule(pattern, options, Ok(()), Err(ours));
    assert_eq!(none(r"\Q\C\E", &options, ANY_BYTE), None);
    assert_eq!(none(r"\C", &literal, ANY_BYTE), None);
    let named = "invalid named capture group: (?P<a>";
    assert_eq!(none("(?P<a>x)", &options, named), None);
    let size = "invalid repetition size: {1001}";
    assert_eq!(none("a{1001}", &options, size), None);
    assert_eq!(none("a{0100000000}", &options, size), None);
}

#[test]
fn posix_syntax_accepts_only_the_exact_overflow_error() {
    let posix = Options {
        posix_syntax: true,
        ..Options::default()
    };
    // Go rejects stacked operators, so its verdict cannot decide the second.
    for (pattern, count) in [
        ("a{1000000000}", "{1000000000}"),
        ("a**(b{2,1000000000})?", "{2,1000000000}"),
    ] {
        assert!(Re2::with_options(pattern.as_bytes(), &re2_options(&posix)).is_ok());
        let ours = ru_re2::RegexBuilder::new(pattern)
            .posix_syntax(true)
            .build();
        let ours = ours.expect_err(pattern).to_string();
        assert_eq!(ours, format!("invalid repetition size: {count}"));
        let accepted = |ours| {
            verdict_accepted((pattern, &posix), Ok(()), Err(ours), || {
                unreachable!("Go does not check POSIX syntax")
            })
        };
        assert!(accepted(&ours));
        assert!(!accepted("invalid repetition size: {3}"));
        assert!(!accepted("missing ): a"));
    }
    // RE2 reads the count as text here too, and then the size is the error.
    let large = format!("{}a{{1000000000}}", "[^a]{1000}".repeat(60));
    let re2 = Re2::with_options(large.as_bytes(), &re2_options(&posix));
    let re2 = re2.expect_err("too large");
    assert_eq!(re2.message(), RE2_TOO_LARGE);
    let ours = ru_re2::RegexBuilder::new(&large).posix_syntax(true).build();
    let ours = ours.expect_err("overflow").to_string();
    let re2 = Err(re2.message());
    assert!(verdict_accepted((&large, &posix), re2, Err(&ours), || Ok(
        ()
    )));
    // Both report an earlier error, and the rule does not excuse another one.
    let pattern = r"\d{1000000000}";
    let re2 = Re2::with_options(pattern.as_bytes(), &re2_options(&posix));
    let re2 = re2.expect_err(pattern);
    let ours = ru_re2::RegexBuilder::new(pattern)
        .posix_syntax(true)
        .build();
    assert_eq!(ours.expect_err(pattern).to_string(), re2.message());
    let late = Err("invalid repetition size: {1000000000}");
    let re2 = Err(re2.message());
    assert!(!verdict_accepted((pattern, &posix), re2, late, || Ok(())));
}

#[test]
fn go_does_not_judge_posix_or_longest_searches() {
    let search = |options| Go::new("a|ab", &options).search(b"ab", 0..2, Anchor::Unanchored);
    assert_eq!(search(Options::default()), Some(Some(vec![Some(0..1)])));
    for (posix_syntax, longest_match) in [(true, false), (false, true)] {
        let options = Options {
            posix_syntax,
            longest_match,
            ..Options::default()
        };
        assert_eq!(search(options), None);
    }
}

#[test]
fn latin1_any_byte_before_go_verdict() {
    // Found by the `search` target. In Latin-1, RE2 and ru-re2 read `\C` as
    // any byte, which Go rejects. Go therefore reads a `.` there, and its
    // verdict is on the count after it.
    let latin1 = Options {
        latin1: true,
        ..Options::default()
    };
    let pattern = r"\C{9999999999}";
    assert_eq!(crate::go::go_pattern(pattern, &latin1), ".{9999999999}");
    let ours = ru_re2::bytes::RegexBuilder::new(pattern)
        .latin1(true)
        .build();
    let ours = ours.expect_err("too large a count").to_string();
    assert_eq!(ours, "invalid repetition size: {9999999999}");
    let re2 = crate::oracle::re2_options(&latin1);
    assert!(Re2::with_options(pattern.as_bytes(), &re2).is_ok());
    let go = Go::new(pattern, &latin1);
    assert!(verdict_accepted(
        (pattern, &latin1),
        Ok(()),
        Err(&ours),
        || go.verdict()
    ));
}
