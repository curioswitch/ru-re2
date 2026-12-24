// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! The private C ABI for building and searching pattern sets.

use std::ffi::c_char;

use ru_re2::__re2::{self, Error, RegexSet};
use ru_re2::bytes::RegexSetBuilder;

use crate::{ErrorInfo, Options, bytes, guard, panicked};

/// The stage a set is in. A set with an invalid anchor starts as `Failed`.
/// A single compilation attempt ends `Building`.
#[derive(Debug)]
enum State {
    Building(RegexSetBuilder),
    Failed,
    Compiled(RegexSet),
}

/// Opaque set handle.
#[derive(Debug)]
pub struct Set {
    state: State,
    /// The error of the constructor, or of the last failed add or compile.
    error: Option<Error>,
}

/// RE2's `Set` constructor. See `capi.h`.
///
/// # Safety
///
/// `options` must be valid for a shared reference to [`Options`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ru_re2_internal_set_new(options: *const Options, anchor: i32) -> *mut Set {
    let builder = guard(|| {
        // SAFETY: as the caller promises.
        let options = unsafe { &*options }.read();
        let anchor =
            __re2::Anchor::from_value(anchor).ok_or_else(|| Error::internal("invalid anchor"))?;
        Ok(__re2::set_builder(&options, anchor))
    })
    .unwrap_or_else(panicked);
    let (state, error) = match builder {
        Ok(builder) => (State::Building(builder), None),
        Err(error) => (State::Failed, Some(error)),
    };
    Box::into_raw(Box::new(Set { state, error }))
}

/// Frees a set. See `capi.h`.
///
/// # Safety
///
/// `set` is null or a handle of [`ru_re2_internal_set_new`] not yet freed, which no
/// other call is using.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ru_re2_internal_set_free(set: *mut Set) {
    if !set.is_null() {
        // SAFETY: as the caller promises.
        guard(|| drop(unsafe { Box::from_raw(set) }));
    }
}

/// Returns the zero-based index of the new pattern or -1 on failure.
///
/// # Safety
///
/// `set` is a live handle of [`ru_re2_internal_set_new`], which no other call is
/// using; `pattern` points to `len` bytes, or `len` is 0.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ru_re2_internal_set_add(
    set: *mut Set,
    pattern: *const c_char,
    len: usize,
) -> i32 {
    // SAFETY: as the caller promises.
    let (set, pattern) = unsafe { (&mut *set, bytes(pattern, len)) };
    let State::Building(builder) = &mut set.state else {
        return -1;
    };
    match guard(|| __re2::add(builder, pattern)).unwrap_or_else(panicked) {
        Ok(index) => i32::try_from(index).unwrap_or(i32::MAX),
        Err(error) => {
            set.error = Some(error);
            -1
        }
    }
}

/// Compiles the set. Subsequent attempts return `false`.
///
/// # Safety
///
/// `set` is a live handle of [`ru_re2_internal_set_new`], which no other call is
/// using.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ru_re2_internal_set_compile(set: *mut Set) -> bool {
    // SAFETY: as the caller promises.
    let set = unsafe { &mut *set };
    let State::Building(builder) = &mut set.state else {
        return false;
    };
    match guard(|| __re2::build(builder)).unwrap_or_else(panicked) {
        Ok(compiled) => {
            set.state = State::Compiled(compiled);
            true
        }
        Err(error) => {
            set.state = State::Failed;
            set.error = Some(error);
            false
        }
    }
}

/// Returns the set's error. See `capi.h`.
///
/// # Safety
///
/// `set` is a live handle of [`ru_re2_internal_set_new`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ru_re2_internal_set_error(set: *const Set) -> ErrorInfo {
    // SAFETY: as the caller promises.
    let set = unsafe { &*set };
    ErrorInfo::new(set.error.as_ref())
}

/// Returns -1 for an uncompiled set and -2 if the search panicked. If
/// `matches` is null, returns 1 for a match and 0 otherwise. With a buffer,
/// returns the total match count and writes up to `capacity` pattern indices
/// in ascending order.
///
/// # Safety
///
/// `set` is a live handle of [`ru_re2_internal_set_new`]; `text` points to `len`
/// bytes, or `len` is 0; `matches` is null or points to `capacity`
/// exclusively writable `int32_t` disjoint from the input and handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ru_re2_internal_set_match(
    set: *const Set,
    text: *const c_char,
    len: usize,
    matches: *mut i32,
    capacity: usize,
) -> i32 {
    guard(|| {
        // SAFETY: as the caller promises.
        let (set, text) = unsafe { (&*set, bytes(text, len)) };
        let State::Compiled(compiled) = &set.state else {
            return -1;
        };
        if matches.is_null() {
            return i32::from(compiled.is_match(text));
        }
        let found = compiled.matches(text);
        // Iterating a SetMatches scans the entire bitmap, even on a miss.
        if !found.matched_any() {
            return 0;
        }
        let mut count = 0;
        for index in &found {
            if count < capacity {
                let index = i32::try_from(index).unwrap_or(i32::MAX);
                // SAFETY: `count` is less than `capacity`, so this is within the
                // caller's buffer.
                unsafe { matches.add(count).write(index) };
            }
            count += 1;
        }
        i32::try_from(count).unwrap_or(i32::MAX)
    })
    .unwrap_or(-2)
}
