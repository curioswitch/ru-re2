// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! Replaces RE2 with ru-re2 in a Bazel workspace, using the overrides from
//! README.md. Bazel commands that run in the workspace
//! afterwards use ru-re2.
//!
//! 1. Appends overrides for `re2` and `ru-re2` to `MODULE.bazel`.
//! 2. Checks the module graph. Both overrides must be active, and a direct
//!    `rules_rust` dependency must keep its version.
//! 3. Adds a direct dependency on `ru-re2`, which lets the workspace set
//!    `--@ru-re2//:rust_runtime`.
//!
//! Running it again only repeats the check.

mod graph;
mod module;

use std::env;
use std::error::Error;
use std::fs;
use std::path::Path;
use std::process::{Command, ExitCode, Stdio};

use serde_json::Value;

type Result<T = ()> = std::result::Result<T, Box<dyn Error>>;

fn main() -> ExitCode {
    let args: Vec<_> = env::args_os().skip(1).collect();
    let [workspace, checkout] = args.as_slice() else {
        eprintln!("usage: ru-re2-swap <workspace> <ru-re2 checkout>");
        return ExitCode::from(2);
    };
    match swap(Path::new(workspace), Path::new(checkout)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("ru-re2-swap: {error}");
            ExitCode::FAILURE
        }
    }
}

fn swap(workspace: &Path, checkout: &Path) -> Result {
    let overrides = [
        module::local_override("re2", &checkout.join("crates/ru-re2-cpp/compat/bazel"))?,
        module::local_override("ru-re2", checkout)?,
    ];
    let path = workspace.join("MODULE.bazel");
    let mut text =
        fs::read_to_string(&path).map_err(|error| format!("{}: {error}", path.display()))?;
    if module::add_overrides(&mut text, &overrides)? {
        fs::write(&path, &text)?;
    }

    let graph = module_graph(workspace)?;
    graph::check(&graph)?;
    // The workspace may already depend on ru-re2, perhaps under another name.
    if graph::direct(&graph, "ru-re2").is_none() {
        text.push_str("bazel_dep(name = \"ru-re2\")\n");
        fs::write(&path, &text)?;
    }
    println!("{} now uses ru-re2 as re2", path.display());
    Ok(())
}

/// Asks Bazel for the module graph, which includes dependencies declared in
/// included files. `--verbose` adds the requested version if it changed.
fn module_graph(workspace: &Path) -> Result<Value> {
    let output = Command::new("bazel")
        .args(["mod", "graph", "--output=json", "--verbose"])
        .current_dir(workspace)
        .stderr(Stdio::inherit())
        .output()
        .map_err(|error| format!("could not run bazel: {error}"))?;
    if !output.status.success() {
        return Err(format!("bazel mod graph: {}", output.status).into());
    }
    Ok(serde_json::from_slice(&output.stdout)?)
}
