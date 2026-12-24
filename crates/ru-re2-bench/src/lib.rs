// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! RE2 and the C++ binding of ru-re2 behind one interface, for
//! `benches/cpp.rs`. Both run the C++ in `shim/bench.inc`.

#![cfg(feature = "re2")]

use std::ffi::{c_char, c_int, c_void};
use std::ptr::NonNull;

// Link RE2 and the C ABI that the C++ binding calls.
use re2_oracle as _;
use ru_re2_cpp as _;

/// The table of functions that `shim/bench.inc` exports.
#[repr(C)]
pub struct Library {
    compile: unsafe extern "C" fn(*const c_char, usize) -> *mut c_void,
    free: unsafe extern "C" fn(*mut c_void),
    find: unsafe extern "C" fn(*const c_void, *const c_char, usize, c_int) -> usize,
    full_match: unsafe extern "C" fn(*const c_void, *const c_char, usize) -> bool,
    find_all: unsafe extern "C" fn(*const c_void, *const c_char, usize, c_int) -> usize,
    replace_all: unsafe extern "C" fn(*const c_void, *const c_char, usize) -> usize,
    quote_meta: unsafe extern "C" fn(*const c_char, usize) -> usize,
    set_compile: unsafe extern "C" fn(*const *const c_char, *const usize, usize) -> *mut c_void,
    set_free: unsafe extern "C" fn(*mut c_void),
    set_match: unsafe extern "C" fn(*const c_void, *const c_char, usize) -> usize,
}

unsafe extern "C" {
    safe static ru_re2_bench_re2: Library;
    safe static ru_re2_bench_ru_re2: Library;
}

/// Each library with its name.
#[must_use]
pub fn libraries() -> [(&'static str, &'static Library); 2] {
    [("ru-re2", &ru_re2_bench_ru_re2), ("re2", &ru_re2_bench_re2)]
}

/// `kMaxSubmatch` in `shim/bench.inc`.
const MAX_SUBMATCH: usize = 32;

fn submatch_count(n: usize) -> c_int {
    assert!(n <= MAX_SUBMATCH, "{n} submatches");
    c_int::try_from(n).expect("a C int")
}

impl Library {
    /// Compiles `pattern`.
    ///
    /// # Panics
    ///
    /// Panics if `pattern` is invalid.
    #[must_use]
    pub fn compile(&'static self, pattern: &str) -> Regex {
        // SAFETY: the pattern is valid for its length.
        let raw = unsafe { (self.compile)(pattern.as_ptr().cast(), pattern.len()) };
        Regex {
            library: self,
            raw: NonNull::new(raw).unwrap_or_else(|| panic!("invalid pattern {pattern:?}")),
        }
    }

    /// Returns the length of `RE2::QuoteMeta(text)`.
    #[must_use]
    pub fn quote_meta(&self, text: &str) -> usize {
        // SAFETY: the text is valid for its length.
        unsafe { (self.quote_meta)(text.as_ptr().cast(), text.len()) }
    }

    /// Compiles an unanchored `RE2::Set` of `patterns`.
    ///
    /// # Panics
    ///
    /// Panics if a pattern is invalid.
    #[must_use]
    pub fn compile_set(&'static self, patterns: &[&str]) -> Set {
        let (pointers, lens): (Vec<_>, Vec<_>) = patterns
            .iter()
            .map(|pattern| (pattern.as_ptr().cast(), pattern.len()))
            .unzip();
        // SAFETY: both arrays have an element for each pattern, and each
        // pattern is valid for its length.
        let raw = unsafe { (self.set_compile)(pointers.as_ptr(), lens.as_ptr(), patterns.len()) };
        Set {
            library: self,
            raw: NonNull::new(raw).unwrap_or_else(|| panic!("invalid set {patterns:?}")),
        }
    }
}

/// A compiled `RE2`.
pub struct Regex {
    library: &'static Library,
    raw: NonNull<c_void>,
}

// SAFETY: both libraries support concurrent matching with a const RE2.
unsafe impl Sync for Regex {}

impl Regex {
    /// Calls `RE2::Match` for `submatches` submatches, where 0 only tests for
    /// a match. Returns the length of the last one, or `None` if the pattern
    /// does not match.
    #[must_use]
    pub fn find(&self, text: &[u8], submatches: usize) -> Option<usize> {
        let n = submatch_count(submatches);
        // SAFETY: the regex is live, the text is valid for its length and the
        // shim has room for `n` submatches.
        let len =
            unsafe { (self.library.find)(self.raw.as_ptr(), text.as_ptr().cast(), text.len(), n) };
        (len != usize::MAX).then_some(len)
    }

    /// Calls `RE2::FullMatch`.
    #[must_use]
    pub fn full_match(&self, text: &[u8]) -> bool {
        // SAFETY: the regex is live and the text is valid for its length.
        unsafe { (self.library.full_match)(self.raw.as_ptr(), text.as_ptr().cast(), text.len()) }
    }

    /// Counts the matches in `text`, finding `submatches` submatches of each.
    ///
    /// # Panics
    ///
    /// Panics if `submatches` is 0, since each search starts at the end of the
    /// last match.
    #[must_use]
    pub fn find_all(&self, text: &[u8], submatches: usize) -> usize {
        assert!(submatches > 0, "find_all needs the whole match");
        let n = submatch_count(submatches);
        // SAFETY: as in `find`.
        unsafe { (self.library.find_all)(self.raw.as_ptr(), text.as_ptr().cast(), text.len(), n) }
    }

    /// Deletes every match with `RE2::GlobalReplace` and returns the length of
    /// the result.
    #[must_use]
    pub fn replace_all(&self, text: &[u8]) -> usize {
        // SAFETY: as in `full_match`.
        unsafe { (self.library.replace_all)(self.raw.as_ptr(), text.as_ptr().cast(), text.len()) }
    }
}

impl Drop for Regex {
    fn drop(&mut self) {
        // SAFETY: the regex came from `compile` and is freed once.
        unsafe { (self.library.free)(self.raw.as_ptr()) };
    }
}

/// A compiled `RE2::Set`.
pub struct Set {
    library: &'static Library,
    raw: NonNull<c_void>,
}

impl Set {
    /// Returns the number of patterns that match `text`.
    #[must_use]
    pub fn matches(&self, text: &[u8]) -> usize {
        // SAFETY: the set is live and the text is valid for its length.
        unsafe { (self.library.set_match)(self.raw.as_ptr(), text.as_ptr().cast(), text.len()) }
    }
}

impl Drop for Set {
    fn drop(&mut self) {
        // SAFETY: the set came from `set_compile` and is freed once.
        unsafe { (self.library.set_free)(self.raw.as_ptr()) };
    }
}
