// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! Why a pattern or a set did not compile.
//!
//! The Rust API converts errors to `regex::Error`. The bindings use
//! the original error kind to select an RE2 code. Matching on the message
//! could mistake text in the quoted pattern for part of the error.

use alloc::boxed::Box;
use alloc::string::ToString;

use regex_automata::meta;
#[cfg(feature = "__ru_re2_internal_ffi__")]
use regex_syntax::ast::ErrorKind;

use crate::re2::translate;
#[cfg(feature = "__ru_re2_internal_ffi__")]
use crate::re2::translate::ErrorCode;

/// An error from compiling a pattern or a set.
#[derive(Debug)]
pub(crate) enum Error {
    /// RE2 rejects the pattern. This is the translator's error, with RE2's
    /// code.
    Re2(translate::Error),
    /// `regex` rejects the translated pattern.
    Syntax(Box<regex_syntax::Error>),
    /// Any other error from `regex`: its size limit, an error from `meta`
    /// that is not a parse error, or any error from a set's builder. A set's
    /// builder reports a parse error only as a message.
    Regex(regex::Error),
}

impl From<translate::Error> for Error {
    fn from(error: translate::Error) -> Self {
        Self::Re2(error)
    }
}

impl From<Box<regex_syntax::Error>> for Error {
    fn from(error: Box<regex_syntax::Error>) -> Self {
        Self::Syntax(error)
    }
}

/// Converts to the error the public API returns. The translator's errors
/// keep RE2's message, and the others are reported as `regex` reports them.
impl From<Error> for regex::Error {
    fn from(error: Error) -> Self {
        match error {
            Error::Re2(error) => Self::Syntax(error.to_string()),
            Error::Syntax(error) => Self::Syntax(error.to_string()),
            Error::Regex(error) => error,
        }
    }
}

impl Error {
    /// Converts `meta`'s error for an already parsed pattern, as `regex`
    /// reports it.
    pub(crate) fn from_meta(error: &meta::BuildError) -> Self {
        Self::Regex(match error.size_limit() {
            Some(limit) => regex::Error::CompiledTooBig(limit),
            None => regex::Error::Syntax(error.to_string()),
        })
    }

    /// Returns RE2's error code. For errors from `regex` this is:
    /// - `ErrorPatternTooLarge` for the size and nesting limits,
    /// - `ErrorInternal` for anything else.
    #[cfg(feature = "__ru_re2_internal_ffi__")]
    pub(crate) fn re2_code(&self) -> ErrorCode {
        match self {
            Self::Re2(error) => error.code,
            Self::Syntax(error) => syntax_code(error),
            Self::Regex(regex::Error::CompiledTooBig(_)) => ErrorCode::ErrorPatternTooLarge,
            Self::Regex(_) => ErrorCode::ErrorInternal,
        }
    }
}

/// Maps parser errors to RE2 codes. Of these, a translated pattern should
/// only exceed the nesting limit.
#[cfg(feature = "__ru_re2_internal_ffi__")]
fn syntax_code(error: &regex_syntax::Error) -> ErrorCode {
    let regex_syntax::Error::Parse(error) = error else {
        return ErrorCode::ErrorInternal;
    };
    match error.kind() {
        ErrorKind::NestLimitExceeded(_) => ErrorCode::ErrorPatternTooLarge,
        _ => ErrorCode::ErrorInternal,
    }
}

#[cfg(all(test, feature = "__ru_re2_internal_ffi__"))]
mod tests;
