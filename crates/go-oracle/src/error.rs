// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! Map Go syntax errors to the corresponding RE2 codes and messages.

use std::fmt;

/// Go's `regexp/syntax.ErrorCode` (`$GOROOT/src/regexp/syntax/parse.go`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GoErrorCode {
    InternalError,
    InvalidCharClass,
    InvalidCharRange,
    InvalidEscape,
    InvalidNamedCapture,
    InvalidPerlOp,
    InvalidRepeatOp,
    InvalidRepeatSize,
    InvalidUtf8,
    MissingBracket,
    MissingParen,
    MissingRepeatArgument,
    TrailingBackslash,
    UnexpectedParen,
    NestingDepth,
    Large,
}

/// Maps each Go diagnostic to its RE2 code and description. Descriptions
/// come from `kErrorStrings` in `re2/regexp.cc` and, for
/// `ErrorPatternTooLarge`, from `re2/re2.cc`.
struct CodeInfo {
    go: &'static str,
    re2: i32,
    description: &'static str,
}

/// Every code, in declaration order (`tests::all_codes`).
const ALL: [GoErrorCode; 16] = [
    GoErrorCode::InternalError,
    GoErrorCode::InvalidCharClass,
    GoErrorCode::InvalidCharRange,
    GoErrorCode::InvalidEscape,
    GoErrorCode::InvalidNamedCapture,
    GoErrorCode::InvalidPerlOp,
    GoErrorCode::InvalidRepeatOp,
    GoErrorCode::InvalidRepeatSize,
    GoErrorCode::InvalidUtf8,
    GoErrorCode::MissingBracket,
    GoErrorCode::MissingParen,
    GoErrorCode::MissingRepeatArgument,
    GoErrorCode::TrailingBackslash,
    GoErrorCode::UnexpectedParen,
    GoErrorCode::NestingDepth,
    GoErrorCode::Large,
];

impl GoErrorCode {
    /// The code whose text in Go is `text`.
    #[must_use]
    pub fn from_go(text: &str) -> Option<Self> {
        ALL.into_iter().find(|code| code.info().go == text)
    }

    fn info(self) -> CodeInfo {
        match self {
            GoErrorCode::InternalError => CodeInfo {
                go: "regexp/syntax: internal error",
                re2: 1,
                description: "unexpected error",
            },
            GoErrorCode::InvalidCharClass => CodeInfo {
                go: "invalid character class",
                re2: 3,
                description: "invalid character class",
            },
            GoErrorCode::InvalidCharRange => CodeInfo {
                go: "invalid character class range",
                re2: 4,
                description: "invalid character class range",
            },
            GoErrorCode::InvalidEscape => CodeInfo {
                go: "invalid escape sequence",
                re2: 2,
                description: "invalid escape sequence",
            },
            GoErrorCode::InvalidNamedCapture => CodeInfo {
                go: "invalid named capture",
                re2: 14,
                description: "invalid named capture group",
            },
            GoErrorCode::InvalidPerlOp => CodeInfo {
                go: "invalid or unsupported Perl syntax",
                re2: 12,
                description: "invalid perl operator",
            },
            GoErrorCode::InvalidRepeatOp => CodeInfo {
                go: "invalid nested repetition operator",
                re2: 11,
                description: "bad repetition operator",
            },
            GoErrorCode::InvalidRepeatSize => CodeInfo {
                go: "invalid repeat count",
                re2: 10,
                description: "invalid repetition size",
            },
            GoErrorCode::InvalidUtf8 => CodeInfo {
                go: "invalid UTF-8",
                re2: 13,
                description: "invalid UTF-8",
            },
            GoErrorCode::MissingBracket => CodeInfo {
                go: "missing closing ]",
                re2: 5,
                description: "missing ]",
            },
            GoErrorCode::MissingParen => CodeInfo {
                go: "missing closing )",
                re2: 6,
                description: "missing )",
            },
            GoErrorCode::MissingRepeatArgument => CodeInfo {
                go: "missing argument to repetition operator",
                re2: 9,
                description: "no argument for repetition operator",
            },
            GoErrorCode::TrailingBackslash => CodeInfo {
                go: "trailing backslash at end of expression",
                re2: 8,
                description: "trailing \\",
            },
            GoErrorCode::UnexpectedParen => CodeInfo {
                go: "unexpected )",
                re2: 7,
                description: "unexpected )",
            },
            // RE2 has no nesting limit. Its size limit is the closest error.
            GoErrorCode::NestingDepth => CodeInfo {
                go: "expression nests too deeply",
                re2: 15,
                description: "pattern too large - compile failed",
            },
            GoErrorCode::Large => CodeInfo {
                go: "expression too large",
                re2: 15,
                description: "pattern too large - compile failed",
            },
        }
    }

    /// The code's text in Go.
    #[must_use]
    pub fn go_text(self) -> &'static str {
        self.info().go
    }

    /// The value of `RE2::ErrorCode` for the same mistake. Go's nesting
    /// and size limits are RE2's `ErrorPatternTooLarge`.
    #[must_use]
    pub fn re2_code(self) -> i32 {
        self.info().re2
    }
}

/// A Go syntax error and the part of the pattern that triggered it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rejection {
    pub code: GoErrorCode,
    pub expr: String,
}

impl Rejection {
    /// Formats the Go error using the corresponding RE2 description.
    ///
    /// RE2 omits the argument for `ErrorPatternTooLarge` and `ErrorBadUTF8`.
    /// Other messages include the fragment reported by Go. For example,
    /// in `a{2000}?` Go identifies `{2000}` while RE2 includes the final `?`.
    #[must_use]
    pub fn re2_message(&self) -> String {
        let CodeInfo {
            re2, description, ..
        } = self.code.info();
        if self.expr.is_empty() || re2 == 13 || re2 == 15 {
            description.to_owned()
        } else {
            format!("{description}: {}", self.expr)
        }
    }
}

impl fmt::Display for Rejection {
    /// Go's own message, as `syntax.Error` formats it.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "error parsing regexp: {}: `{}`",
            self.code.go_text(),
            self.expr
        )
    }
}

#[cfg(test)]
mod tests;
