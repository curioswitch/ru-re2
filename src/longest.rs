// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! Search strings for the longest match at the leftmost position.
//!
//! [`crate::Regex`] prefers earlier alternatives and respects lazy
//! operators. [`Regex`] in this module ignores both preferences. From the
//! first position where the pattern matches, it takes the longest match. RE2
//! calls this option `longest_match`, and POSIX tools match the same way.
//!
//! ```
//! use ru_re2::{Regex, longest};
//!
//! let pattern = "a|ab|a+?";
//! assert_eq!(Regex::new(pattern)?.find("aaab").unwrap().as_str(), "a");
//! assert_eq!(longest::Regex::new(pattern)?.find("aaab").unwrap().as_str(), "aaa");
//! # Ok::<(), ru_re2::Error>(())
//! ```
//!
//! To set options, use [`RegexBuilder::build_longest`]. For POSIX egrep
//! syntax, also set [`posix_syntax`](crate::RegexBuilder::posix_syntax).
//!
//! ```
//! use ru_re2::RegexBuilder;
//!
//! let re = RegexBuilder::new("(sam|samwise)")
//!     .posix_syntax(true)
//!     .case_insensitive(true)
//!     .build_longest()?;
//! assert_eq!(re.replace_all("Samwise and Sam", r"<\1>"), "<Samwise> and <Sam>");
//! # Ok::<(), ru_re2::Error>(())
//! ```
//!
//! The types here are separate from the ones at the crate root, because the
//! `regex` crate has no leftmost-longest search. A search usually runs twice,
//! first to find the start of the match and then to find its end.
//!
//! [`RegexSet`](crate::RegexSet) has no counterpart here. It reports only which
//! patterns match, and that is the same for both kinds of match.
//!
//! [`RegexBuilder::build_longest`]: crate::RegexBuilder::build_longest

use alloc::string::String;
use core::fmt::Debug;

use regex_automata::util::captures::Captures as Groups;

use super::{Buffer, NoExpand, RegexBuilder, Text, UTF8, append, literal, text};

mod captures;
mod regex;
#[allow(clippy::duplicate_mod)] // Compile the trait for this module's `Captures`.
#[path = "replacer.rs"]
mod replacer;
#[allow(clippy::duplicate_mod)] // Compile the iterators for this module's `Matches`.
#[path = "split.rs"]
mod split;

pub use self::captures::{CaptureLocations, CaptureMatches, Captures, Match, Matches};
pub use self::regex::Regex;
pub use self::replacer::{Replacer, ReplacerRef};
pub use self::split::{Split, SplitN};

const DEBUG_FIELD: &str = "string";

fn debug(text: &str) -> impl Debug + '_ {
    text
}

fn interpolate(groups: &Groups, haystack: &str, template: &str, dst: &mut String) {
    groups.interpolate_string_into(haystack, template, dst);
}

fn extract<'h, const N: usize>(groups: &Groups, haystack: &'h str) -> (&'h str, [&'h str; N]) {
    groups.extract(haystack)
}

impl<'h> Match<'h> {
    /// Returns the matched text.
    #[must_use]
    pub fn as_str(&self) -> &'h str {
        self.text()
    }
}
