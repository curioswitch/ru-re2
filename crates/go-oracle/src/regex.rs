// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

use std::ffi::{c_char, c_int};
use std::fmt;
use std::ops::Range;
use std::ptr;
use std::sync::Once;

use crate::error::{GoErrorCode, Rejection};
use crate::ffi;

/// Go cannot perform an equivalent search or provide the requested metadata.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Abstain;

/// The RE2 options the fuzz targets vary.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[expect(clippy::struct_excessive_bools, reason = "mirrors RE2::Options")]
pub struct Options {
    /// `(?i)`.
    pub case_insensitive: bool,
    /// `(?s)`.
    pub dot_nl: bool,
    /// Compilation still checks syntax. All searches return [`Abstain`]
    /// because Go cannot exclude newlines from every match.
    pub never_nl: bool,
    /// `QuoteMeta`.
    pub literal: bool,
    /// Report only the whole match. Group counts and names are unavailable
    /// because Go cannot disable captures during compilation.
    pub never_capture: bool,
}

impl Options {
    fn flags(self) -> u32 {
        [
            (self.case_insensitive, ffi::FLAG_FOLD_CASE),
            (self.dot_nl, ffi::FLAG_DOT_NL),
            (self.literal, ffi::FLAG_LITERAL),
        ]
        .into_iter()
        .filter(|&(set, _)| set)
        .fold(0, |flags, (_, flag)| flags | flag)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Anchor {
    Unanchored,
    Start,
    Both,
}

/// Byte ranges in capture order. Group 0 is the whole match. Unmatched
/// groups have no range.
pub type Spans = Vec<Option<Range<usize>>>;

fn spans(slots: &[i64]) -> Spans {
    slots
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| {
            let start = usize::try_from(pair[0]).ok()?;
            let end = usize::try_from(pair[1]).expect("a set group has an end");
            Some(start..end)
        })
        .collect()
}

/// Reject malformed input before searching. Go would treat each invalid
/// byte as U+FFFD, allowing `.` and `\x{FFFD}` to match it.
fn utf8(text: &[u8]) -> Result<&str, Abstain> {
    std::str::from_utf8(text).map_err(|_| Abstain)
}

/// Checks once that the linknamed search behaves like regexp's own.
fn self_test() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        // SAFETY: no arguments.
        let ok = unsafe { ffi::go_oracle_self_test() };
        assert!(ok == 1, "go-oracle: the linknamed regexp search misbehaves");
    });
}

/// Copies a string Go allocated.
///
/// # Safety
///
/// As [`ffi::take`].
unsafe fn take_string(buffer: *mut c_char, len: usize) -> String {
    // SAFETY: as the caller promises.
    String::from_utf8_lossy(&unsafe { ffi::take(buffer.cast::<u8>(), len) }).into_owned()
}

/// `runtime.Version()` and `unicode.Version` of the linked Go.
#[must_use]
pub fn version() -> String {
    let (mut out, mut len) = (ptr::null_mut::<c_char>(), 0usize);
    // SAFETY: out-parameters only.
    unsafe { ffi::go_oracle_version(&raw mut out, &raw mut len) };
    // SAFETY: Go allocated len bytes.
    unsafe { take_string(out, len) }
}

/// A pattern compiled by Go's `regexp`. The handle table is synchronized
/// and Go permits concurrent searches on a compiled regexp.
pub struct Regex {
    handle: usize,
    groups: usize,
    options: Options,
}

impl Regex {
    /// Compiles `pattern` with `regexp.Compile` after applying the options.
    /// `literal` becomes `QuoteMeta`, and case folding and `dot_nl` become a
    /// leading `(?i)` and `(?s)`.
    ///
    /// # Errors
    ///
    /// Returns the syntax error with the offending fragment from the original pattern.
    ///
    /// # Panics
    ///
    /// If Go's error code is not one of [`GoErrorCode`]'s, or the linked
    /// search fails its self-test.
    pub fn with_options(pattern: &[u8], options: &Options) -> Result<Self, Rejection> {
        self_test();
        let mut handle = 0usize;
        let (mut code, mut code_len) = (ptr::null_mut::<c_char>(), 0usize);
        let (mut expr, mut expr_len) = (ptr::null_mut::<c_char>(), 0usize);
        // SAFETY: pattern is borrowed for the call; out-parameters only.
        let ok = unsafe {
            ffi::go_oracle_new(
                ffi::ptr(pattern),
                pattern.len(),
                options.flags(),
                &raw mut handle,
                &raw mut code,
                &raw mut code_len,
                &raw mut expr,
                &raw mut expr_len,
            )
        };
        if ok == 0 {
            // SAFETY: Go allocated code_len and expr_len bytes.
            let (code, expr) =
                unsafe { (take_string(code, code_len), take_string(expr, expr_len)) };
            let code = GoErrorCode::from_go(&code)
                .unwrap_or_else(|| panic!("go-oracle: Go's code {code:?}"));
            return Err(Rejection { code, expr });
        }
        // SAFETY: a live handle.
        let groups = unsafe { ffi::go_oracle_number_of_capturing_groups(handle) };
        Ok(Self {
            handle,
            groups: usize::try_from(groups).expect("a group count"),
            options: *options,
        })
    }

    /// # Errors
    ///
    /// As [`with_options`](Self::with_options).
    pub fn new(pattern: &str) -> Result<Self, Rejection> {
        Self::with_options(pattern.as_bytes(), &Options::default())
    }

    fn groups(&self) -> Result<usize, Abstain> {
        if self.options.never_capture {
            return Err(Abstain);
        }
        Ok(self.groups)
    }

    /// Returns the number of capturing groups, as Go's `NumSubexp`.
    ///
    /// # Errors
    ///
    /// `Abstain` with `never_capture`.
    pub fn number_of_capturing_groups(&self) -> Result<usize, Abstain> {
        self.groups()
    }

    /// The named groups, as (index, name).
    ///
    /// # Errors
    ///
    /// `Abstain` with `never_capture`.
    pub fn capturing_group_names(&self) -> Result<Vec<(usize, String)>, Abstain> {
        let groups = self.groups()?;
        let (mut out, mut len) = (ptr::null_mut::<c_char>(), 0usize);
        // SAFETY: a live handle; out-parameters only.
        unsafe { ffi::go_oracle_capturing_group_names(self.handle, &raw mut out, &raw mut len) };
        // SAFETY: Go allocated len bytes.
        let names = unsafe { ffi::take(out.cast::<u8>(), len) };
        Ok(names
            .split(|&byte| byte == 0)
            .take(groups)
            .enumerate()
            .filter(|(_, name)| !name.is_empty())
            .map(|(index, name)| (index + 1, String::from_utf8_lossy(name).into_owned()))
            .collect())
    }

    /// The spans a search reports: group 0 alone with `never_capture`.
    fn reported(&self) -> usize {
        if self.options.never_capture {
            1
        } else {
            self.groups + 1
        }
    }

    /// Searches `startpos..endpos` and returns capture ranges relative to
    /// the original input. With `never_capture`, only group 0 is available.
    ///
    /// Go can see the prefix before `startpos` but cannot see past `endpos`.
    /// For a full match on a shortened range, check whether the missing
    /// suffix could affect assertions such as `\b` or `$` before comparing.
    ///
    /// ```
    /// use go_oracle::{Abstain, Anchor, Regex};
    ///
    /// let re = Regex::new(r"a\b").unwrap();
    /// assert_eq!(re.match_spans(b"ab", 0, 1, Anchor::Both), Ok(Some(vec![Some(0..1)])));
    /// assert_eq!(re.match_spans(b"ab", 0, 1, Anchor::Start), Err(Abstain));
    /// ```
    ///
    /// # Errors
    ///
    /// Returns [`Abstain`] for invalid UTF-8, offsets inside a character,
    /// or `never_nl`. Only [`Anchor::Both`] supports a shortened range.
    /// Full matches also require a pattern that can be followed by `\z`,
    /// which rules out an unterminated `\Q`.
    ///
    /// # Panics
    ///
    /// Panics unless `startpos <= endpos <= text.len()`.
    pub fn match_spans(
        &self,
        text: &[u8],
        startpos: usize,
        endpos: usize,
        anchor: Anchor,
    ) -> Result<Option<Spans>, Abstain> {
        assert!(
            startpos <= endpos && endpos <= text.len(),
            "a range in the text"
        );
        let utf8 = utf8(text)?;
        if self.options.never_nl
            || !utf8.is_char_boundary(startpos)
            || !utf8.is_char_boundary(endpos)
            || (endpos < text.len() && anchor != Anchor::Both)
        {
            return Err(Abstain);
        }
        let nspans = self.reported();
        let mut slots = vec![-1i64; 2 * nspans];
        let anchor = match anchor {
            Anchor::Unanchored => 0,
            Anchor::Start => 1,
            Anchor::Both => 2,
        };
        // SAFETY: text is borrowed for the call; slots holds 2 * nspans.
        let status = unsafe {
            ffi::go_oracle_match(
                self.handle,
                ffi::ptr(text),
                text.len(),
                startpos,
                endpos,
                anchor,
                c_int::try_from(nspans).expect("groups fit in a C int"),
                slots.as_mut_ptr(),
            )
        };
        match status {
            1 => Ok(Some(spans(&slots))),
            0 => Ok(None),
            ffi::STATUS_ABSTAIN => Err(Abstain),
            _ => panic!("go-oracle: match status {status}"),
        }
    }

    /// Returns the capture ranges of each non-overlapping match.
    /// Go advances by one character after an empty match. With
    /// `never_capture`, each result contains only group 0.
    ///
    /// # Errors
    ///
    /// Returns [`Abstain`] for invalid UTF-8 or `never_nl`.
    pub fn find_iter(&self, text: &[u8]) -> Result<Vec<Spans>, Abstain> {
        utf8(text)?;
        if self.options.never_nl {
            return Err(Abstain);
        }
        let (mut out, mut count) = (ptr::null_mut::<i64>(), 0usize);
        // SAFETY: text is borrowed for the call; out-parameters only.
        unsafe {
            ffi::go_oracle_find_all(
                self.handle,
                ffi::ptr(text),
                text.len(),
                &raw mut out,
                &raw mut count,
            );
        }
        let width = 2 * (self.groups + 1);
        // SAFETY: Go allocated count * width slots.
        let slots = unsafe { ffi::take(out, count * width) };
        let reported = 2 * self.reported();
        Ok(slots
            .chunks_exact(width)
            .map(|slots| spans(&slots[..reported]))
            .collect())
    }
}

impl fmt::Debug for Regex {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Regex")
            .field("groups", &self.groups)
            .field("options", &self.options)
            .finish_non_exhaustive()
    }
}

impl Drop for Regex {
    fn drop(&mut self) {
        // SAFETY: a live handle, deleted once.
        unsafe { ffi::go_oracle_free(self.handle) };
    }
}

#[cfg(test)]
mod tests;
