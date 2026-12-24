// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

// Includes work from:
//
// Copyright (c) 2014 The Rust Project Developers
// Licensed under the MIT license that can be found in the NOTICE.txt file.

//! Search strings and byte slices using RE2 regular expressions.
//!
//! Use `ru-re2` when a schema, configuration format or API specifies RE2
//! patterns. Add `ru-re2 = "0.1"` to your dependencies in `Cargo.toml`.
//!
//! ```
//! use ru_re2::Regex;
//!
//! let re = Regex::new(r"\Q[WARN]\E (?P<message>.+)")?;
//! let caps = re.captures("[WARN] disk almost full").unwrap();
//! assert_eq!(&caps["message"], "disk almost full");
//! # Ok::<(), ru_re2::Error>(())
//! ```
//!
//! In this pattern, `\Q` and `\E` quote the literal text `[WARN]`. Without
//! them, `[WARN]` would match a single `W`, `A`, `R` or `N`.
//!
//! # Choosing a search
//!
//! Compile a pattern once with [`Regex::new`] and reuse it across searches.
//! For a string literal, [`regex!`] compiles the pattern on first use.
//!
//! | Task | Method or type |
//! |---|---|
//! | Check whether a pattern matches | [`is_match`](Regex::is_match) |
//! | Find the first match or all non-overlapping matches | [`find`](Regex::find) or [`find_iter`](Regex::find_iter) |
//! | Extract capture groups | [`captures`](Regex::captures) or [`captures_iter`](Regex::captures_iter) |
//! | Start a search at a byte offset | [`find_at`](Regex::find_at) |
//! | Find out which patterns match | [`RegexSet`] |
//!
//! For input that may contain invalid UTF-8, use [`bytes::Regex`].
//!
//! These types prefer earlier alternatives, so `a|ab` matches only `a` in
//! `ab`. Use [`longest::Regex`] to find the longest match, as RE2 does with
//! `longest_match`.
//!
//! # Pattern syntax
//!
//! Patterns use [RE2 syntax](https://github.com/google/re2/wiki/Syntax).
//!
//! - `\d`, `\w`, `\s` and word boundaries (`\b` and `\B`) use ASCII
//!   definitions. Use Unicode properties such as `\p{L}` for letters.
//! - To match literal text, enclose it in `\Q...\E`. For text supplied at
//!   runtime, use [`escape`] before inserting it into a pattern.
//! - Counted repetitions such as `a{2,5}` allow counts up to 1,000. The
//!   product of nested counts must also fit within this limit.
//! - Capture names consist of ASCII letters, digits and underscores.
//!
//! Look-around and backreferences in patterns are unsupported. The `\C`
//! escape is available only in [Latin-1 mode](bytes::RegexBuilder::latin1).
//! If you are moving from RE2's C++ or Python library, see the
//! [compatibility guide](https://github.com/curioswitch/ru-re2/blob/main/DIFFERENCES.md).
//!
//! # Replacing matches
//!
//! In a replacement, `\0` inserts the whole match and `\1` through `\9`
//! insert capture groups. Use `\\` for a backslash. Dollar signs are literal.
//!
//! ```
//! use ru_re2::Regex;
//!
//! let re = Regex::new(r"(\d{4})-(\d{2})-(\d{2})")?;
//! assert_eq!(re.replace("2026-03-14", r"\3/\2/\1"), "14/03/2026");
//! # Ok::<(), ru_re2::Error>(())
//! ```
//!
//! # Matching several patterns
//!
//! A [`RegexSet`] checks several patterns in one pass.
//!
//! ```
//! use ru_re2::RegexSet;
//!
//! let set = RegexSet::new([r"^src/", r"^tests/", r"\.rs$"])?;
//! let indices: Vec<_> = set.matches("src/lib.rs").into_iter().collect();
//! assert_eq!(indices, [0, 2]);
//! # Ok::<(), ru_re2::Error>(())
//! ```
//!
//! # `no_std`
//!
//! Disable the default `std` feature to use the full API with `alloc`.
//!
//! ```toml
//! [dependencies]
//! ru-re2 = { version = "0.1", default-features = false }
//! ```

// The C++ binding handles the raw buffer cast in `ru-re2-cpp`.
// All code in this crate, including `ffi`, stays safe.
#![forbid(unsafe_code)]
// Tests use the std prelude.
#![cfg_attr(not(test), no_std)]

extern crate alloc;
#[cfg(all(feature = "std", not(test)))]
extern crate std;

pub mod bytes;
mod compile;
mod error;
#[cfg(feature = "__ru_re2_internal_ffi__")]
mod ffi;
pub mod longest;
mod matcher;
mod options;
mod re2;
mod rewrite;
mod step;

use alloc::borrow::Cow;
use alloc::string::String;

use regex::{
    CaptureMatches as InnerCaptureMatches, CaptureNames as InnerCaptureNames,
    Captures as InnerCaptures, Regex as InnerRegex, RegexBuilder as InnerBuilder,
    RegexSet as InnerRegexSet, RegexSetBuilder as InnerSetBuilder,
};

const UTF8: bool = true;

mod newtype;
mod replace;
mod replacer;
mod set;

pub use crate::newtype::{CaptureNames, Regex, RegexBuilder};
pub use crate::replace::{CaptureMatches, Captures};
pub use crate::replacer::{Replacer, ReplacerRef};
pub use crate::set::{RegexSet, RegexSetBuilder};
pub use regex::{
    CaptureLocations, Error, Match, Matches, NoExpand, SetMatches, SetMatchesIntoIter,
    SetMatchesIter, Split, SplitN, SubCaptureMatches,
};
// `regex`'s alias of `CaptureLocations`, hidden for backward compatibility.
#[doc(hidden)]
pub use regex::Locations;

type Text = str;
type Buffer = String;

fn find_iter<'r, 'h>(regex: &'r Regex, haystack: &'h str) -> Matches<'r, 'h> {
    regex.as_ref().find_iter(haystack)
}

fn split<'r, 'h>(regex: &'r Regex, haystack: &'h str) -> Split<'r, 'h> {
    regex.as_ref().split(haystack)
}

fn splitn<'r, 'h>(regex: &'r Regex, haystack: &'h str, limit: usize) -> SplitN<'r, 'h> {
    regex.as_ref().splitn(haystack, limit)
}

// Translation changes only ASCII syntax in a valid UTF-8 template.
fn text(bytes: &[u8]) -> &str {
    core::str::from_utf8(bytes).expect("UTF-8 replacement")
}

fn append(dst: &mut String, text: &str) {
    dst.push_str(text);
}

fn literal(bytes: Cow<'_, [u8]>) -> Cow<'_, str> {
    match bytes {
        Cow::Borrowed(bytes) => Cow::Borrowed(text(bytes)),
        Cow::Owned(bytes) => Cow::Owned(String::from_utf8(bytes).expect("UTF-8 replacement")),
    }
}

/// Escapes `pattern` so it matches literally in an RE2 pattern.
///
/// Use this when only part of a pattern is literal. For a fully literal
/// pattern, use [`RegexBuilder::literal`].
///
/// ```
/// use ru_re2::{Regex, escape};
///
/// let key = "a.b";
/// let re = Regex::new(&format!(r"^{}=\d+$", escape(key)))?;
/// assert!(re.is_match("a.b=42"));
/// assert!(!re.is_match("axb=42"));
/// # Ok::<(), ru_re2::Error>(())
/// ```
///
/// NUL becomes `\x00`. Other ASCII characters get a leading backslash
/// unless they are letters, digits or `_`. Non-ASCII characters are unchanged.
#[must_use]
pub fn escape(pattern: &str) -> String {
    let mut quoted = String::with_capacity(pattern.len() * 2);
    for c in pattern.chars() {
        if c == '\0' {
            quoted.push_str(r"\x00");
            continue;
        }
        if c.is_ascii() && !c.is_ascii_alphanumeric() && c != '_' {
            quoted.push('\\');
        }
        quoted.push(c);
    }
    quoted
}

/// Compiles a string literal on first use and returns a `&'static Regex`.
///
/// Each invocation caches its own result. With `std`, the pattern compiles
/// once. Without `std`, concurrent calls may compile it more than once, but
/// only one result is stored.
///
/// ```
/// use ru_re2::regex;
///
/// fn is_ticket(id: &str) -> bool {
///     regex!(r"^[A-Z]+-\d+$").is_match(id)
/// }
///
/// assert!(is_ticket("BUG-42"));
/// assert!(!is_ticket("42"));
/// ```
///
/// # Panics
///
/// Panics on first use and on every subsequent use if compilation fails.
/// Use [`Regex::new`] to handle errors at runtime.
#[macro_export]
macro_rules! regex {
    ($re:literal) => {{
        static REGEX: $crate::__private::Lazy<$crate::Regex> = $crate::__private::Lazy::new(|| {
            $crate::Regex::new($re).expect("invalid regex pattern")
        });
        let re: &$crate::Regex = &REGEX;
        re
    }};
}

/// Support for the `regex!` macros. Not part of the public API.
#[doc(hidden)]
pub mod __private {
    #[cfg(not(feature = "std"))]
    pub use regex_automata::util::lazy::Lazy;
    #[cfg(feature = "std")]
    pub use std::sync::LazyLock as Lazy;
}

/// Internal Rust interface for ru-re2's bindings, tests and fuzz targets.
/// It can change without a semver bump.
#[cfg(feature = "__ru_re2_internal_ffi__")]
#[doc(hidden)]
pub mod __re2 {
    pub use crate::ffi::*;
}
