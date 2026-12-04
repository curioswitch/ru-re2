//! Exercise the C ABI used by the C++ wrapper. Compare compilation, capture
//! offsets and set searches directly. Replay the steps of `GlobalReplace`
//! to identify the first search that differs from RE2.

use std::ffi::c_char;
use std::ops::Range;
use std::{ptr, slice};

use ru_re2_cpp as capi;

use crate::api::Spans;
use crate::compare::{Subject, groups, iterate, step};
use crate::input::{Anchor, MAX_PATTERNS, Options};
use re2_oracle::{Anchor as Re2Anchor, Regex as Re2};
use ru_re2::__re2::Encoding;

/// Returns the C ABI's options for `options`. All other options keep RE2's
/// defaults.
pub(crate) fn options(options: Options) -> capi::Options {
    capi::Options {
        case_sensitive: !options.case_insensitive,
        dot_nl: options.dot_nl,
        never_nl: options.never_nl,
        never_capture: options.never_capture,
        literal: options.literal,
        posix_syntax: options.posix_syntax,
        longest_match: options.longest_match,
        perl_classes: options.perl_classes,
        word_boundary: options.word_boundary,
        one_line: options.one_line,
        encoding: if options.latin1 {
            Encoding::Latin1
        } else {
            Encoding::Utf8
        } as i32,
        ..capi::Options::default()
    }
}

/// An error code and message. Under Latin-1 the message may not be UTF-8, so
/// it is decoded the way RE2's oracle decodes its own messages.
pub type Error = (i32, String);

/// Returns the error that `info` reports, or `None` if it reports none.
///
/// # Safety
///
/// `info` must be what `ru_re2_internal_error_info` or `ru_re2_internal_set_error` returned
/// for a handle that is still live and not in use. Its message must have
/// `message_len` bytes.
unsafe fn error(info: capi::ErrorInfo) -> Option<Error> {
    // SAFETY: the caller promises that the message has `message_len` bytes.
    let message = unsafe { slice::from_raw_parts(info.message.cast::<u8>(), info.message_len) };
    (info.code != 0).then(|| (info.code, String::from_utf8_lossy(message).into_owned()))
}

/// Returns the spans in `slots`, which are pairs of offsets. A pair of
/// `SIZE_MAX` is `None`.
pub(crate) fn spans(slots: &[usize]) -> Spans {
    let span = |pair: &[usize]| (pair != [usize::MAX; 2]).then(|| pair[0]..pair[1]);
    slots.chunks(2).map(span).collect()
}

/// A regex from the C ABI.
pub struct Regex(*mut capi::Regex);

impl Drop for Regex {
    fn drop(&mut self) {
        // SAFETY: `self.0` is a handle from `ru_re2_internal_compile`, and nothing else
        // frees it.
        unsafe { capi::ru_re2_internal_free(self.0) };
    }
}

impl Regex {
    /// Compiles the original pattern bytes, as a C++ caller passes them.
    ///
    /// # Errors
    ///
    /// Returns the C ABI's error.
    pub fn new(bytes: &[u8], options: &Options) -> Result<Self, Error> {
        let options = self::options(*options);
        // SAFETY: the pattern pointer and length, and the options, are valid.
        let regex = Self(unsafe {
            capi::ru_re2_internal_compile(bytes.as_ptr().cast(), bytes.len(), &raw const options)
        });
        // SAFETY: `regex.0` is a live handle.
        unsafe { error(capi::ru_re2_internal_error_info(regex.0)) }.map_or(Ok(regex), Err)
    }

    /// Returns the number of capturing groups.
    ///
    /// # Panics
    ///
    /// Never panics for a compiled regex.
    #[must_use]
    pub fn groups(&self) -> usize {
        // SAFETY: `self.0` is a live handle.
        usize::try_from(unsafe { capi::ru_re2_internal_num_captures(self.0) })
            .expect("a compiled regex")
    }

    /// Returns the group names in group order, as `Api::names` does, and
    /// whether each name refers to its group.
    ///
    /// # Panics
    ///
    /// Panics if the C ABI returns a name that is invalid UTF-8.
    #[must_use]
    pub fn names(&self) -> Vec<Option<(&str, bool)>> {
        let name = |index: usize| {
            let (mut len, mut refers) = (0, false);
            let index = i32::try_from(index).ok()?;
            // SAFETY: `self.0` is a live handle; `len` and `refers` are writable.
            let name = unsafe {
                capi::ru_re2_internal_group_name(self.0, index, &raw mut len, &raw mut refers)
            };
            if name.is_null() {
                return None;
            }
            // SAFETY: the handle owns the immutable name bytes for the lifetime of self.
            let bytes = unsafe { slice::from_raw_parts(name.cast(), len) };
            let name = std::str::from_utf8(bytes).expect("valid capture name");
            Some((name, refers))
        };
        (0..=self.groups()).map(name).collect()
    }

    /// Calls `ru_re2_internal_match` with `submatches` submatches. Returns their spans
    /// on a match. A group whose slots are both `SIZE_MAX` is `None`.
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
        let anchor = anchor as i32;
        let n = i32::try_from(submatches).expect("a C int");
        let slots_ptr = if n == 0 {
            ptr::null_mut()
        } else {
            slots.as_mut_ptr()
        };
        let text_ptr: *const c_char = text.as_ptr().cast();
        // SAFETY: `self.0` is a live handle, and the text and the `2 * n`
        // slots are valid for the lengths passed.
        let matched = unsafe {
            capi::ru_re2_internal_match(
                self.0,
                text_ptr,
                text.len(),
                range.start,
                range.end,
                anchor,
                slots_ptr,
                n,
            )
        };
        matched.then(|| spans(&slots))
    }

    /// Replay C++ `GlobalReplace` with the C ABI's spans. Compare every
    /// divergent search at the offset actually reached by this loop.
    #[must_use]
    pub fn explains_global_replace(
        &self,
        subject: &Subject<'_>,
        re2: &Re2,
        rewrite: &[u8],
        (output, count): (&[u8], usize),
        width: usize,
    ) -> bool {
        let text = subject.text;
        let mut differs = false;
        let mut valid = true;
        let search = |at| {
            let ours = self.search(text, at..text.len(), Anchor::Unanchored, width);
            let theirs = re2.match_spans(text, at, text.len(), Re2Anchor::Unanchored);
            if ours != groups(theirs, width) {
                differs = true;
                valid = subject.explains(
                    re2,
                    (at..text.len(), Anchor::Unanchored),
                    width,
                    ours.as_ref(),
                );
                if !valid {
                    return None;
                }
            }
            ours
        };
        let matches = iterate(text, search, step(subject.options.latin1));
        differs
            && valid
            && matches.len() == count
            && crate::replace::replace_matches(text, rewrite, &matches).as_deref() == Some(output)
    }
}

/// A set from the C ABI.
pub struct Set(*mut capi::Set);

impl Drop for Set {
    fn drop(&mut self) {
        // SAFETY: `self.0` is a handle from `ru_re2_internal_set_new`, and nothing else
        // frees it.
        unsafe { capi::ru_re2_internal_set_free(self.0) };
    }
}

impl Set {
    #[must_use]
    pub fn new(options: &Options, anchor: Anchor) -> Self {
        let options = self::options(*options);
        // SAFETY: `options` is a valid options struct.
        Self(unsafe { capi::ru_re2_internal_set_new(&raw const options, anchor as i32) })
    }

    /// Adds the original pattern bytes.
    ///
    /// # Errors
    ///
    /// Returns the C ABI's error.
    pub fn add(&mut self, bytes: &[u8]) -> Result<usize, Error> {
        // SAFETY: `self.0` is a live handle, and the pattern pointer and
        // length are valid.
        let index =
            unsafe { capi::ru_re2_internal_set_add(self.0, bytes.as_ptr().cast(), bytes.len()) };
        usize::try_from(index).map_err(|_| {
            // SAFETY: the set is live and the error is read before any mutation.
            unsafe { error(capi::ru_re2_internal_set_error(self.0)) }.unwrap_or_default()
        })
    }

    /// Compiles the set.
    ///
    /// # Errors
    ///
    /// Returns the C ABI's error.
    pub fn compile(&mut self) -> Result<(), Error> {
        // SAFETY: `self.0` is a live handle.
        let compiled = unsafe { capi::ru_re2_internal_set_compile(self.0) };
        // SAFETY: `self.0` is a live handle.
        let failed =
            || unsafe { error(capi::ru_re2_internal_set_error(self.0)) }.unwrap_or_default();
        if compiled { Ok(()) } else { Err(failed()) }
    }

    /// Returns the indexes of the patterns that match `text`, in the order
    /// the C ABI gives them. Also checks that `ru_re2_internal_set_match` without an
    /// index buffer reports whether there is any match.
    ///
    /// # Panics
    ///
    /// Panics if the set is not compiled, or if the two calls disagree.
    #[must_use]
    pub fn matches(&self, text: &[u8]) -> Vec<usize> {
        let mut matches = [-1; MAX_PATTERNS];
        let text_ptr: *const c_char = text.as_ptr().cast();
        // SAFETY: `self.0` is a live handle, and the text and the 8-index
        // buffer are valid.
        let count = unsafe {
            capi::ru_re2_internal_set_match(
                self.0,
                text_ptr,
                text.len(),
                matches.as_mut_ptr(),
                matches.len(),
            )
        };
        // SAFETY: `self.0` is a live handle and the text is valid. A null
        // buffer with length 0 asks only whether anything matches.
        let any = unsafe {
            capi::ru_re2_internal_set_match(self.0, text_ptr, text.len(), ptr::null_mut(), 0)
        };
        let count = usize::try_from(count).expect("a compiled set");
        assert_eq!(
            any,
            i32::from(count > 0),
            "ru_re2_internal_set_match without indexes"
        );
        matches[..count]
            .iter()
            .copied()
            .map(|index| usize::try_from(index).expect("an index"))
            .collect()
    }
}

#[cfg(test)]
mod tests;
