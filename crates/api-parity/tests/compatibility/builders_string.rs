// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! `regex::RegexBuilder` and `regex::RegexSetBuilder`.
//!
//! The methods ru-re2 omits are only called with
//! `--features upstream`.

use crate::api::{RegexBuilder, RegexSetBuilder};

#[test]
fn regex_builder() {
    let mut builder = RegexBuilder::new(r"^a.b$");
    builder
        .case_insensitive(true)
        .multi_line(true)
        .dot_matches_new_line(true)
        .swap_greed(false)
        .size_limit(10 * (1 << 20))
        .dfa_size_limit(2 * (1 << 20))
        .nest_limit(250);
    let re = builder.build().unwrap();
    assert!(re.is_match("A\nB"));
    let cloned = builder.clone();
    assert!(cloned.build().unwrap().is_match("a\nb"));
    assert!(format!("{builder:?}").contains("RegexBuilder"));
    assert!(RegexBuilder::new("(").build().is_err());
    let lazy = RegexBuilder::new("a+").swap_greed(true).build().unwrap();
    assert_eq!(lazy.find("aaa").unwrap().as_str(), "a");
    let nested = RegexBuilder::new("((((a))))").nest_limit(2).build();
    assert!(nested.is_err());
}

#[cfg(feature = "upstream")]
#[test]
fn upstream_only() {
    let mut builder = RegexBuilder::new(r"^ a \d $");
    builder
        .unicode(false)
        .ignore_whitespace(true)
        .octal(true)
        .crlf(true)
        .line_terminator(b'\n');
    let re = builder.build().unwrap();
    assert!(re.is_match("a1"));
    let unicode = RegexBuilder::new(r"\w").unicode(false).build().unwrap();
    assert!(!unicode.is_match("\u{e9}"));
    let mut set_builder = RegexSetBuilder::new([r"^ a $"]);
    set_builder
        .unicode(false)
        .ignore_whitespace(true)
        .octal(true)
        .crlf(true)
        .line_terminator(b'\n');
    assert!(set_builder.build().unwrap().is_match("a"));
}

#[test]
fn regex_set_builder() {
    let mut builder = RegexSetBuilder::new([r"^a.b$", r"c"]);
    builder
        .case_insensitive(true)
        .multi_line(true)
        .dot_matches_new_line(true)
        .swap_greed(false)
        .size_limit(10 * (1 << 20))
        .dfa_size_limit(2 * (1 << 20))
        .nest_limit(250);
    let set = builder.build().unwrap();
    assert!(set.is_match("A\nB"));
    let cloned = builder.clone();
    assert_eq!(cloned.build().unwrap().len(), 2);
    assert!(format!("{builder:?}").contains("RegexSetBuilder"));
    let from_vec = RegexSetBuilder::new(vec![String::from("a")]);
    assert_eq!(from_vec.build().unwrap().len(), 1);
    assert!(RegexSetBuilder::new(["("]).build().is_err());
}
