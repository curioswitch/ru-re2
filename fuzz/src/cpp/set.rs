// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! Call the C++ wrapper's `RE2::Set`.

use std::ffi::{c_char, c_void};
use std::ptr;

use ru_re2_cpp::Options as CapiOptions;

use super::{Sink, sink};
use crate::capi::options;
use crate::input::{Anchor, MAX_PATTERNS, Options};

unsafe extern "C" {
    fn ru_re2_fuzz_set_new(options: *const CapiOptions, anchor: i32) -> *mut c_void;
    fn ru_re2_fuzz_set_free(set: *mut c_void);
    fn ru_re2_fuzz_set_add(
        set: *mut c_void,
        pattern: *const c_char,
        len: usize,
        sink: Sink,
        out: *mut c_void,
    ) -> i32;
    fn ru_re2_fuzz_set_compile(set: *mut c_void) -> bool;
    fn ru_re2_fuzz_set_match(
        set: *const c_void,
        text: *const c_char,
        len: usize,
        matches: *mut i32,
        capacity: usize,
        count: *mut usize,
        kind: *mut i32,
    ) -> bool;
}

/// A set from the C++ wrapper.
pub struct Set(*mut c_void);

impl Drop for Set {
    fn drop(&mut self) {
        // SAFETY: `self.0` is a set from `ru_re2_fuzz_set_new`, and nothing
        // else frees it.
        unsafe { ru_re2_fuzz_set_free(self.0) };
    }
}

impl Set {
    #[must_use]
    pub fn new(options: &Options, anchor: Anchor) -> Self {
        let options = self::options(*options);
        // SAFETY: `options` is a valid options struct.
        Self(unsafe { ru_re2_fuzz_set_new(&raw const options, anchor as i32) })
    }

    /// Calls `Add` with the original pattern bytes.
    ///
    /// # Errors
    ///
    /// Returns the error that `Add` writes.
    pub fn add(&mut self, bytes: &[u8]) -> Result<usize, String> {
        let mut out = Vec::new();
        // SAFETY: `self.0` is a live set, the pattern is valid, and `sink`
        // appends to `out`.
        let index = unsafe {
            let out_ptr = (&raw mut out).cast();
            ru_re2_fuzz_set_add(self.0, bytes.as_ptr().cast(), bytes.len(), sink, out_ptr)
        };
        usize::try_from(index).map_err(|_| String::from_utf8_lossy(&out).into_owned())
    }

    /// Calls `Compile`. Call it once, before [`matches`](Self::matches).
    pub fn compile(&mut self) -> bool {
        // SAFETY: `self.0` is a live set.
        unsafe { ru_re2_fuzz_set_compile(self.0) }
    }

    /// Returns the `ErrorKind` and the indexes that `Match` gives, in its
    /// order.
    ///
    /// # Panics
    ///
    /// Panics if the result of `Match` differs from whether there are
    /// indexes, with or without a vector.
    #[must_use]
    pub fn matches(&self, text: &[u8]) -> (i32, Vec<usize>) {
        let mut indexes = [-1; MAX_PATTERNS];
        let search = |buffer: *mut i32| {
            let (mut count, mut kind) = (0, -1);
            // SAFETY: `self.0` is a live set, the text is valid, and `buffer`
            // is null or has room for `MAX_PATTERNS` indexes.
            let matched = unsafe {
                let (text, len) = (text.as_ptr().cast(), text.len());
                let (count, kind) = (&raw mut count, &raw mut kind);
                ru_re2_fuzz_set_match(self.0, text, len, buffer, MAX_PATTERNS, count, kind)
            };
            (matched, kind, count)
        };
        let (matched, kind, count) = search(indexes.as_mut_ptr());
        let any = search(ptr::null_mut());
        assert_eq!(any, (matched, kind, 0), "Set::Match without a vector");
        assert_eq!(matched, count > 0, "Set::Match with a vector");
        let index = |&index: &i32| usize::try_from(index).expect("an index");
        (kind, indexes[..count].iter().map(index).collect())
    }
}
