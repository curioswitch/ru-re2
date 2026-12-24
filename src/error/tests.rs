// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! Tests that errors map to the right RE2 codes by type, and that the public
//! API keeps its messages.

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use regex_syntax::ParserBuilder;

use super::{Error, syntax_code};
use crate::__re2::{self, ErrorCode};
use crate::bytes::RegexSetBuilder;
use crate::ffi::Anchor;

#[test]
fn syntax_codes_by_kind() {
    let parse = |pattern| regex_syntax::parse(pattern).unwrap_err();
    let nested = ParserBuilder::new()
        .nest_limit(1)
        .build()
        .parse("((a))")
        .unwrap_err();
    for (error, code) in [
        (nested, ErrorCode::ErrorPatternTooLarge),
        (parse("[a"), ErrorCode::ErrorInternal),
        (parse(r"(?-u:\xFF)"), ErrorCode::ErrorInternal),
    ] {
        assert_eq!(syntax_code(&error), code, "{error}");
    }
}

#[test]
fn other_codes() {
    let options = crate::re2::translate::Options::default();
    let re2 = Error::Re2(crate::re2::translate::translate("a**", options).unwrap_err());
    assert_eq!(re2.re2_code(), ErrorCode::ErrorRepeatOp);
    let too_big = Error::Regex(regex::Error::CompiledTooBig(1));
    assert_eq!(too_big.re2_code(), ErrorCode::ErrorPatternTooLarge);
    let other = Error::Regex(regex::Error::Syntax("error building NFA".into()));
    assert_eq!(other.re2_code(), ErrorCode::ErrorInternal);
}

/// A pattern nested more deeply than `regex` allows. Its literal text is from
/// the message of the size limit.
fn nested() -> String {
    let (open, close) = ("(".repeat(300), ")".repeat(300));
    format!("{open}Compiled regex exceeds size limit{close}")
}

/// The Rust API's message for comparison with the bindings.
fn public_message(pattern: &str) -> Vec<u8> {
    let error = crate::bytes::Regex::new(pattern).unwrap_err();
    error.to_string().into_bytes()
}

#[test]
fn deep_nesting_is_too_large() {
    let pattern = &nested();
    let error = __re2::compile(pattern.as_bytes(), &__re2::Options::default());
    let error = error.unwrap_err();
    assert_eq!(error.code(), ErrorCode::ErrorPatternTooLarge);
    assert_eq!(error.message(), public_message(pattern));
    assert_eq!(error.arg(), b"");
    for anchor in [Anchor::Unanchored, Anchor::Start, Anchor::Both] {
        let mut builder = __re2::set_builder(&__re2::Options::default(), anchor);
        let added = __re2::add(&mut builder, pattern.as_bytes()).unwrap_err();
        assert_eq!(added, error, "{anchor:?}");
    }
    // A set built from all its patterns at once, which no binding does,
    // fails in `build` with `regex`'s error and the public API's message.
    let built = __re2::build(&RegexSetBuilder::new(["a", pattern])).unwrap_err();
    assert_eq!(built.code(), ErrorCode::ErrorInternal);
    assert_eq!(built.message(), error.message());
    let message = RegexSetBuilder::new(["a", pattern]).build().unwrap_err();
    assert_eq!(message.to_string().as_bytes(), error.message());
}

/// A set's builder reports `regex`'s error unchanged. `regex` identifies a
/// parse error only by its message, and the bindings' `add` parses each
/// pattern before `build`.
#[test]
fn set_build_errors_are_regex_errors() {
    let error = RegexSetBuilder::new(["a", &nested()])
        .build_typed()
        .unwrap_err();
    assert!(matches!(error, Error::Regex(regex::Error::Syntax(_))));
    assert_eq!(error.re2_code(), ErrorCode::ErrorInternal);
    let too_big = RegexSetBuilder::new([r"\pL{100}"])
        .size_limit(1000)
        .build_typed()
        .unwrap_err();
    assert_eq!(too_big.re2_code(), ErrorCode::ErrorPatternTooLarge);
}
