// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! Rust implementation of ru-re2's C++ binding.
//!
//! This crate exposes the Rust matchers to the C++ wrappers for `RE2` and
//! `RE2::Set` through the private C ABI declared in `cpp/capi.h`.
//! The fuzz targets call the same functions from Rust.

mod set;

use std::ffi::c_char;
use std::mem::offset_of;
use std::panic::{self, AssertUnwindSafe};
use std::{ptr, slice};

use ru_re2::__re2::{self, Encoding, Engine, Error, ErrorCode, Slots};

pub use set::{
    Set, ru_re2_internal_set_add, ru_re2_internal_set_compile, ru_re2_internal_set_error,
    ru_re2_internal_set_free, ru_re2_internal_set_match, ru_re2_internal_set_new,
};

/// The C struct `ru_re2_internal_options`. [`Default`] gives RE2's defaults.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Options {
    pub max_mem: i64,
    pub encoding: i32,
    pub posix_syntax: bool,
    pub longest_match: bool,
    pub literal: bool,
    pub never_nl: bool,
    pub dot_nl: bool,
    pub never_capture: bool,
    pub case_sensitive: bool,
    pub perl_classes: bool,
    pub word_boundary: bool,
    pub one_line: bool,
}

// `cpp/capi.h` asserts the same offsets.
const _: () = {
    assert!(offset_of!(Options, max_mem) == 0);
    assert!(offset_of!(Options, encoding) == 8);
    assert!(offset_of!(Options, posix_syntax) == 12);
    assert!(offset_of!(Options, longest_match) == 13);
    assert!(offset_of!(Options, literal) == 14);
    assert!(offset_of!(Options, never_nl) == 15);
    assert!(offset_of!(Options, dot_nl) == 16);
    assert!(offset_of!(Options, never_capture) == 17);
    assert!(offset_of!(Options, case_sensitive) == 18);
    assert!(offset_of!(Options, perl_classes) == 19);
    assert!(offset_of!(Options, word_boundary) == 20);
    assert!(offset_of!(Options, one_line) == 21);
    assert!(size_of::<Options>() == 24);
};

impl Default for Options {
    fn default() -> Self {
        let re2 = __re2::Options::default();
        Self {
            max_mem: re2.max_mem,
            encoding: re2.encoding as i32,
            posix_syntax: re2.posix_syntax,
            longest_match: re2.longest_match,
            literal: re2.literal,
            never_nl: re2.never_nl,
            dot_nl: re2.dot_nl,
            never_capture: re2.never_capture,
            case_sensitive: re2.case_sensitive,
            perl_classes: re2.perl_classes,
            word_boundary: re2.word_boundary,
            one_line: re2.one_line,
        }
    }
}

impl Options {
    /// Converts the options for the engine.
    fn read(&self) -> __re2::Options {
        __re2::Options {
            max_mem: self.max_mem,
            encoding: Encoding::from_value(self.encoding),
            posix_syntax: self.posix_syntax,
            longest_match: self.longest_match,
            literal: self.literal,
            never_nl: self.never_nl,
            dot_nl: self.dot_nl,
            never_capture: self.never_capture,
            case_sensitive: self.case_sensitive,
            perl_classes: self.perl_classes,
            word_boundary: self.word_boundary,
            one_line: self.one_line,
            multi_line: false,
        }
    }
}

/// An error whose strings belong to the regex or set handle that reported it.
/// A failed set mutation replaces them.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct ErrorInfo {
    pub code: i32,
    pub message: *const c_char,
    pub message_len: usize,
    pub arg: *const c_char,
    pub arg_len: usize,
}

impl ErrorInfo {
    /// The view of `error`, or `NoError` with empty strings for `None`.
    fn new(error: Option<&Error>) -> Self {
        let (code, message, arg) = error.map_or((ErrorCode::NoError, &[][..], &[][..]), |error| {
            (error.code(), error.message(), error.arg())
        });
        Self {
            code: code as i32,
            message: message.as_ptr().cast(),
            message_len: message.len(),
            arg: arg.as_ptr().cast(),
            arg_len: arg.len(),
        }
    }
}

/// Opaque regex handle. Holds either a compiled matcher or a compilation error.
#[derive(Debug)]
pub struct Regex(Result<Engine, Error>);

/// Runs `body` and returns `None` if it panics. An export that gets `None`
/// returns its failure value, or [`panicked`] if it returns an error.
fn guard<T>(body: impl FnOnce() -> T) -> Option<T> {
    panic::catch_unwind(AssertUnwindSafe(body)).ok()
}

/// The error that an export returns when its body panicked.
fn panicked<T>() -> Result<T, Error> {
    Err(Error::internal("panic"))
}

/// Returns the `len` bytes at `data`.
///
/// # Safety
///
/// `data` points to `len` readable bytes, or `len` is 0.
unsafe fn bytes<'a>(data: *const c_char, len: usize) -> &'a [u8] {
    if len == 0 {
        return &[];
    }
    // SAFETY: as the caller promises.
    unsafe { slice::from_raw_parts(data.cast(), len) }
}

/// Returns the engine of a valid regex, or `None` for an invalid or null one.
///
/// # Safety
///
/// `regex` is null or a live handle of [`ru_re2_internal_compile`].
unsafe fn engine<'a>(regex: *const Regex) -> Option<&'a Engine> {
    // SAFETY: as the caller promises.
    unsafe { regex.as_ref() }?.0.as_ref().ok()
}

/// Creates a handle even on failure. Check [`ru_re2_internal_error_info`]
/// and release the handle with [`ru_re2_internal_free`] in either case.
///
/// # Safety
///
/// `pattern` points to `len` bytes, or `len` is 0. `options` must be
/// valid for a shared reference to [`Options`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ru_re2_internal_compile(
    pattern: *const c_char,
    len: usize,
    options: *const Options,
) -> *mut Regex {
    let compiled = guard(|| {
        // SAFETY: as the caller promises.
        let (pattern, options) = unsafe { (bytes(pattern, len), &*options) };
        __re2::compile(pattern, &options.read())
    })
    .unwrap_or_else(panicked);
    Box::into_raw(Box::new(Regex(compiled)))
}

/// Frees a regex. See `capi.h`.
///
/// # Safety
///
/// `regex` is null or a handle of [`ru_re2_internal_compile`] not yet freed, which
/// no other call is using.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ru_re2_internal_free(regex: *mut Regex) {
    if !regex.is_null() {
        // SAFETY: as the caller promises.
        guard(|| drop(unsafe { Box::from_raw(regex) }));
    }
}

/// Returns the regex's error. See `capi.h`.
///
/// # Safety
///
/// `regex` is a live handle of [`ru_re2_internal_compile`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ru_re2_internal_error_info(regex: *const Regex) -> ErrorInfo {
    // SAFETY: as the caller promises.
    let regex = unsafe { &*regex };
    ErrorInfo::new(regex.0.as_ref().err())
}

/// Searches a byte range with the entire input available to assertions.
/// On success, writes pairs of byte offsets starting with the whole match.
/// Unmatched and nonexistent groups have `usize::MAX` in both slots.
///
/// # Safety
///
/// `regex` is null or a live handle of [`ru_re2_internal_compile`]; `text` points
/// to `len` bytes, or `len` is 0; `slots` points to `2 * nsubmatch`
/// exclusively writable `size_t` disjoint from the input and handle, or
/// `nsubmatch` is at most 0.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ru_re2_internal_match(
    regex: *const Regex,
    text: *const c_char,
    len: usize,
    startpos: usize,
    endpos: usize,
    anchor: i32,
    slots: *mut usize,
    nsubmatch: i32,
) -> bool {
    guard(|| {
        // SAFETY: as the caller promises.
        let Some(engine) = (unsafe { engine(regex) }) else {
            return false;
        };
        let Some(anchor) = __re2::Anchor::from_value(anchor) else {
            return false;
        };
        if startpos > endpos || endpos > len {
            return false;
        }
        // SAFETY: the caller supplies `len` readable bytes or an empty input.
        let text = unsafe { bytes(text, len) };
        let count = 2 * usize::try_from(nsubmatch).unwrap_or(0);
        if count == 0 {
            return engine.is_match(text, startpos..endpos, anchor);
        }
        // `Slots` of length `count` has the layout of `count` `usize`s. Zero
        // means a group that did not participate, and every `usize` is a
        // valid slot. This is documented layout, so the cast is sound.
        let buffer = ptr::slice_from_raw_parts_mut(slots, count) as *mut Slots;
        // SAFETY: these are the caller's `count` writable `size_t`s. They are
        // zeroed first, then borrowed as `Slots`, and used only through
        // `found` and the pointer derived from it below.
        let found = unsafe {
            slots.write_bytes(0, count);
            &mut *buffer
        };
        if !engine.search_slots(text, startpos..endpos, anchor, found) {
            return false;
        }
        let offsets = (&raw mut *found).cast::<usize>();
        for at in 0..count {
            let offset = found.get(at).unwrap_or(usize::MAX);
            // SAFETY: this overwrites slot `at` of `found`, which is not read
            // again, through a pointer derived from `found`. Any `usize` is
            // a valid slot, so `found` stays valid.
            unsafe { offsets.add(at).write(offset) };
        }
        true
    })
    .unwrap_or(false)
}

/// RE2's `NumberOfCapturingGroups`. See `capi.h`.
///
/// # Safety
///
/// `regex` is null or a live handle of [`ru_re2_internal_compile`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ru_re2_internal_num_captures(regex: *const Regex) -> i32 {
    guard(|| {
        // SAFETY: as the caller promises.
        let groups = unsafe { engine(regex) }.map_or(0, Engine::group_count);
        i32::try_from(groups).unwrap_or(i32::MAX) - 1
    })
    .unwrap_or(-1)
}

/// Returns a borrowed group name and writes its byte length to `len`. An
/// unnamed group or invalid index returns null and leaves `len` unchanged.
///
/// # Safety
///
/// `regex` is null or a live handle of [`ru_re2_internal_compile`]; `len` points to
/// a writable `size_t`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ru_re2_internal_group_name(
    regex: *const Regex,
    index: i32,
    len: *mut usize,
) -> *const c_char {
    guard(|| {
        // SAFETY: as the caller promises.
        let engine = unsafe { engine(regex) };
        let index = usize::try_from(index).ok().filter(|&index| index > 0);
        let name = engine
            .zip(index)
            .and_then(|(engine, index)| engine.group_name(index));
        let Some(name) = name else {
            return ptr::null();
        };
        // SAFETY: as the caller promises.
        unsafe { len.write(name.len()) };
        name.as_ptr().cast()
    })
    .unwrap_or_else(ptr::null)
}

/// Returns a size of the regex as an `int`, or -1 if the regex is invalid.
///
/// # Safety
///
/// `regex` is null or a live handle of [`ru_re2_internal_compile`].
unsafe fn size(regex: *const Regex, measure: impl FnOnce(&Engine) -> usize) -> i32 {
    guard(|| {
        // SAFETY: as the caller promises.
        let size = unsafe { engine(regex) }.map(measure);
        size.map_or(-1, |size| i32::try_from(size).unwrap_or(i32::MAX))
    })
    .unwrap_or(-1)
}

/// RE2's `ProgramSize`, as an estimate. See `capi.h`.
///
/// # Safety
///
/// `regex` is null or a live handle of [`ru_re2_internal_compile`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ru_re2_internal_program_size(regex: *const Regex) -> i32 {
    // SAFETY: as the caller promises.
    unsafe { size(regex, Engine::program_size) }
}

/// RE2's `ReverseProgramSize`, as an estimate. See `capi.h`.
///
/// # Safety
///
/// `regex` is null or a live handle of [`ru_re2_internal_compile`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ru_re2_internal_reverse_program_size(regex: *const Regex) -> i32 {
    // SAFETY: as the caller promises.
    unsafe { size(regex, Engine::reverse_program_size) }
}

#[cfg(test)]
mod tests {
    /// No export lets a caller make ru-re2 panic, so this tests the guard
    /// that each export runs in directly.
    #[test]
    fn guard_stops_a_panic() {
        assert_eq!(super::guard(|| -> i32 { panic!("a bug") }), None);
        assert_eq!(super::guard(|| 2), Some(2));
        let failed = super::guard(|| -> Result<(), _> { panic!("a bug") });
        let Err(error) = failed.unwrap_or_else(super::panicked) else {
            panic!("no error after a panic");
        };
        assert_eq!(error, super::Error::internal("panic"));
    }
}
