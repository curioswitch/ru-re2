// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

// Includes work from:
//
// Copyright (c) 2014 The Rust Project Developers
// Licensed under the MIT license that can be found in the NOTICE.txt file.

//! Search arbitrary byte slices with RE2 patterns.
//!
//! [`Regex`] and [`RegexSet`] in this module accept `&[u8]` input, even if it
//! contains invalid UTF-8. Patterns are still `&str`. By default, `.` matches one
//! UTF-8 character except a newline, and a search can skip invalid bytes
//! to find a match later in the input.
//!
//! ```
//! use ru_re2::bytes::Regex;
//!
//! let re = Regex::new(r"id=(\d+)")?;
//! let caps = re.captures(b"\xFFid=42\xFE").unwrap();
//! assert_eq!(&caps[1], b"42");
//! # Ok::<(), ru_re2::Error>(())
//! ```
//!
//! Offsets count bytes. An empty match can occur between the bytes of a
//! UTF-8 character, such as a match of `\B`. After an empty match, iterators
//! advance one character, or one byte where the input is not valid UTF-8.
//!
//! # Matching individual bytes
//!
//! Enable [`RegexBuilder::latin1`] or [`RegexSetBuilder::latin1`] to treat
//! each byte as a character. In this mode, `\C` matches any byte, including
//! a newline. The default UTF-8 mode rejects `\C`.
//!
//! ```
//! use ru_re2::bytes::RegexBuilder;
//!
//! let re = RegexBuilder::new(r"é\C").latin1(true).build()?;
//! let m = re.find(b"\xE9\xFF").unwrap();
//! assert_eq!(m.as_bytes(), b"\xE9\xFF");
//! # Ok::<(), ru_re2::Error>(())
//! ```

use alloc::borrow::Cow;
use alloc::vec::Vec;

use regex::bytes::{
    CaptureMatches as InnerCaptureMatches, CaptureNames as InnerCaptureNames,
    Captures as InnerCaptures, Regex as InnerRegex, RegexBuilder as InnerBuilder,
    RegexSet as InnerRegexSet, RegexSetBuilder as InnerSetBuilder,
};

pub mod longest;
mod matches;

const UTF8: bool = false;

#[allow(clippy::duplicate_mod)] // Compile the same implementation for byte slices.
#[path = "newtype.rs"]
mod newtype;
#[allow(clippy::duplicate_mod)]
#[path = "replace.rs"]
mod replace;
#[allow(clippy::duplicate_mod)]
#[path = "replacer.rs"]
mod replacer;
#[allow(clippy::duplicate_mod)] // Compile the same implementation for byte slices.
#[path = "set.rs"]
mod set;
#[allow(clippy::duplicate_mod)] // Compile the iterators for this module's `Matches`.
#[path = "split.rs"]
mod split;

pub use self::matches::Matches;
pub use self::newtype::{CaptureNames, Regex, RegexBuilder};
pub use self::replace::{CaptureMatches, Captures};
pub use self::replacer::{Replacer, ReplacerRef};
pub use self::set::{RegexSet, RegexSetBuilder};
pub use self::split::{Split, SplitN};
pub use regex::bytes::{
    CaptureLocations, Match, NoExpand, SetMatches, SetMatchesIntoIter, SetMatchesIter,
    SubCaptureMatches,
};
// `regex`'s alias of `CaptureLocations`, hidden for backward compatibility.
#[doc(hidden)]
pub use regex::bytes::Locations;

type Text = [u8];
type Buffer = Vec<u8>;

fn find_iter<'r, 'h>(regex: &'r Regex, haystack: &'h [u8]) -> Matches<'r, 'h> {
    Matches::new(regex, haystack)
}

fn split<'r, 'h>(regex: &'r Regex, haystack: &'h [u8]) -> Split<'r, 'h> {
    Split::new(regex.find_iter(haystack), haystack)
}

fn splitn<'r, 'h>(regex: &'r Regex, haystack: &'h [u8], limit: usize) -> SplitN<'r, 'h> {
    SplitN::new(regex.split(haystack), limit)
}

fn text(bytes: &[u8]) -> &[u8] {
    bytes
}

fn append(dst: &mut Vec<u8>, bytes: &[u8]) {
    dst.extend_from_slice(bytes);
}

fn literal(bytes: Cow<'_, [u8]>) -> Cow<'_, [u8]> {
    bytes
}

impl<const N: usize> Replacer for &[u8; N] {
    crate::rewrite::template_methods!();
}

impl<const N: usize> Replacer for [u8; N] {
    crate::rewrite::template_methods!();
}

macro_rules! latin1 {
    () => {
        /// Treats each input byte as a Latin-1 character. Off by default.
        ///
        /// Each character in the pattern represents the byte with the same
        /// numeric value. For example, `é` matches the single byte `0xE9`.
        /// A pattern containing a character above U+00FF fails to compile
        /// with `invalid UTF-8`.
        ///
        /// Unicode classes such as `\pL` include only code points up to
        /// U+00FF. Case folding applies only to ASCII. The escape `\C`
        /// matches any byte, including a newline.
        pub fn latin1(&mut self, yes: bool) -> &mut Self {
            self.options.re2.latin1 = yes;
            self
        }
    };
}

impl RegexBuilder {
    latin1!();
}

impl RegexSetBuilder {
    latin1!();
}

// `macro_export` puts the macro at the crate root. It is hidden there and
// shown here, as `regex` does.
#[doc(inline)]
pub use crate::__bytes_regex as regex;

/// Compiles a string literal on first use and returns a `&'static Regex`
/// for searching byte slices.
///
/// ```
/// use ru_re2::bytes::regex;
///
/// assert!(regex!(r"\d+").is_match(b"\xFF42"));
/// ```
///
/// # Panics
///
/// Panics if the pattern fails to compile.
#[doc(hidden)]
#[macro_export]
macro_rules! __bytes_regex {
    ($re:literal) => {{
        static REGEX: $crate::__private::Lazy<$crate::bytes::Regex> =
            $crate::__private::Lazy::new(|| {
                $crate::bytes::Regex::new($re).expect("invalid regex pattern")
            });
        let re: &$crate::bytes::Regex = &REGEX;
        re
    }};
}
