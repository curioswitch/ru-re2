// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! Runs RE2's C++ tests and our link test with Bazel. The link test is skipped
//! on Windows.

use std::collections::BTreeSet;
use std::env;
use std::process::{Command, Stdio};

use crate::Result;

/// Links ru-re2 as an rlib and takes the Rust runtime from `//link:runtime`,
/// instead of using a static library with the runtime built in.
const RLIB: &str = "--@ru-re2//:rust_runtime=//link:runtime";
/// Envoy links statically, so test that too. On Linux, Bazel links tests
/// dynamically unless told otherwise.
const STATIC: &str = "--dynamic_mode=off";

pub fn run() -> Result {
    let tests = Workspace("crates/ru-re2-cpp/tests");
    // Test with both the platform's default linker and lld.
    let linkers = match env::consts::OS {
        "linux" => [
            // When lld is installed, Bazel passes --start-lib even to GNU ld,
            // which doesn't support it.
            vec![
                "--linkopt=-fuse-ld=bfd".into(),
                "--features=-supports_start_end_lib".into(),
            ],
            vec!["--linkopt=-fuse-ld=lld".into()],
        ],
        "macos" => {
            let lld = env::var("RU_RE2_LLD")
                .unwrap_or_else(|_| "/opt/homebrew/opt/lld@22/bin/ld64.lld".into());
            [vec![], vec![format!("--linkopt=--ld-path={lld}")]]
        }
        _ => return crate::run(&mut tests.bazel(&["test", "//upstream"])),
    };

    // Building the root module on its own checks that it works with the oldest
    // dependency versions we allow.
    crate::run(&mut Workspace(".").bazel(&["build", "--symlink_prefix=/", "//:all"]))?;
    check_modules(&tests)?;
    for linker in &linkers {
        crate::run(tests.bazel(&["test", "//..."]).args(linker))?;
        crate::run(tests.bazel(&["test", "//...", RLIB, STATIC]).args(linker))?;
        check_link_needs_runtime(&tests, linker)?;
    }
    if cfg!(target_os = "linux") {
        // The README tells users to set this flag when linking dynamically.
        let shim =
            "--@rules_rust//rust/settings:default_allocator_library=@rules_rust//ffi/cc/empty";
        crate::run(
            tests
                .bazel(&["test", "//...", RLIB, shim])
                .args(&linkers[0]),
        )?;
    }
    check_runtime_is_last(&tests)
}

/// Checks that ru-re2 has replaced RE2 in the module graph, and that the tests
/// use the `rules_rust` version they ask for.
fn check_modules(tests: &Workspace) -> Result {
    let graph = stdout(&mut tests.bazel(&["mod", "graph"]))?;
    let modules: BTreeSet<&str> = graph
        .split_whitespace()
        .map(|word| word.trim_start_matches(|c: char| !c.is_ascii_alphanumeric()))
        .filter(|word| {
            ["re2@", "ru-re2@", "rules_rust@"]
                .iter()
                .any(|name| word.starts_with(name))
        })
        .collect();
    if modules != BTreeSet::from(["re2@_", "ru-re2@_", "rules_rust@0.76.0"]) {
        return Err(format!("unexpected modules: {modules:?}").into());
    }
    Ok(())
}

/// Checks that the link test fails to link without the Rust runtime. If it
/// links anyway, the allocator functions are coming from somewhere else and the
/// test proves nothing.
fn check_link_needs_runtime(tests: &Workspace, linker: &[String]) -> Result {
    let no_runtime = "--@ru-re2//:rust_runtime=@abseil-cpp//absl/base";
    let mut command = tests.bazel(&["build", "//link:link_test", no_runtime, STATIC]);
    command.args(linker);
    eprintln!("== {command:?} (must fail)");
    let output = command.output()?;
    if output.status.success() {
        return Err("link_test linked without a Rust runtime".into());
    }
    let stderr = String::from_utf8_lossy(&output.stderr);
    if !stderr.contains("__rust_alloc") {
        return Err(format!("link_test failed for another reason:\n{stderr}").into());
    }
    Ok(())
}

/// Checks that the runtime comes after ru-re2 on the linker command line. GNU
/// ld reads libraries in order, so a library has to come after the ones that
/// use it.
fn check_runtime_is_last(tests: &Workspace) -> Result {
    let query = r#"mnemonic("CppLink", kind(cc_test, //...))"#;
    let actions = stdout(&mut tests.bazel(&["aquery", query, RLIB, STATIC, "--output=text"]))?;
    let mut actions = actions
        .split("\n\n")
        .filter(|action| !action.trim().is_empty())
        .peekable();
    if actions.peek().is_none() {
        return Err("found no link actions".into());
    }
    for action in actions {
        let words: Vec<&str> = action.split_whitespace().collect();
        let last = |name: &str| {
            words.iter().rposition(|word| {
                word.strip_suffix(".a")
                    .is_some_and(|path| path.contains(name))
            })
        };
        let in_order = last("/ru-re2+")
            .zip(last("/libruntime"))
            .is_some_and(|(ru_re2, runtime)| ru_re2 < runtime);
        if !in_order {
            return Err(format!("ru-re2 does not come before the runtime in:\n{action}").into());
        }
    }
    Ok(())
}

/// Runs a command and returns its output.
fn stdout(command: &mut Command) -> Result<String> {
    eprintln!("== {command:?}");
    let output = command.stderr(Stdio::inherit()).output()?;
    if !output.status.success() {
        return Err(format!("{command:?}: {}", output.status).into());
    }
    Ok(String::from_utf8(output.stdout)?)
}

/// A directory to run Bazel in. Dropping it stops the Bazel server.
struct Workspace(&'static str);

impl Workspace {
    fn bazel(&self, args: &[&str]) -> Command {
        let mut command = Command::new("bazel");
        command.args(args).current_dir(self.0);
        command
    }
}

impl Drop for Workspace {
    fn drop(&mut self) {
        let _ = crate::run(&mut self.bazel(&["shutdown"]));
    }
}
