// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! With the `libfuzzer` feature, compiles the C++ wrapper
//! (`crates/ru-re2-cpp/cpp`, namespace `ru_re2`) and `shim/cpp.cc`, which
//! `src/cpp.rs` calls. It uses the C++ flags that cargo-fuzz sets (CXXFLAGS).
//! The wrapper calls the C ABI that the `ru-re2-cpp` rlib exports. The
//! build is skipped under clippy, rust-analyzer and docs.rs, as it is in
//! `crates/re2-oracle`.

#[path = "../tools/native_build.rs"]
mod native_build;

use std::env;
use std::path::PathBuf;

fn main() {
    #[cfg(feature = "python")]
    pyo3_build_config::add_libpython_rpath_link_args();

    println!("cargo::rerun-if-changed=shim");
    if env::var_os("CARGO_FEATURE_LIBFUZZER").is_none() || native_build::skip() {
        return;
    }
    let binding =
        PathBuf::from(env::var_os("DEP_RU_RE2_CPP_ROOT").expect("ru-re2-cpp source root"));
    let cpp = binding.join("cpp");
    let include = binding.join("include");
    println!("cargo::rerun-if-changed={}", cpp.display());
    println!("cargo::rerun-if-changed={}", include.display());
    let mut build = cc::Build::new();
    build.cpp(true).std("c++17").warnings(false).debug(false);
    if build.get_compiler().is_like_msvc() {
        build.flag("/EHsc").flag("/utf-8");
    }
    let sources = ["re2.cc", "rewrite.cc", "set.cc", "arg.cc"].map(|file| cpp.join(file));
    build
        .include(include)
        .include(cpp)
        .files(sources)
        .file("shim/cpp.cc")
        .compile("ru_re2_fuzz_cpp");
}
