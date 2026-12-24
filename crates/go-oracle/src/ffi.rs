// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! Declarations of `go/oracle.go`'s exports.

use std::ffi::{c_char, c_int, c_void};

pub const FLAG_FOLD_CASE: u32 = 1 << 0;
pub const FLAG_DOT_NL: u32 = 1 << 1;
pub const FLAG_LITERAL: u32 = 1 << 2;

pub const STATUS_ABSTAIN: c_int = -2;

unsafe extern "C" {
    pub fn go_oracle_new(
        pattern: *const c_char,
        pattern_len: usize,
        flags: u32,
        out: *mut usize,
        code: *mut *mut c_char,
        code_len: *mut usize,
        expr: *mut *mut c_char,
        expr_len: *mut usize,
    ) -> c_int;
    pub fn go_oracle_free(handle: usize);
    pub fn go_oracle_buffer_free(buffer: *mut c_void);
    pub fn go_oracle_number_of_capturing_groups(handle: usize) -> c_int;
    pub fn go_oracle_capturing_group_names(
        handle: usize,
        out: *mut *mut c_char,
        out_len: *mut usize,
    );
    pub fn go_oracle_match(
        handle: usize,
        text: *const c_char,
        text_len: usize,
        startpos: usize,
        endpos: usize,
        anchor: c_int,
        nspans: c_int,
        spans: *mut i64,
    ) -> c_int;
    pub fn go_oracle_find_all(
        handle: usize,
        text: *const c_char,
        text_len: usize,
        out: *mut *mut i64,
        count: *mut usize,
    );
    pub fn go_oracle_self_test() -> c_int;
    pub fn go_oracle_version(out: *mut *mut c_char, out_len: *mut usize);
    pub fn go_oracle_simple_fold(rune: i32) -> i32;
}

/// Copies and frees a buffer Go allocated.
///
/// # Safety
///
/// `buffer` holds `len` values allocated by Go with C malloc, not yet
/// freed.
pub unsafe fn take<T: Copy>(buffer: *mut T, len: usize) -> Vec<T> {
    // SAFETY: as the caller promises.
    let copied = unsafe { std::slice::from_raw_parts(buffer, len) }.to_vec();
    // SAFETY: allocated by Go's C.malloc; freed once, here.
    unsafe { go_oracle_buffer_free(buffer.cast()) };
    copied
}

/// A pointer for `bytes`, valid for zero bytes too.
pub fn ptr(bytes: &[u8]) -> *const c_char {
    bytes.as_ptr().cast()
}
