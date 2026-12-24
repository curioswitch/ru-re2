// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! Use Go's `regexp` package as a second reference for differential tests.
//!
//! Enable the `go` feature to build the wrapper in `go/` as a C archive
//! with Go 1.27. Without this feature the crate exports nothing.
//!
//! Compilation failures include the Go error and its RE2 equivalent.
//! A search returns `Ok(None)` when it finds no match and `Err(Abstain)`
//! when Go cannot represent the requested search.
//!
//! Go only starts matches at UTF-8 character boundaries. For example,
//! `\B` on `"bǆaa"` matches at byte offset 4 in Go. RE2 can also match
//! between the two bytes of `ǆ` at offset 2.

#[cfg(feature = "go")]
mod error;
#[cfg(feature = "go")]
mod ffi;
#[cfg(feature = "go")]
mod regex;
#[cfg(feature = "go")]
mod unicode;

#[cfg(feature = "go")]
pub use error::{GoErrorCode, Rejection};
#[cfg(feature = "go")]
pub use regex::{Abstain, Anchor, Options, Regex, Spans, version};
#[cfg(feature = "go")]
pub use unicode::fold_orbit;
