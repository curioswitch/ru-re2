// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

use std::ffi::c_int;
use std::ptr;
use std::slice;

use crate::ffi;
use crate::options::{Anchor, Options};

/// A set of patterns compiled and searched together by RE2.
///
/// Adding patterns and compiling the set require exclusive access.
/// After compilation, threads can search the same set concurrently.
pub struct Set {
    raw: *mut ffi::Re2OracleSet,
    compiled: bool,
    compile_ok: bool,
}

/// The failure reported by `RE2::Set::Match`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SetMatchError {
    /// Compilation failed or has not run yet.
    NotCompiled,
    /// `kOutOfMemory`: the DFA ran out of memory.
    OutOfMemory,
    /// `kInconsistent`: RE2 matched but found no index.
    Inconsistent,
}

// SAFETY: a compiled RE2::Set is immutable for matching, which RE2 documents
// as thread-safe; mutation needs `&mut Set`.
unsafe impl Send for Set {}
// SAFETY: as above.
unsafe impl Sync for Set {}

impl Set {
    /// # Panics
    ///
    /// If the shim runs out of memory.
    #[must_use]
    pub fn new(options: &Options, anchor: Anchor) -> Self {
        let raw_options = options.to_raw();
        // SAFETY: `raw_options` is live for the call, which copies it.
        let raw = unsafe { ffi::re2_oracle_set_new(&raw const raw_options, anchor.to_raw()) };
        assert!(!raw.is_null(), "RE2 oracle: out of memory creating a set");
        Self {
            raw,
            compiled: false,
            compile_ok: false,
        }
    }

    /// Adds a pattern and returns its zero-based index.
    ///
    /// # Errors
    ///
    /// Returns an error message if RE2 rejects the pattern or the caller
    /// has already attempted to compile the set.
    pub fn add(&mut self, pattern: &[u8]) -> Result<usize, String> {
        if self.compiled {
            return Err("cannot add to a compiled set".to_owned());
        }
        let mut error: *mut std::ffi::c_char = ptr::null_mut();
        let mut error_len = 0usize;
        // SAFETY: `self.raw` is live and exclusively borrowed; the pattern
        // is valid for its length; the out-params are live.
        let index = unsafe {
            ffi::re2_oracle_set_add(
                self.raw,
                ffi::bytes_ptr(pattern),
                pattern.len(),
                &raw mut error,
                &raw mut error_len,
            )
        };
        if let Ok(index) = usize::try_from(index) {
            return Ok(index);
        }
        // SAFETY: a shim buffer of `error_len` bytes, or null.
        let message = unsafe { ffi::take_buffer(error, error_len) };
        Err(String::from_utf8_lossy(&message).into_owned())
    }

    /// Compiles the set. Returns false if RE2 fails to compile it, for
    /// example because it exceeds the memory budget. Compiling again returns
    /// the first result.
    pub fn compile(&mut self) -> bool {
        if !self.compiled {
            self.compiled = true;
            // SAFETY: `self.raw` is live and exclusively borrowed.
            self.compile_ok = unsafe { ffi::re2_oracle_set_compile(self.raw) } != 0;
        }
        self.compile_ok
    }

    /// Returns matching pattern indices in ascending order, or an empty
    /// vector if no pattern matches.
    ///
    /// # Errors
    ///
    /// Returns [`SetMatchError::NotCompiled`] if the set has no compiled
    /// matcher. Other variants correspond to RE2 search failures.
    ///
    /// # Panics
    ///
    /// Panics if the shim reports an internal error.
    pub fn try_matches(&self, text: &[u8]) -> Result<Vec<usize>, SetMatchError> {
        if !self.compile_ok {
            return Err(SetMatchError::NotCompiled);
        }
        let mut indexes: *mut c_int = ptr::null_mut();
        let mut count = 0usize;
        let mut error_kind: c_int = 0;
        // SAFETY: `self.raw` is live and compiled; the text is valid for its
        // length; the out-params are live.
        let status = unsafe {
            ffi::re2_oracle_set_match(
                self.raw,
                ffi::bytes_ptr(text),
                text.len(),
                &raw mut indexes,
                &raw mut count,
                &raw mut error_kind,
            )
        };
        assert!(status >= 0, "RE2 oracle: internal error matching a set");
        if status == 0 {
            return match error_kind {
                0 => Ok(Vec::new()),
                1 => Err(SetMatchError::NotCompiled),
                2 => Err(SetMatchError::OutOfMemory),
                _ => Err(SetMatchError::Inconsistent),
            };
        }
        // SAFETY: on a match the shim returned `count` ints at `indexes`.
        let mut matched: Vec<usize> = unsafe { slice::from_raw_parts(indexes, count) }
            .iter()
            .map(|&index| usize::try_from(index).expect("non-negative index"))
            .collect();
        // SAFETY: shim-allocated, and not used again.
        unsafe { ffi::re2_oracle_buffer_free(indexes.cast()) };
        matched.sort_unstable();
        Ok(matched)
    }
}

impl std::fmt::Debug for Set {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Set").finish_non_exhaustive()
    }
}

impl Drop for Set {
    fn drop(&mut self) {
        // SAFETY: `self.raw` came from `re2_oracle_set_new`, freed once.
        unsafe { ffi::re2_oracle_set_free(self.raw) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set_of(anchor: Anchor, patterns: &[&str]) -> Set {
        let mut set = Set::new(&Options::default(), anchor);
        for (position, pattern) in patterns.iter().enumerate() {
            assert_eq!(set.add(pattern.as_bytes()), Ok(position));
        }
        assert!(set.compile());
        set
    }

    #[test]
    fn unanchored() {
        let set = set_of(Anchor::Unanchored, &["foo", "bar", "^baz"]);
        assert_eq!(set.try_matches(b"xfoobar"), Ok(vec![0, 1]));
        assert_eq!(set.try_matches(b"bazbar"), Ok(vec![1, 2]));
        assert_eq!(set.try_matches(b"zzz"), Ok(vec![]));
    }

    #[test]
    fn anchored_start() {
        let set = set_of(Anchor::Start, &["foo", "bar"]);
        assert_eq!(set.try_matches(b"foobar"), Ok(vec![0]));
        assert_eq!(set.try_matches(b"xbar"), Ok(vec![]));
    }

    #[test]
    fn anchored_both() {
        let set = set_of(Anchor::Both, &["foo", "foo.*", "bar"]);
        assert_eq!(set.try_matches(b"foo"), Ok(vec![0, 1]));
        assert_eq!(set.try_matches(b"foobar"), Ok(vec![1]));
        assert_eq!(set.try_matches(b""), Ok(vec![]));
    }

    #[test]
    fn bad_pattern_and_misuse() {
        let mut set = Set::new(&Options::default(), Anchor::Unanchored);
        assert_eq!(set.add(b"a"), Ok(0));
        assert_eq!(set.add(b"(").unwrap_err(), "missing ): (");
        assert_eq!(set.try_matches(b"a"), Err(SetMatchError::NotCompiled));
        assert!(set.compile());
        assert_eq!(set.try_matches(b"a"), Ok(vec![0]));
        assert!(set.add(b"b").is_err());
    }

    #[test]
    fn try_matches_reports_error_info() {
        let mut set = Set::new(&Options::default(), Anchor::Unanchored);
        assert_eq!(set.add(b"a+"), Ok(0));
        assert_eq!(set.add(b"b"), Ok(1));
        assert_eq!(set.try_matches(b"a"), Err(SetMatchError::NotCompiled));
        assert!(set.compile());
        assert_eq!(set.try_matches(b"xaab"), Ok(vec![0, 1]));
        assert_eq!(set.try_matches(b"x"), Ok(vec![]));
        // RE2 checks the DFA budget at compile time, so that matching rarely
        // runs out of memory. A budget that is too small fails to compile.
        let tiny = Options {
            max_mem: Some(1 << 10),
            ..Options::default()
        };
        let mut set = Set::new(&tiny, Anchor::Unanchored);
        assert_eq!(set.add(b"a"), Ok(0));
        assert!(!set.compile());
        assert_eq!(set.try_matches(b"a"), Err(SetMatchError::NotCompiled));
    }

    #[test]
    fn options_apply() {
        let options = Options {
            case_sensitive: false,
            ..Options::default()
        };
        let mut set = Set::new(&options, Anchor::Unanchored);
        set.add(b"abc").expect("valid");
        assert!(set.compile());
        assert_eq!(set.try_matches(b"xABCx"), Ok(vec![0]));
    }

    #[test]
    fn empty_set_and_empty_text() {
        let mut set = Set::new(&Options::default(), Anchor::Unanchored);
        assert!(set.compile());
        assert_eq!(set.try_matches(b"a"), Ok(vec![]));
        let set = set_of(Anchor::Unanchored, &["^$"]);
        assert_eq!(set.try_matches(b""), Ok(vec![0]));
    }

    #[test]
    fn shared_across_threads() {
        let set = set_of(Anchor::Unanchored, &["a+"]);
        std::thread::scope(|scope| {
            for _ in 0..4 {
                scope.spawn(|| assert_eq!(set.try_matches(b"baab"), Ok(vec![0])));
            }
        });
    }
}
