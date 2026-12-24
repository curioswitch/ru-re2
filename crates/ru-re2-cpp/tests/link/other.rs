// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! Other Rust code for the link test. It is built either as a static library
//! with its own std or as an rlib that uses the runtime (BUILD.bazel).

#[no_mangle]
pub extern "C" fn ru_re2_link_other(n: usize) -> usize {
    vec![1u8; n].len()
}
