// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! Run the pinned RE2 release to check fuzz results.
//!
//! Enable `sources` to download the RE2 source tree and expose its path as
//! `RE2_SOURCE_DIR`. Enable `re2` to also build the Rust bindings and link RE2.
//! By default the build script compiles pinned releases of RE2 and Abseil.
//! Set `RU_RE2_ORACLE_SYSTEM=1` to link RE2 through `pkg-config` instead.
//! The crate exports nothing when both features are disabled.

/// Directory containing the extracted RE2 sources.
#[cfg(feature = "sources")]
pub const RE2_SOURCE_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/third_party/re2");

#[cfg(feature = "re2")]
mod ffi;
#[cfg(feature = "re2")]
mod options;
#[cfg(feature = "re2")]
mod regex;
#[cfg(feature = "re2")]
mod rewrite;
#[cfg(feature = "re2")]
mod set;

#[cfg(feature = "re2")]
pub use options::{Anchor, Options};
#[cfg(feature = "re2")]
pub use regex::{Error, Regex};
#[cfg(feature = "re2")]
pub use set::{Set, SetMatchError};
