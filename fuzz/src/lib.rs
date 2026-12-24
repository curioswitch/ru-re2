// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! Shared input decoding and reference checks for the fuzz targets.
//!
//! [`input`] defines the seed format. The `libfuzzer` feature enables the
//! native targets, which compare the Rust API, the C ABI and the C++ wrapper
//! with RE2. The `python` feature enables a separate target for google-re2.
//!
//! For native searches, `unicode` selects the reference pattern before the
//! comparison. When results differ, `compare` checks Go's `regexp` and the
//! specific rules in `differences`. Replacement tests also reconstruct the
//! output from the reported captures.

pub mod input;

/// The spans of a match, with group 0 first. A group that did not take part
/// in the match is `None`.
pub use ru_re2_test::Spans;

#[cfg(feature = "libfuzzer")]
pub mod api;
#[cfg(feature = "libfuzzer")]
pub mod capi;
#[cfg(feature = "libfuzzer")]
pub mod compare;
#[cfg(feature = "libfuzzer")]
pub mod cpp;
#[cfg(any(feature = "libfuzzer", feature = "python"))]
pub mod differences;
#[cfg(feature = "libfuzzer")]
pub mod go;
#[cfg(feature = "libfuzzer")]
pub mod oracle;
#[cfg(feature = "libfuzzer")]
pub mod replace;
#[cfg(feature = "libfuzzer")]
pub mod unicode;

#[cfg(feature = "libfuzzer")]
pub use api::{Api, BytesApi};
#[cfg(feature = "libfuzzer")]
pub use go::Go;
#[cfg(feature = "libfuzzer")]
pub use oracle::{Compiled, Context, compile};
