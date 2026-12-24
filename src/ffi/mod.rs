// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! RE2 compatibility for ru-re2's C++ and Python bindings, and others.
//!
//! The bindings use [`compile`] to build an [`Engine`] for range searches
//! and [`set_builder`] to build sets. Bindings that need only the searches of
//! the Rust API use [`regex_builder`] to build its types, which have fewer
//! matchers. All accept RE2's [`Options`].
//! Compilation errors carry an RE2 error code, message and argument.

use alloc::borrow::Cow;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::str;

mod engine;
mod program_size;
mod slot;

pub use crate::re2::translate::ErrorCode;
pub use engine::Engine;
pub use regex::bytes::RegexSet;
pub use slot::{SlotBuf, Slots};

use crate::bytes::{Regex, RegexBuilder, RegexSetBuilder, longest};
use crate::error;
use crate::options::Options as BuilderOptions;

/// Where a match may occur within a search range.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Anchor {
    /// The match may occur anywhere in the range.
    #[default]
    Unanchored = 0,
    /// The match must begin at the start of the range.
    Start = 1,
    /// The match must cover the entire range.
    Both = 2,
}

impl Anchor {
    /// Returns `None` for an invalid `RE2::Anchor` value.
    #[must_use]
    pub fn from_value(value: i32) -> Option<Self> {
        match value {
            0 => Some(Self::Unanchored),
            1 => Some(Self::Start),
            2 => Some(Self::Both),
            _ => None,
        }
    }

    pub(crate) fn wrap(self, pattern: String) -> String {
        match self {
            Self::Unanchored => pattern,
            Self::Start => format!(r"\A(?:{pattern})"),
            Self::Both => format!(r"\A(?:{pattern})\z"),
        }
    }
}

/// `RE2::Options::Encoding`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Encoding {
    /// `EncodingUTF8`, RE2's default.
    #[default]
    Utf8 = 1,
    /// `EncodingLatin1`.
    Latin1 = 2,
}

impl Encoding {
    /// Converts an `RE2::Options::Encoding` value. Like RE2, it returns
    /// Latin-1 for the Latin-1 value and UTF-8 for any other value.
    #[must_use]
    pub fn from_value(value: i32) -> Self {
        if value == Self::Latin1 as i32 {
            Self::Latin1
        } else {
            Self::Utf8
        }
    }
}

/// Options for ru-re2's bindings, with RE2's defaults.
#[derive(Clone, Copy, Debug)]
#[expect(clippy::struct_excessive_bools, reason = "RE2's options")]
pub struct Options {
    /// In bytes. If positive, it sets `regex`'s size limits.
    pub max_mem: i64,
    pub encoding: Encoding,
    /// Accept only POSIX egrep syntax. `^` and `$` then match at line
    /// boundaries unless `one_line` is set.
    pub posix_syntax: bool,
    /// Find the leftmost-longest match, not the leftmost-first one. It makes
    /// no difference to a set, which reports only which patterns match.
    pub longest_match: bool,
    pub literal: bool,
    pub never_nl: bool,
    pub dot_nl: bool,
    pub never_capture: bool,
    pub case_sensitive: bool,
    /// Allow `\d`, `\s`, `\w` and their negations. Like the next two options,
    /// it has an effect only with `posix_syntax`.
    pub perl_classes: bool,
    /// Allow `\b` and `\B`.
    pub word_boundary: bool,
    /// Match `^` and `$` only at the start and end of the text.
    pub one_line: bool,
    /// Python's `re.MULTILINE`, equivalent to an initial `(?m)`.
    pub multi_line: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            // `RE2::Options::kDefaultMaxMem`.
            max_mem: 8 << 20,
            encoding: Encoding::Utf8,
            posix_syntax: false,
            longest_match: false,
            literal: false,
            never_nl: false,
            dot_nl: false,
            never_capture: false,
            case_sensitive: true,
            perl_classes: false,
            word_boundary: false,
            one_line: false,
            multi_line: false,
        }
    }
}

/// An error as RE2 reports it, with a code, a message and the part of the
/// pattern at fault. The message and argument are bytes, because they can
/// quote a pattern that is not UTF-8.
#[derive(Debug, PartialEq, Eq)]
pub struct Error {
    code: ErrorCode,
    message: Vec<u8>,
    arg: Vec<u8>,
}

impl Error {
    /// Creates RE2's `ErrorInternal`, described by `arg`. It is for
    /// something RE2 supports but ru-re2 does not, or for API misuse.
    #[must_use]
    pub fn internal(arg: &str) -> Self {
        let code = ErrorCode::ErrorInternal;
        Self {
            code,
            message: format!("{}: {arg}", code.text()).into_bytes(),
            arg: arg.as_bytes().to_vec(),
        }
    }

    /// Converts the error for the original pattern bytes to RE2's format.
    ///
    /// The message is the same as in the Rust API, with two exceptions:
    ///
    /// - `missing )` and `unexpected )` end with the pattern as given, as in
    ///   RE2. This differs from the parsed text for Latin-1.
    /// - `regex`'s size limit error has RE2's message.
    fn new(error: error::Error, pattern: &[u8]) -> Self {
        let code = error.re2_code();
        let (message, arg) = match error {
            error::Error::Re2(error) => {
                // Both parenthesis errors always quote the whole pattern.
                let arg = match code {
                    ErrorCode::ErrorMissingParen | ErrorCode::ErrorUnexpectedParen
                        if !pattern.is_empty() && pattern != error.arg.as_bytes() =>
                    {
                        pattern.to_vec()
                    }
                    _ => error.arg.into_bytes(),
                };
                let message = if arg.is_empty() {
                    code.text().into()
                } else {
                    [code.text().as_bytes(), b": ", &arg].concat()
                };
                (message, arg)
            }
            error::Error::Syntax(error) => (error.to_string().into_bytes(), Vec::new()),
            error::Error::Regex(regex::Error::Syntax(message)) => {
                (message.into_bytes(), Vec::new())
            }
            error::Error::Regex(_) => (code.text().into(), Vec::new()),
        };
        Self { code, message, arg }
    }

    /// RE2's `ErrorCode`.
    #[must_use]
    pub fn code(&self) -> ErrorCode {
        self.code
    }

    /// RE2's `error()`.
    #[must_use]
    pub fn message(&self) -> &[u8] {
        &self.message
    }

    /// RE2's `error_arg()`.
    #[must_use]
    pub fn arg(&self) -> &[u8] {
        &self.arg
    }
}

/// Reads `pattern` as ru-re2 sees it. Under Latin-1, each byte is one
/// character, as in RE2. Otherwise the bytes must be valid UTF-8, or this
/// returns `ErrorBadUTF8`, even if RE2 would find another error first.
fn read(pattern: &[u8], latin1: bool) -> Result<Cow<'_, str>, Error> {
    if latin1 && !pattern.is_ascii() {
        return Ok(pattern.iter().map(|&byte| char::from(byte)).collect());
    }
    str::from_utf8(pattern).map(Cow::Borrowed).map_err(|_| {
        let code = ErrorCode::ErrorBadUTF8;
        Error {
            code,
            message: code.text().into(),
            arg: Vec::new(),
        }
    })
}

/// Compiles a byte pattern for range searches without keeping the input.
///
/// # Errors
///
/// Returns RE2's error for an invalid pattern or one over the size limit.
pub fn compile(pattern: &[u8], options: &Options) -> Result<Engine, Error> {
    let source = read(pattern, options.encoding == Encoding::Latin1)?;
    Engine::compile(&source, &options.into(), options.longest_match)
        .map_err(|error| Error::new(error, pattern))
}

/// Creates a builder of the Rust API's types for a byte pattern. Pass it to
/// [`build_regex`] or [`build_longest`], which `longest_match` does not affect.
///
/// # Errors
///
/// Returns RE2's error for a pattern that is not valid UTF-8.
pub fn regex_builder(pattern: &[u8], options: &Options) -> Result<RegexBuilder, Error> {
    let source = read(pattern, options.encoding == Encoding::Latin1)?;
    let mut builder = RegexBuilder::new(&source);
    builder.options = options.into();
    Ok(builder)
}

/// [`RegexBuilder::build`] with RE2's errors.
///
/// # Errors
///
/// Returns RE2's error for an invalid pattern or one over the size limit.
pub fn build_regex(builder: &RegexBuilder) -> Result<Regex, Error> {
    builder
        .build_typed()
        .map_err(|error| Error::new(error, &original(builder)))
}

/// [`RegexBuilder::build_longest`] with RE2's errors.
///
/// # Errors
///
/// Returns RE2's error for an invalid pattern or one over the size limit.
pub fn build_longest(builder: &RegexBuilder) -> Result<longest::Regex, Error> {
    builder
        .build_longest_typed()
        .map_err(|error| Error::new(error, &original(builder)))
}

/// The bytes that [`regex_builder`] read the pattern from.
fn original(builder: &RegexBuilder) -> Vec<u8> {
    if builder.options.re2.latin1 {
        // Without the bytes, the error quotes the parsed text.
        let bytes: Result<_, _> = builder.pattern.chars().map(u8::try_from).collect();
        return bytes.unwrap_or_default();
    }
    builder.pattern.as_bytes().to_vec()
}

/// Creates an empty `RE2::Set` builder with `options` and `anchor`.
#[must_use]
pub fn set_builder(options: &Options, anchor: Anchor) -> RegexSetBuilder {
    let mut builder = RegexSetBuilder::new([] as [&str; 0]);
    builder.options = options.into();
    builder.anchor = anchor;
    builder
}

/// RE2's `Set::Add`. Reads `pattern` (bytes) with the builder's options and
/// returns its index.
///
/// # Errors
///
/// Returns RE2's error for an invalid pattern. The pattern is not added.
pub fn add(builder: &mut RegexSetBuilder, pattern: &[u8]) -> Result<usize, Error> {
    let source = read(pattern, builder.options.re2.latin1)?;
    builder
        .add_typed(source)
        .map_err(|error| Error::new(error, pattern))
}

/// RE2's `Set::Compile`.
///
/// # Errors
///
/// Returns RE2's error. For patterns that [`add`] accepted, only the size
/// limit can fail.
pub fn build(builder: &RegexSetBuilder) -> Result<RegexSet, Error> {
    builder
        .build_typed()
        .map_err(|error| Error::new(error, &[]))
}

/// Compiles a range engine with the settings of a Rust builder, so that
/// tests can compare the two and set limits that [`Options`] cannot express.
/// `longest_match` selects the matches of the `longest` types.
///
/// # Errors
///
/// Returns a syntax or size error if the range programs cannot be built.
pub fn build_engine(builder: &RegexBuilder, longest_match: bool) -> Result<Engine, regex::Error> {
    Ok(Engine::compile(
        &builder.pattern,
        &builder.options,
        longest_match,
    )?)
}

impl From<&Options> for BuilderOptions {
    fn from(options: &Options) -> Self {
        // RE2's default 8 MiB gives regex's default 10 MiB NFA and 2 MiB cache.
        let budget = usize::try_from(options.max_mem.max(0)).unwrap_or(usize::MAX);
        Self {
            case_insensitive: !options.case_sensitive,
            multi_line: options.multi_line,
            dot_matches_new_line: options.dot_nl,
            size_limit: (budget > 0).then_some(budget.saturating_add(budget / 4)),
            dfa_size_limit: (budget > 0).then_some(budget / 4),
            re2: crate::re2::translate::Options {
                literal: options.literal,
                never_nl: options.never_nl,
                never_capture: options.never_capture,
                latin1: options.encoding == Encoding::Latin1,
                posix_syntax: options.posix_syntax,
                perl_classes: options.perl_classes,
                word_boundary: options.word_boundary,
                one_line: options.one_line,
                ..Default::default()
            },
            ..Self::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        BuilderOptions, Encoding, Options, build_longest, build_regex, compile, regex_builder,
    };

    #[test]
    fn max_mem_sets_both_limits() {
        for (max_mem, size_limit, dfa_size_limit) in [
            (4096, Some(5120), Some(1024)),
            (8 << 20, Some(10 << 20), Some(2 << 20)),
            (0, None, None),
            (-1, None, None),
        ] {
            let options = Options {
                max_mem,
                ..Options::default()
            };
            let options = BuilderOptions::from(&options);
            assert_eq!(options.size_limit, size_limit);
            assert_eq!(options.dfa_size_limit, dfa_size_limit);
        }
    }

    /// The Rust types report the same errors as the range engine.
    #[test]
    fn rust_types_have_typed_errors() {
        let nested = [&[b'('; 300][..], b"a", &[b')'; 300]].concat();
        for (pattern, encoding, max_mem) in [
            (&b"a**"[..], Encoding::Utf8, 0),
            (b"\xff(", Encoding::Latin1, 0),
            (b"\xff)", Encoding::Latin1, 0),
            (b"a{1000}", Encoding::Utf8, 1000),
            (&nested, Encoding::Utf8, 0),
        ] {
            let options = Options {
                max_mem,
                encoding,
                ..Options::default()
            };
            let error = compile(pattern, &options).unwrap_err();
            let builder = regex_builder(pattern, &options).unwrap();
            assert_eq!(build_regex(&builder).unwrap_err(), error);
            assert_eq!(build_longest(&builder).unwrap_err(), error);
        }
    }

    #[test]
    fn unknown_encodings_are_utf8() {
        for (value, encoding) in [
            (0, Encoding::Utf8),
            (1, Encoding::Utf8),
            (2, Encoding::Latin1),
            (3, Encoding::Utf8),
        ] {
            assert_eq!(Encoding::from_value(value), encoding);
        }
    }
}
