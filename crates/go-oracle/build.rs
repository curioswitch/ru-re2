// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! Builds go/ as a C archive with the `go` feature.
//!
//! The `GO` environment variable names the go command (default `go`). The
//! toolchain must be a local Go 1.27 (`GO_VERSION`). Go's answers change with
//! its Unicode tables and its regexp, and go/find.go links an unexported
//! search whose name and signature are Go 1.27's.
//!
//! The script reruns when the toolchain may have changed
//! (`rerun_on_toolchain`).

#[path = "../../tools/native_build.rs"]
mod native_build;

use std::env;
use std::path::PathBuf;
use std::process::Command;

/// The Go release whose regexp the oracle uses. `go env GOVERSION` must report
/// this release or one of its patch releases.
const GO_VERSION: &str = "go1.27";

/// Returns the `go` command with the environment every call here uses. It
/// uses the local toolchain and never downloads the one named by go.mod's `go`
/// line. It drops the caller's Go and cgo flags, because a fuzz build's
/// sanitizer flags are meant for RE2's C++.
fn go_command(go: &str) -> Command {
    let mut command = Command::new(go);
    command
        .env("GOTOOLCHAIN", "local")
        .env_remove("GOFLAGS")
        .env_remove("CGO_CFLAGS")
        .env_remove("CGO_LDFLAGS");
    command
}

/// Makes cargo rerun this script, and so rebuild the archive, when the Go
/// toolchain may have changed. It watches:
///
/// - `PATH` and `GOROOT`, which choose the `go` command and the standard
///   library it builds.
/// - The command found and the file its symlinks lead to.
/// - `$GOROOT/VERSION`.
///
/// A patch release of Go 1.27 passes the version check but brings its own
/// regexp and tables.
fn rerun_on_toolchain(go: &str) {
    println!("cargo::rerun-if-env-changed=PATH");
    println!("cargo::rerun-if-env-changed=GOROOT");
    let found = if go.contains(std::path::MAIN_SEPARATOR) {
        Some(PathBuf::from(go))
    } else {
        env::var_os("PATH").and_then(|path| {
            env::split_paths(&path)
                .map(|dir| dir.join(go))
                .find(|candidate| candidate.is_file())
        })
    };
    if let Some(found) = found {
        println!("cargo::rerun-if-changed={}", found.display());
        if let Ok(target) = std::fs::canonicalize(&found) {
            println!("cargo::rerun-if-changed={}", target.display());
        }
    }
    let goroot = go_command(go)
        .args(["env", "GOROOT"])
        .output()
        .unwrap_or_else(|e| panic!("{go} env GOROOT: {e} (install Go {GO_VERSION} or set GO)"));
    let goroot = String::from_utf8_lossy(&goroot.stdout).trim().to_owned();
    if !goroot.is_empty() {
        let version = PathBuf::from(goroot).join("VERSION");
        println!("cargo::rerun-if-changed={}", version.display());
    }
}

fn main() {
    println!("cargo::rerun-if-env-changed=GO");
    println!("cargo::rerun-if-env-changed=CC");
    if env::var_os("CARGO_FEATURE_GO").is_none() || native_build::skip() {
        return;
    }
    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let source = manifest.join("go");
    println!("cargo::rerun-if-changed={}", source.display());
    let out = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    let go = env::var("GO").unwrap_or_else(|_| "go".to_owned());
    rerun_on_toolchain(&go);

    let version = go_command(&go)
        .args(["env", "GOVERSION"])
        .output()
        .unwrap_or_else(|e| panic!("{go} env GOVERSION: {e} (install Go {GO_VERSION} or set GO)"));
    let version = String::from_utf8_lossy(&version.stdout).trim().to_owned();
    assert!(
        version == GO_VERSION || version.starts_with(&format!("{GO_VERSION}.")),
        "go-oracle needs {GO_VERSION}.x, {go} is {version:?}"
    );

    let archive = out.join("libgo_oracle.a");
    let status = go_command(&go)
        .args(["build", "-buildmode=c-archive", "-trimpath", "-o"])
        .arg(&archive)
        .arg(".")
        .current_dir(&source)
        .env("CGO_ENABLED", "1")
        .status()
        .unwrap_or_else(|e| panic!("{go} build: {e}"));
    assert!(
        status.success(),
        "{go} build -buildmode=c-archive: {status}"
    );

    println!("cargo::rustc-link-search=native={}", out.display());
    println!("cargo::rustc-link-lib=static=go_oracle");
}
