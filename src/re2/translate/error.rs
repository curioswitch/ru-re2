// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

// Includes work from:
//
// Copyright 2003-2009 The RE2 Authors.  All Rights Reserved.
// Use of this source code is governed by a BSD-style
// license that can be found in the LICENSE file.

//! The errors RE2 reports for an invalid pattern.

use alloc::borrow::ToOwned;
use alloc::string::String;
use core::fmt;

/// RE2's `RE2::ErrorCode`, with the same names and values (`re2/re2.h`).
/// The hidden `__re2` module exposes these codes to ru-re2's bindings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(
    not(feature = "__ru_re2_internal_ffi__"),
    allow(dead_code, reason = "some RE2 error codes are only used by bindings")
)]
pub enum ErrorCode {
    NoError = 0,
    ErrorInternal,
    ErrorBadEscape,
    ErrorBadCharClass,
    ErrorBadCharRange,
    ErrorMissingBracket,
    ErrorMissingParen,
    ErrorUnexpectedParen,
    ErrorTrailingBackslash,
    ErrorRepeatArgument,
    ErrorRepeatSize,
    ErrorRepeatOp,
    ErrorBadPerlOp,
    ErrorBadUTF8,
    ErrorBadNamedCapture,
    ErrorPatternTooLarge,
}

impl ErrorCode {
    /// RE2's description of the error, from `kErrorStrings` in
    /// `re2/regexp.cc`. That table has no entry for `ErrorPatternTooLarge`.
    /// `RE2::error()` returns a fixed message for it, set in `re2/re2.cc`.
    pub(crate) fn text(self) -> &'static str {
        match self {
            Self::NoError => "no error",
            Self::ErrorInternal => "unexpected error",
            Self::ErrorBadEscape => "invalid escape sequence",
            Self::ErrorBadCharClass => "invalid character class",
            Self::ErrorBadCharRange => "invalid character class range",
            Self::ErrorMissingBracket => "missing ]",
            Self::ErrorMissingParen => "missing )",
            Self::ErrorUnexpectedParen => "unexpected )",
            Self::ErrorTrailingBackslash => "trailing \\",
            Self::ErrorRepeatArgument => "no argument for repetition operator",
            Self::ErrorRepeatSize => "invalid repetition size",
            Self::ErrorRepeatOp => "bad repetition operator",
            Self::ErrorBadPerlOp => "invalid perl operator",
            Self::ErrorBadUTF8 => "invalid UTF-8",
            Self::ErrorBadNamedCapture => "invalid named capture group",
            Self::ErrorPatternTooLarge => "pattern too large - compile failed",
        }
    }
}

/// An error for a pattern that RE2 rejects. It has RE2's error code and the
/// part of the pattern at fault, which may be empty.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Error {
    pub(crate) code: ErrorCode,
    pub(crate) arg: String,
}

/// Formats the error like RE2's `RE2::error()`.
impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code.text())?;
        if !self.arg.is_empty() {
            f.write_str(": ")?;
            f.write_str(&self.arg)?;
        }
        Ok(())
    }
}

impl core::error::Error for Error {}

/// Creates an [`Error`] that owns a copy of `arg`.
pub(super) fn error(code: ErrorCode, arg: &str) -> Error {
    Error {
        code,
        arg: arg.to_owned(),
    }
}
