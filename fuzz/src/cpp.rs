// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! Call the C++ interface through `shim/cpp.cc`. The build script links
//! the `ru_re2` wrappers to the same Rust implementation used by the
//! direct C ABI tests.

use std::ffi::{c_char, c_void};
use std::ops::Range;
use std::slice;

use ru_re2_cpp::Options as CapiOptions;

use crate::api::Spans;
use crate::capi::{options, spans};
use crate::input::{Anchor, Options};

mod set;
pub use set::Set;

/// Callback that appends output to a `Vec<u8>`.
type Sink = extern "C" fn(out: *mut c_void, data: *const c_char, len: usize);

unsafe extern "C" {
    fn ru_re2_fuzz_new(
        pattern: *const c_char,
        len: usize,
        options: *const CapiOptions,
    ) -> *mut c_void;
    fn ru_re2_fuzz_free(re: *mut c_void);
    fn ru_re2_fuzz_match(
        re: *const c_void,
        text: *const c_char,
        len: usize,
        startpos: usize,
        endpos: usize,
        anchor: i32,
        n: i32,
        slots: *mut usize,
    ) -> bool;
    fn ru_re2_fuzz_groups(re: *const c_void) -> i32;
    fn ru_re2_fuzz_consume(
        re: *const c_void,
        find: bool,
        text: *const c_char,
        len: usize,
        consumed: *mut usize,
        slots: *mut usize,
    ) -> bool;
    fn ru_re2_fuzz_rewrite(
        re: *const c_void,
        which: i32,
        text: *const c_char,
        len: usize,
        rewrite: *const c_char,
        rewrite_len: usize,
        sink: Sink,
        out: *mut c_void,
    ) -> i32;
    fn ru_re2_fuzz_check_rewrite(
        re: *const c_void,
        rewrite: *const c_char,
        len: usize,
        sink: Sink,
        out: *mut c_void,
    ) -> bool;
}

extern "C" fn sink(out: *mut c_void, data: *const c_char, len: usize) {
    // SAFETY: `out` is the `Vec` that the caller of the shim passes. `data` is
    // a `std::string`'s data from the shim. It is never null and has `len`
    // bytes.
    unsafe { (*out.cast::<Vec<u8>>()).extend_from_slice(slice::from_raw_parts(data.cast(), len)) };
}

/// A regex from the C++ wrapper.
pub struct Cpp(*mut c_void);

impl Drop for Cpp {
    fn drop(&mut self) {
        // SAFETY: `self.0` is a regex from `ru_re2_fuzz_new`, and nothing else
        // frees it.
        unsafe { ru_re2_fuzz_free(self.0) };
    }
}

impl Cpp {
    /// Compiles the bytes that RE2 reads as `pattern` under `options`. The
    /// C ABI compiles them.
    #[must_use]
    pub fn new(pattern: &str, options: &Options) -> Self {
        let (bytes, options) = (options.re2_pattern(pattern), self::options(*options));
        // SAFETY: the pattern pointer and length, and the options, are valid.
        Self(unsafe { ru_re2_fuzz_new(bytes.as_ptr().cast(), bytes.len(), &raw const options) })
    }

    /// Calls `Match` with `submatches` submatches. Returns their spans on a
    /// match.
    ///
    /// # Panics
    ///
    /// Panics if `submatches` does not fit in a C int.
    #[must_use]
    pub fn search(
        &self,
        text: &[u8],
        range: Range<usize>,
        anchor: Anchor,
        submatches: usize,
    ) -> Option<Spans> {
        let mut slots = vec![0; 2 * submatches];
        let n = i32::try_from(submatches).expect("a C int");
        // SAFETY: `self.0` is a live regex, and the text and the `2 * n`
        // slots are valid for the lengths passed.
        let matched = unsafe {
            ru_re2_fuzz_match(
                self.0,
                text.as_ptr().cast(),
                text.len(),
                range.start,
                range.end,
                anchor as i32,
                n,
                slots.as_mut_ptr(),
            )
        };
        matched.then(|| spans(&slots))
    }

    /// Returns the number of groups whose spans [`consume`](Self::consume)
    /// reports. This is RE2's `NumberOfCapturingGroups`, or 0 for a pattern
    /// that did not compile.
    #[must_use]
    pub fn groups(&self) -> usize {
        // SAFETY: `self.0` is a live regex.
        let groups = unsafe { ru_re2_fuzz_groups(self.0) };
        usize::try_from(groups).unwrap_or(0)
    }

    /// Calls `FindAndConsume` (if `find` is true) or `Consume` on `text`,
    /// with a `StringPiece` for each of the regex's groups. Returns the
    /// number of bytes consumed and the groups' spans, starting at group 1.
    #[must_use]
    pub fn consume(&self, text: &[u8], find: bool) -> Option<(usize, Spans)> {
        let (mut slots, mut consumed) = (vec![0; 2 * self.groups()], 0);
        // SAFETY: `self.0` is a live regex, and the text is valid. `slots`
        // has a slot for each end of each group that the shim writes, and
        // `groups` counts those groups.
        let found = unsafe {
            let text_ptr = text.as_ptr().cast();
            let slots_ptr = slots.as_mut_ptr();
            ru_re2_fuzz_consume(
                self.0,
                find,
                text_ptr,
                text.len(),
                &raw mut consumed,
                slots_ptr,
            )
        };
        found.then(|| (consumed, spans(&slots)))
    }

    /// Calls `Replace` (`which` = 0), `GlobalReplace` (1) or `Extract` (2)
    /// with `rewrite` on `text`. Returns what the call returns and the
    /// resulting text.
    fn rewrite(&self, which: i32, text: &[u8], rewrite: &[u8]) -> (i32, Vec<u8>) {
        let mut out = Vec::new();
        // SAFETY: `self.0` is a live regex, the text and rewrite are valid,
        // and `sink` appends to the `Vec` that `out_ptr` points to.
        let count = unsafe {
            let (text_ptr, rewrite_ptr) = (text.as_ptr().cast(), rewrite.as_ptr().cast());
            let out_ptr = (&raw mut out).cast();
            ru_re2_fuzz_rewrite(
                self.0,
                which,
                text_ptr,
                text.len(),
                rewrite_ptr,
                rewrite.len(),
                sink,
                out_ptr,
            )
        };
        (count, out)
    }

    /// Calls `CheckRewriteString`.
    ///
    /// # Errors
    ///
    /// Returns its error.
    pub fn check_rewrite_string(&self, rewrite: &[u8]) -> Result<(), String> {
        let mut out = Vec::new();
        // SAFETY: `self.0` is a live regex, the rewrite is valid, and `sink`
        // appends to `out`.
        let valid = unsafe {
            let rewrite_ptr = rewrite.as_ptr().cast();
            let out_ptr = (&raw mut out).cast();
            ru_re2_fuzz_check_rewrite(self.0, rewrite_ptr, rewrite.len(), sink, out_ptr)
        };
        let error = || String::from_utf8_lossy(&out).into_owned();
        if valid { Ok(()) } else { Err(error()) }
    }

    /// Returns the output of `Replace`, or `None` if nothing was replaced.
    ///
    /// # Panics
    ///
    /// Panics if `Replace` returns false but changes the text.
    #[must_use]
    pub fn replace(&self, text: &[u8], rewrite: &[u8]) -> Option<Vec<u8>> {
        let (replaced, out) = self.rewrite(0, text, rewrite);
        assert!(replaced != 0 || out == text, "Replace changed the text");
        (replaced != 0).then_some(out)
    }

    /// Returns the output and the count of `GlobalReplace`.
    ///
    /// # Panics
    ///
    /// Never panics, because the count is not negative.
    #[must_use]
    pub fn global_replace(&self, text: &[u8], rewrite: &[u8]) -> (Vec<u8>, usize) {
        let (count, out) = self.rewrite(1, text, rewrite);
        (out, usize::try_from(count).expect("a count"))
    }

    /// Returns the result of `Extract` and its output, which starts as `text`.
    #[must_use]
    pub fn extract(&self, text: &[u8], rewrite: &[u8]) -> (bool, Vec<u8>) {
        let (extracted, out) = self.rewrite(2, text, rewrite);
        (extracted != 0, out)
    }
}

#[cfg(test)]
mod tests {
    use super::Cpp;
    use crate::input::Options;

    /// `consume` sizes its slots from the regex, so a caller cannot pass fewer
    /// slots than the shim writes.
    #[test]
    fn consume_reports_every_group() {
        let options = Options::default();
        let cpp = Cpp::new("(a)(b)?(c)", &options);
        assert_eq!(cpp.groups(), 3);
        let groups = vec![Some(0..1), None, Some(1..2)];
        assert_eq!(cpp.consume(b"acx", false), Some((2, groups)));
        let groups = vec![Some(2..3), None, Some(3..4)];
        assert_eq!(cpp.consume(b"xxacx", true), Some((4, groups)));
        assert_eq!(cpp.consume(b"xac", false), None);
        // A pattern that did not compile has no groups and matches nothing.
        let failed = Cpp::new("(a", &options);
        assert_eq!(failed.groups(), 0);
        assert_eq!(failed.consume(b"a", true), None);
    }
}
