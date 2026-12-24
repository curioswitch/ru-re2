// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! Run the same examples against ru-re2 and, with `--features upstream`,
//! `regex`. Each crate uses its own replacement syntax. After upgrading
//! `regex`, run `regenerate.sh` to update the list of tested methods.

#![allow(clippy::invalid_regex, reason = "exercise syntax errors")]

#[cfg(not(feature = "upstream"))]
use regex as api;
#[cfg(feature = "upstream")]
use upstream_regex as api;

mod builders_bytes;
mod builders_string;
mod bytes;
mod set_bytes;
mod set_string;
mod string;

// Use the same operations with the replacement syntax of each crate.
#[cfg(feature = "upstream")]
mod template {
    pub const SWAP: &str = "$second $first";
    pub const JOIN: &str = "${second}_$first";
    pub const DATE: &str = "$month/$year";
    pub const WRAP: &str = "<$1>";
    pub const GROUP: &str = "$1";
}

#[cfg(not(feature = "upstream"))]
mod template {
    pub const SWAP: &str = r"\2 \1";
    pub const JOIN: &str = r"\2_\1";
    pub const DATE: &str = r"\2/\1";
    pub const WRAP: &str = r"<\1>";
    pub const GROUP: &str = r"\1";
}

#[test]
fn method_resolution() {
    // Each type has its own methods, so their paths work too.
    let matches: fn(&api::Regex, &str) -> bool = api::Regex::is_match;
    assert!(matches(&api::Regex::new("x").unwrap(), "x"));
}

#[test]
fn free_functions() {
    assert_eq!(api::escape("a.b*c"), r"a\.b\*c");
    let err: api::Error = api::Regex::new("(").unwrap_err();
    let _ = (err.clone(), err.to_string(), format!("{err:?}"));
    assert_eq!(err, err.clone());
    let _: &dyn std::error::Error = &err;
    let too_big = api::RegexBuilder::new(r"\w{100}").size_limit(10).build();
    assert!(matches!(too_big, Err(api::Error::CompiledTooBig(_))));
    assert!(matches!(api::Regex::new("("), Err(api::Error::Syntax(_))));
}
