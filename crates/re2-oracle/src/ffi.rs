// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! Declarations of the shim in `shim/re2_oracle.h`.

use std::ffi::{c_char, c_int, c_void};
use std::slice;

#[repr(C)]
pub struct Re2Oracle {
    _opaque: [u8; 0],
}

#[repr(C)]
pub struct Re2OracleSet {
    _opaque: [u8; 0],
}

#[repr(C)]
#[allow(clippy::struct_excessive_bools, reason = "mirrors the C struct")]
pub struct RawOptions {
    pub case_sensitive: c_int,
    pub dot_nl: c_int,
    pub never_nl: c_int,
    pub never_capture: c_int,
    pub literal: c_int,
    pub latin1: c_int,
    pub posix_syntax: c_int,
    pub longest_match: c_int,
    pub perl_classes: c_int,
    pub word_boundary: c_int,
    pub one_line: c_int,
    pub has_max_mem: c_int,
    pub max_mem: i64,
}

pub type GroupFn = unsafe extern "C" fn(*mut c_void, *const c_char, usize, c_int);

unsafe extern "C" {
    pub fn re2_oracle_buffer_free(buffer: *mut c_char);
    pub fn re2_oracle_new(
        pattern: *const c_char,
        len: usize,
        options: *const RawOptions,
        out: *mut *mut Re2Oracle,
        error: *mut *mut c_char,
        error_len: *mut usize,
        code: *mut c_int,
    ) -> c_int;
    pub fn re2_oracle_free(regex: *mut Re2Oracle);
    pub fn re2_oracle_matches(regex: *const Re2Oracle, text: *const c_char, len: usize) -> c_int;
    pub fn re2_oracle_number_of_capturing_groups(regex: *const Re2Oracle) -> c_int;
    pub fn re2_oracle_named_capturing_groups(
        regex: *const Re2Oracle,
        callback: GroupFn,
        context: *mut c_void,
    );
    pub fn re2_oracle_capturing_group_names(
        regex: *const Re2Oracle,
        callback: GroupFn,
        context: *mut c_void,
    );
    pub fn re2_oracle_match(
        regex: *const Re2Oracle,
        text: *const c_char,
        len: usize,
        startpos: usize,
        endpos: usize,
        anchor: c_int,
        submatches: c_int,
        starts: *mut usize,
        ends: *mut usize,
    ) -> c_int;
    pub fn re2_oracle_replace(
        regex: *const Re2Oracle,
        text: *const c_char,
        len: usize,
        rewrite: *const c_char,
        rewrite_len: usize,
        out: *mut *mut c_char,
        out_len: *mut usize,
    ) -> c_int;
    pub fn re2_oracle_global_replace(
        regex: *const Re2Oracle,
        text: *const c_char,
        len: usize,
        rewrite: *const c_char,
        rewrite_len: usize,
        out: *mut *mut c_char,
        out_len: *mut usize,
    ) -> c_int;
    pub fn re2_oracle_extract(
        regex: *const Re2Oracle,
        text: *const c_char,
        len: usize,
        rewrite: *const c_char,
        rewrite_len: usize,
        out: *mut *mut c_char,
        out_len: *mut usize,
    ) -> c_int;
    pub fn re2_oracle_check_rewrite_string(
        regex: *const Re2Oracle,
        rewrite: *const c_char,
        rewrite_len: usize,
        error: *mut *mut c_char,
        error_len: *mut usize,
    ) -> c_int;
    pub fn re2_oracle_program_size(regex: *const Re2Oracle) -> c_int;
    pub fn re2_oracle_reverse_program_size(regex: *const Re2Oracle) -> c_int;
    pub fn re2_oracle_set_new(options: *const RawOptions, anchor: c_int) -> *mut Re2OracleSet;
    pub fn re2_oracle_set_free(set: *mut Re2OracleSet);
    pub fn re2_oracle_set_add(
        set: *mut Re2OracleSet,
        pattern: *const c_char,
        len: usize,
        error: *mut *mut c_char,
        error_len: *mut usize,
    ) -> c_int;
    pub fn re2_oracle_set_compile(set: *mut Re2OracleSet) -> c_int;
    pub fn re2_oracle_set_match(
        set: *const Re2OracleSet,
        text: *const c_char,
        len: usize,
        indexes: *mut *mut c_int,
        count: *mut usize,
        error_kind: *mut c_int,
    ) -> c_int;
}

pub fn bytes_ptr(bytes: &[u8]) -> *const c_char {
    bytes.as_ptr().cast()
}

/// Copies and releases a buffer the shim returned. A null buffer, which the
/// shim returns only when out of memory, is empty.
///
/// # Safety
///
/// `buffer` is null or a shim buffer of `len` bytes, not used again.
pub unsafe fn take_buffer(buffer: *mut c_char, len: usize) -> Vec<u8> {
    if buffer.is_null() {
        return Vec::new();
    }
    // SAFETY: the caller guarantees `len` bytes at `buffer`.
    let bytes = unsafe { slice::from_raw_parts(buffer.cast::<u8>(), len) }.to_vec();
    // SAFETY: shim-allocated, and the caller does not use it again.
    unsafe { re2_oracle_buffer_free(buffer) };
    bytes
}
