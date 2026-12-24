// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! Search arbitrary byte slices for the longest match at the leftmost
//! position. See [`crate::longest`] for how it differs from
//! [`crate::bytes::Regex`].
//!
//! ```
//! use ru_re2::bytes::RegexBuilder;
//!
//! let re = RegexBuilder::new("é|éa").latin1(true).build_longest()?;
//! assert_eq!(re.find(b"\xE9a").unwrap().as_bytes(), b"\xE9a");
//! # Ok::<(), ru_re2::Error>(())
//! ```

use alloc::borrow::Cow;
use alloc::vec::Vec;
use core::fmt::Debug;

use regex_automata::util::captures::Captures as Groups;
use regex_automata::util::escape::DebugHaystack;

use super::{Buffer, NoExpand, RegexBuilder, Text, UTF8, append, literal, text};

#[allow(clippy::duplicate_mod)] // Compile the same implementation for byte slices.
#[path = "../longest/captures.rs"]
mod captures;
#[allow(clippy::duplicate_mod)]
#[path = "../longest/regex.rs"]
mod regex;
#[allow(clippy::duplicate_mod)]
#[path = "../replacer.rs"]
mod replacer;
#[allow(clippy::duplicate_mod)] // Compile the iterators for this module's `Matches`.
#[path = "../split.rs"]
mod split;

pub use self::captures::{CaptureLocations, CaptureMatches, Captures, Match, Matches};
pub use self::regex::Regex;
pub use self::replacer::{Replacer, ReplacerRef};
pub use self::split::{Split, SplitN};

const DEBUG_FIELD: &str = "bytes";

fn debug(bytes: &[u8]) -> impl Debug + '_ {
    DebugHaystack(bytes)
}

fn interpolate(groups: &Groups, haystack: &[u8], template: &[u8], dst: &mut Vec<u8>) {
    groups.interpolate_bytes_into(haystack, template, dst);
}

fn extract<'h, const N: usize>(groups: &Groups, haystack: &'h [u8]) -> (&'h [u8], [&'h [u8]; N]) {
    groups.extract_bytes(haystack)
}

impl<'h> Match<'h> {
    /// Returns the matched bytes.
    #[must_use]
    pub fn as_bytes(&self) -> &'h [u8] {
        self.text()
    }
}

impl<const N: usize> Replacer for &[u8; N] {
    crate::rewrite::template_methods!();
}

impl<const N: usize> Replacer for [u8; N] {
    crate::rewrite::template_methods!();
}
