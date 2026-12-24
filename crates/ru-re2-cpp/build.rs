// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

fn main() {
    // Let dependents build the C++ wrapper with their own Abseil and flags.
    println!("cargo::metadata=root={}", env!("CARGO_MANIFEST_DIR"));
    println!("cargo::rerun-if-changed=build.rs");
}
