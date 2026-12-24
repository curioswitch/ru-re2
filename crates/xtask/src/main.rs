// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! Development tasks. Run them with `cargo make`, since they expect to start in
//! the repository's root directory.

mod bazel;
mod test_cpp;

use std::env;
use std::error::Error;
use std::process::Command;

type Result<T = ()> = std::result::Result<T, Box<dyn Error>>;

fn main() -> Result {
    match env::args().nth(1).as_deref() {
        Some("bazel") => bazel::run(),
        Some("test-cpp") => test_cpp::run(),
        _ => Err("usage: xtask <bazel|test-cpp>".into()),
    }
}

/// Prints a command, runs it, and returns an error if it fails.
fn run(command: &mut Command) -> Result {
    eprintln!("== {command:?}");
    let status = command.status()?;
    if !status.success() {
        return Err(format!("{command:?}: {status}").into());
    }
    Ok(())
}
