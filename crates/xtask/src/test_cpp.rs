// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! Checks that the C++ header compiles without warnings, then builds the C++
//! library with `CMake` and runs RE2's C++ tests and the install test.

use std::env;
use std::path::PathBuf;
use std::process::Command;

use crate::Result;

pub fn run() -> Result {
    crate::run(Command::new("c++").args([
        "-std=c++17",
        "-Wall",
        "-Wextra",
        "-Werror",
        "-pedantic",
        "-Icrates/ru-re2-cpp/include",
        "-fsyntax-only",
        "-xc++",
        "crates/ru-re2-cpp/include/ru_re2/re2.h",
    ]))?;

    let target = env::var_os("CARGO_TARGET_DIR").unwrap_or_else(|| "target".into());
    let build = PathBuf::from(target).join("cmake");
    crate::run(
        Command::new("cmake")
            .args(["-S", ".", "-B"])
            .arg(&build)
            .args([
                "-DCMAKE_BUILD_TYPE=Release",
                "-DRU_RE2_BUILD_TESTS=ON",
                "-DRU_RE2_INSTALL_RE2_COMPAT=ON",
            ]),
    )?;
    crate::run(Command::new("cmake").arg("--build").arg(&build).args([
        "--config",
        "Release",
        "--parallel",
    ]))?;
    crate::run(Command::new("ctest").arg("--test-dir").arg(&build).args([
        "-C",
        "Release",
        "--output-on-failure",
        "--parallel",
        "8",
    ]))
}
