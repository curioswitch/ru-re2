// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! Shared by the two oracles and the fuzz harness. Clippy, rust-analyzer
//! and docs.rs need the declarations, but never link the native archives.

use std::env;

pub fn skip() -> bool {
    for var in [
        "CLIPPY_ARGS",
        "DOCS_RS",
        "RA_RUSTC_WRAPPER",
        "RUSTC_WRAPPER",
        "RUSTC_WORKSPACE_WRAPPER",
    ] {
        println!("cargo::rerun-if-env-changed={var}");
    }
    let wraps_rust_analyzer = |var: &str| {
        env::var_os(var).is_some_and(|wrapper| wrapper.to_string_lossy().contains("rust-analyzer"))
    };
    env::var_os("CLIPPY_ARGS").is_some()
        || env::var_os("DOCS_RS").is_some()
        || env::var_os("RA_RUSTC_WRAPPER").is_some()
        || wraps_rust_analyzer("RUSTC_WRAPPER")
        || wraps_rust_analyzer("RUSTC_WORKSPACE_WRAPPER")
}
