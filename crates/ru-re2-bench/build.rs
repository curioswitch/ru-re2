// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! Compiles `shim/bench.inc` once against RE2 and once against the C++
//! binding, with the same flags.

#[path = "../../tools/native_build.rs"]
mod native_build;

use std::env;
use std::path::PathBuf;

fn cxx_build() -> cc::Build {
    let mut build = cc::Build::new();
    build.cpp(true).std("c++17").warnings(false).debug(false);
    build.define("NDEBUG", None);
    if build.get_compiler().is_like_msvc() {
        build.flag("/EHsc").flag("/utf-8");
        build.define("NOMINMAX", None);
    }
    build
}

fn main() {
    println!("cargo::rerun-if-changed=shim");
    if env::var_os("CARGO_FEATURE_RE2").is_none() || native_build::skip() {
        return;
    }

    let re2 = env::var_os("DEP_RE2_INCLUDE").expect("RE2 include paths");
    cxx_build()
        .includes(env::split_paths(&re2))
        .file("shim/re2.cc")
        .compile("ru_re2_bench_re2");

    let binding =
        PathBuf::from(env::var_os("DEP_RU_RE2_CPP_ROOT").expect("ru-re2-cpp source root"));
    let cpp = binding.join("cpp");
    let include = binding.join("include");
    println!("cargo::rerun-if-changed={}", cpp.display());
    println!("cargo::rerun-if-changed={}", include.display());
    cxx_build()
        .include(include)
        .include(&cpp)
        .file("shim/ru_re2.cc")
        .files(["re2.cc", "rewrite.cc", "set.cc", "arg.cc"].map(|file| cpp.join(file)))
        .compile("ru_re2_bench_ru_re2");
}
