// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! Validate replacement templates and apply them with RE2.

use std::ffi::c_char;
use std::ptr;

use crate::ffi;
use crate::regex::Regex;

impl Regex {
    /// Runs `RE2::Replace`: replaces the leftmost match in `text` with
    /// `rewrite`, in which `\0` to `\9` and `\\` are special. Returns `None` if
    /// there is no match or the rewrite is invalid for this regex.
    ///
    /// # Panics
    ///
    /// If the shim reports an internal error.
    #[must_use]
    pub fn replace(&self, text: &[u8], rewrite: &[u8]) -> Option<Vec<u8>> {
        let mut out: *mut c_char = ptr::null_mut();
        let mut out_len = 0usize;
        // SAFETY: `self.raw` is live; the slices are valid for their
        // lengths; the out-params are live.
        let status = unsafe {
            ffi::re2_oracle_replace(
                self.raw,
                ffi::bytes_ptr(text),
                text.len(),
                ffi::bytes_ptr(rewrite),
                rewrite.len(),
                &raw mut out,
                &raw mut out_len,
            )
        };
        assert!(status >= 0, "RE2 oracle: internal error replacing");
        // SAFETY: on 1 the shim returned a buffer of `out_len` bytes.
        (status == 1).then(|| unsafe { ffi::take_buffer(out, out_len) })
    }

    /// Replaces all matches and returns the new text and replacement count.
    ///
    /// # Panics
    ///
    /// Panics if the shim reports an internal error.
    #[must_use]
    pub fn global_replace(&self, text: &[u8], rewrite: &[u8]) -> (Vec<u8>, usize) {
        let mut out: *mut c_char = ptr::null_mut();
        let mut out_len = 0usize;
        // SAFETY: as in `replace`.
        let count = unsafe {
            ffi::re2_oracle_global_replace(
                self.raw,
                ffi::bytes_ptr(text),
                text.len(),
                ffi::bytes_ptr(rewrite),
                rewrite.len(),
                &raw mut out,
                &raw mut out_len,
            )
        };
        let count = usize::try_from(count).expect("RE2 oracle: internal error replacing");
        // SAFETY: the shim returned a buffer of `out_len` bytes.
        (unsafe { ffi::take_buffer(out, out_len) }, count)
    }

    /// Checks the template syntax and capture references against this pattern.
    ///
    /// # Errors
    ///
    /// Returns the message from `RE2::CheckRewriteString` for an invalid template.
    ///
    /// # Panics
    ///
    /// Panics if the shim reports an internal error.
    pub fn check_rewrite_string(&self, rewrite: &[u8]) -> Result<(), String> {
        let mut error: *mut c_char = ptr::null_mut();
        let mut error_len = 0usize;
        // SAFETY: `self.raw` is live; the rewrite is valid for its length;
        // the out-params are live.
        let status = unsafe {
            ffi::re2_oracle_check_rewrite_string(
                self.raw,
                ffi::bytes_ptr(rewrite),
                rewrite.len(),
                &raw mut error,
                &raw mut error_len,
            )
        };
        assert!(status >= 0, "RE2 oracle: internal error checking a rewrite");
        if status == 1 {
            return Ok(());
        }
        // SAFETY: on 0 the shim returned a buffer of `error_len` bytes.
        let message = unsafe { ffi::take_buffer(error, error_len) };
        Err(String::from_utf8_lossy(&message).into_owned())
    }
    /// Runs `RE2::Extract`: applies `rewrite` to the leftmost match in `text`
    /// and returns the result without the rest of the text. Returns `None` if
    /// there is no match or the rewrite is invalid for this regex.
    ///
    /// # Panics
    ///
    /// If the shim reports an internal error.
    #[must_use]
    pub fn extract(&self, text: &[u8], rewrite: &[u8]) -> Option<Vec<u8>> {
        let mut out: *mut c_char = ptr::null_mut();
        let mut out_len = 0usize;
        // SAFETY: as in `replace`.
        let status = unsafe {
            ffi::re2_oracle_extract(
                self.raw,
                ffi::bytes_ptr(text),
                text.len(),
                ffi::bytes_ptr(rewrite),
                rewrite.len(),
                &raw mut out,
                &raw mut out_len,
            )
        };
        assert!(status >= 0, "RE2 oracle: internal error extracting");
        // SAFETY: on 1 the shim returned a buffer of `out_len` bytes.
        (status == 1).then(|| unsafe { ffi::take_buffer(out, out_len) })
    }
}

#[cfg(test)]
mod tests {
    use crate::Regex;

    fn compile(pattern: &str) -> Regex {
        Regex::new(pattern).expect("valid")
    }

    #[test]
    fn replace() {
        let regex = compile(r"(\d+)-(\d+)");
        assert_eq!(
            regex.replace(b"a 12-34 b 5-6", br"\2/\1"),
            Some(b"a 34/12 b 5-6".to_vec())
        );
        assert_eq!(regex.replace(b"none", br"\2/\1"), None);
        // \3 is invalid because the regex has two groups.
        assert_eq!(regex.replace(b"1-2", br"\3"), None);
        assert_eq!(regex.replace(b"1-2", br"[\0]\\"), Some(b"[1-2]\\".to_vec()));
        assert_eq!(
            compile("b").replace(b"abc", b"\0\xff"),
            Some(b"a\0\xffc".to_vec())
        );
        assert_eq!(compile("").replace(b"", b"x"), Some(b"x".to_vec()));
    }

    #[test]
    fn global_replace() {
        assert_eq!(
            compile("b+").global_replace(b"abbcb", b"d"),
            (b"adcd".to_vec(), 2)
        );
        assert_eq!(
            compile("").global_replace(b"ab", b"-"),
            (b"-a-b-".to_vec(), 3)
        );
        assert_eq!(
            compile("x").global_replace(b"ab", b"-"),
            (b"ab".to_vec(), 0)
        );
        // RE2 does not allow an empty match right after a match, so the one
        // after "aa" is skipped.
        assert_eq!(
            compile("a*").global_replace(b"baac", b"-"),
            (b"-b-c-".to_vec(), 3)
        );
        assert_eq!(compile("").global_replace(b"", b"x"), (b"x".to_vec(), 1));
    }

    #[test]
    fn check_rewrite_string() {
        let regex = compile("(a)(b)");
        assert_eq!(regex.check_rewrite_string(br"\2\1\0\\"), Ok(()));
        assert_eq!(regex.check_rewrite_string(b""), Ok(()));
        assert_eq!(
            regex.check_rewrite_string(br"\3").unwrap_err(),
            "Rewrite schema requests 3 matches, but the regexp only has 2 \
             parenthesized subexpressions."
        );
        assert!(regex.check_rewrite_string(br"\x").is_err());
        assert!(regex.check_rewrite_string(b"\\").is_err());
    }

    #[test]
    fn extract() {
        let regex = compile(r"(\d+)-(\d+)");
        assert_eq!(
            regex.extract(b"a 12-34 b", br"\2/\1"),
            Some(b"34/12".to_vec())
        );
        assert_eq!(regex.extract(b"none", br"\1"), None);
        assert_eq!(regex.extract(b"1-2", br"\3"), None);
        assert_eq!(regex.extract(b"1-2", br"\x"), None);
        assert_eq!(compile("").extract(b"ab", b"x"), Some(b"x".to_vec()));
    }
}
