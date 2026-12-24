// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

use std::ffi::{c_char, c_int, c_void};
use std::fmt;
use std::ops::Range;
use std::ptr;
use std::slice;

use crate::ffi::{self, Re2Oracle};
use crate::options::{Anchor, Options};

/// An RE2 compilation error.
#[derive(Debug)]
pub struct Error {
    code: i32,
    message: String,
}

impl Error {
    /// Returns the numeric value of `RE2::ErrorCode`.
    #[must_use]
    pub fn code(&self) -> i32 {
        self.code
    }

    /// Returns the error message, including any embedded NUL bytes.
    /// Invalid UTF-8 sequences are replaced with U+FFFD.
    #[must_use]
    pub fn message(&self) -> &str {
        &self.message
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for Error {}

/// A compiled regular expression, in RE2 syntax.
pub struct Regex {
    pub(crate) raw: *mut Re2Oracle,
}

// SAFETY: a compiled RE2 is immutable, and RE2 documents matching as safe
// to call from several threads at once.
unsafe impl Send for Regex {}
// SAFETY: as above.
unsafe impl Sync for Regex {}

unsafe extern "C" fn collect_group(
    context: *mut c_void,
    name: *const c_char,
    name_len: usize,
    index: c_int,
) {
    // SAFETY: `context` is the `Vec` passed to the shim below, and the shim
    // gives `name_len` bytes at `name`.
    let (groups, name) = unsafe {
        (
            &mut *context.cast::<Vec<(String, usize)>>(),
            slice::from_raw_parts(name.cast::<u8>(), name_len),
        )
    };
    groups.push((
        String::from_utf8_lossy(name).into_owned(),
        usize::try_from(index).expect("non-negative group index"),
    ));
}

impl Regex {
    /// Compiles `pattern` with RE2's default options.
    ///
    /// # Errors
    ///
    /// Returns the RE2 error code and message if compilation fails.
    pub fn new(pattern: &str) -> Result<Self, Error> {
        Self::with_options(pattern.as_bytes(), &Options::default())
    }

    /// Compiles `pattern` with `options`.
    ///
    /// # Errors
    ///
    /// Returns the RE2 error code and message if compilation fails.
    pub fn with_options(pattern: &[u8], options: &Options) -> Result<Self, Error> {
        let raw_options = options.to_raw();
        let mut out: *mut Re2Oracle = ptr::null_mut();
        let mut error: *mut c_char = ptr::null_mut();
        let mut error_len = 0usize;
        let mut code: c_int = 0;
        // SAFETY: the pattern and options are valid for the call, which
        // copies them; the out-params are live.
        let ok = unsafe {
            ffi::re2_oracle_new(
                ffi::bytes_ptr(pattern),
                pattern.len(),
                &raw const raw_options,
                &raw mut out,
                &raw mut error,
                &raw mut error_len,
                &raw mut code,
            )
        };
        if ok != 0 {
            return Ok(Self { raw: out });
        }
        // SAFETY: a shim buffer of `error_len` bytes, or null when the shim
        // ran out of memory.
        let message = unsafe { ffi::take_buffer(error, error_len) };
        Err(Error {
            code,
            message: String::from_utf8_lossy(&message).into_owned(),
        })
    }

    /// Returns `true` if the pattern matches anywhere in `text`.
    #[must_use]
    pub fn is_match(&self, text: &str) -> bool {
        // SAFETY: `self.raw` is a live regex, and the text is valid for its
        // length for the call.
        unsafe {
            ffi::re2_oracle_matches(self.raw, ffi::bytes_ptr(text.as_bytes()), text.len()) != 0
        }
    }

    /// Returns the number of capturing groups, excluding the whole match.
    ///
    /// # Panics
    ///
    /// Panics if RE2 reports a negative group count for a compiled pattern.
    #[must_use]
    pub fn number_of_capturing_groups(&self) -> usize {
        // SAFETY: `self.raw` is a live regex.
        let groups = unsafe { ffi::re2_oracle_number_of_capturing_groups(self.raw) };
        usize::try_from(groups).expect("a compiled regex has a group count")
    }

    /// Returns each group name with its index, ordered by name, as
    /// `RE2::NamedCapturingGroups` does.
    #[must_use]
    pub fn named_capturing_groups(&self) -> Vec<(String, usize)> {
        let mut groups: Vec<(String, usize)> = Vec::new();
        // SAFETY: `self.raw` is live; the callback casts the context back to
        // this `Vec`, which outlives the call.
        unsafe {
            ffi::re2_oracle_named_capturing_groups(
                self.raw,
                collect_group,
                (&raw mut groups).cast(),
            );
        }
        groups
    }

    /// Returns each named group's name with its index, ordered by index, as
    /// `RE2::CapturingGroupNames` does.
    #[must_use]
    pub fn capturing_group_names(&self) -> Vec<(String, usize)> {
        let mut groups: Vec<(String, usize)> = Vec::new();
        // SAFETY: as in `named_capturing_groups`.
        unsafe {
            ffi::re2_oracle_capturing_group_names(
                self.raw,
                collect_group,
                (&raw mut groups).cast(),
            );
        }
        groups
    }

    /// Runs `RE2::Match` over `text[startpos..endpos]` and returns all
    /// capturing groups. All of `text` is context for `^`, `$` and `\b`.
    ///
    /// Element 0 is the whole match and element `i` is group `i`. An element
    /// is `None` for a group that did not participate. Offsets count from the
    /// start of `text`. Returns `None` if there is no match, if
    /// `startpos > endpos`, or if `endpos > text.len()`.
    ///
    /// # Panics
    ///
    /// If the shim reports an internal error.
    #[must_use]
    pub fn match_spans(
        &self,
        text: &[u8],
        startpos: usize,
        endpos: usize,
        anchor: Anchor,
    ) -> Option<Vec<Option<Range<usize>>>> {
        let submatches = self.number_of_capturing_groups() + 1;
        self.match_submatches(text, startpos, endpos, anchor, submatches)
    }

    /// Like [`match_spans`](Self::match_spans), but asks RE2 for `submatches`
    /// spans. The count decides which RE2 engine runs:
    ///
    /// - 0 only decides whether there is a match, and returns `Some` of an
    ///   empty `Vec`.
    /// - 1 finds the whole match.
    /// - More than 1 also finds groups. A count past the number of groups
    ///   gives `None` for the extra entries, as RE2 does.
    ///
    /// # Panics
    ///
    /// If the shim reports an internal error, or `submatches` does not fit
    /// in a C int.
    #[must_use]
    pub fn match_submatches(
        &self,
        text: &[u8],
        startpos: usize,
        endpos: usize,
        anchor: Anchor,
        submatches: usize,
    ) -> Option<Vec<Option<Range<usize>>>> {
        let mut starts = vec![usize::MAX; submatches];
        let mut ends = vec![usize::MAX; submatches];
        // SAFETY: `self.raw` is live; the text is valid for its length; each
        // out-array has `submatches` elements.
        let status = unsafe {
            ffi::re2_oracle_match(
                self.raw,
                ffi::bytes_ptr(text),
                text.len(),
                startpos,
                endpos,
                anchor.to_raw(),
                c_int::try_from(submatches).expect("submatch count fits in a C int"),
                starts.as_mut_ptr(),
                ends.as_mut_ptr(),
            )
        };
        assert!(status >= 0, "RE2 oracle: internal error matching");
        if status == 0 {
            return None;
        }
        Some(
            starts
                .into_iter()
                .zip(ends)
                .map(|(start, end)| (start != usize::MAX).then_some(start..end))
                .collect(),
        )
    }

    /// Returns `RE2::ProgramSize`, or -1 if RE2 cannot report it.
    #[must_use]
    pub fn program_size(&self) -> i32 {
        // SAFETY: `self.raw` is a live regex.
        unsafe { ffi::re2_oracle_program_size(self.raw) }
    }

    /// Returns `RE2::ReverseProgramSize`, or -1 if RE2 cannot report it.
    #[must_use]
    pub fn reverse_program_size(&self) -> i32 {
        // SAFETY: `self.raw` is a live regex.
        unsafe { ffi::re2_oracle_reverse_program_size(self.raw) }
    }
}

impl fmt::Debug for Regex {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Regex").finish_non_exhaustive()
    }
}

impl Drop for Regex {
    fn drop(&mut self) {
        // SAFETY: `self.raw` came from `re2_oracle_new` and is freed once.
        unsafe { ffi::re2_oracle_free(self.raw) };
    }
}

#[cfg(test)]
mod tests;
