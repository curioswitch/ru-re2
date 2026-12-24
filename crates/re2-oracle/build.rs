// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! Fetch the pinned RE2 sources and build the C++ test shim.
//!
//! The `sources` feature downloads RE2. The `re2` feature also builds the
//! shim and its dependencies using the source lists in `filelists/`.
//! Archives are verified against their SHA-256 digests before extraction
//! into `third_party/`.
//!
//! With `RU_RE2_ORACLE_SYSTEM=1`, `pkg-config` supplies the library. The
//! pinned source files are still needed to read RE2's tests.

#[path = "../../tools/native_build.rs"]
mod native_build;

use std::env;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::SystemTime;

use sha2::{Digest, Sha256};

/// An upstream release archive, extracted into `third_party/<dir>`.
struct Release {
    dir: &'static str,
    url: &'static str,
    /// GitHub's digest for the release asset. For abseil this is also the
    /// digest in the Bazel Central Registry.
    sha256: &'static str,
    /// The top-level directory inside the archive.
    prefix: &'static str,
}

const RE2: Release = Release {
    dir: "re2",
    url: "https://github.com/google/re2/releases/download/2026-12-08/re2-2026-12-08.tar.gz",
    sha256: "d1f900f69d85bf46f5c3245b447d19f1830cc0d965bc8a5554545489d5244e0e",
    prefix: "re2-2026-12-08",
};

const ABSEIL: Release = Release {
    dir: "abseil-cpp",
    url: "https://github.com/abseil/abseil-cpp/releases/download/20260526.0/abseil-cpp-20260526.0.tar.gz",
    sha256: "6e1aee535473414164bf83e4ebc40240dec71a4701f8a642d906e95bea1aea0c",
    prefix: "abseil-cpp-20260526.0",
};

/// A file in each extracted release that holds its archive's SHA-256. A
/// missing or different stamp means a partial extraction or an older release,
/// which the script replaces.
const STAMP: &str = ".re2-oracle-sha256";

/// The pinned RE2 release's SONAME (`third_party/re2/CMakeLists.txt`).
/// RE2's pkg-config file reports it as the version, `<SONAME>.0.0`. Releases
/// that keep the ABI keep the same value, so it does not identify the release.
const RE2_SONAME: u32 = 11;

/// The directory of this crate.
fn manifest_dir() -> PathBuf {
    PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"))
}

fn rerun_if_changed(path: &Path) {
    println!("cargo::rerun-if-changed={}", path.display());
}

fn run(command: &mut Command, what: &str) {
    let status = command
        .status()
        .unwrap_or_else(|e| panic!("{what}: {command:?}: {e}"));
    assert!(status.success(), "{what}: {command:?}: {status}");
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut out, byte| {
        write!(out, "{byte:02x}").expect("writing to a String");
        out
    })
}

/// A directory removed when dropped, including when the build script panics.
struct TempDir(PathBuf);

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Whether `dir` holds the extracted `release`.
fn is_extracted(dir: &Path, release: &Release) -> bool {
    fs::read_to_string(dir.join(STAMP)).is_ok_and(|stamp| stamp == release.sha256)
}

/// Returns `third_party/<dir>`, downloading and extracting `release` there
/// unless it already is.
fn fetch(release: &Release) -> PathBuf {
    let third_party = manifest_dir().join("third_party");
    let dir = third_party.join(release.dir);
    // A missing stamp reruns this script, so deleting the directory refetches.
    rerun_if_changed(&dir.join(STAMP));
    if is_extracted(&dir, release) {
        return dir;
    }
    // Builds in separate target directories share the source tree. Only
    // one should populate it. A waiting build may find it ready to use.
    fs::create_dir_all(&third_party).unwrap_or_else(|e| panic!("{}: {e}", third_party.display()));
    let lock_path = third_party.join(format!(".{}.lock", release.dir));
    let mut lock = fslock::LockFile::open(&lock_path).expect("open source cache lock");
    lock.lock().expect("lock source cache");
    if is_extracted(&dir, release) {
        return dir;
    }
    let staging = TempDir(third_party.join(format!(".{}.tmp", release.dir)));
    let staging = &staging.0;
    let _ = fs::remove_dir_all(staging);
    fs::create_dir_all(staging).unwrap_or_else(|e| panic!("{}: {e}", staging.display()));

    let archive = staging.join("archive.tar.gz");
    let offline_help = format!(
        "without network access, extract {} into {} and write its SHA-256, {}, to {}",
        release.url,
        dir.display(),
        release.sha256,
        dir.join(STAMP).display(),
    );
    run(
        Command::new("curl")
            .args(["--fail", "--location", "--silent", "--show-error"])
            .args(["--retry", "3", "--output"])
            .arg(&archive)
            .arg(release.url),
        &format!("downloading {} ({offline_help})", release.url),
    );
    let bytes = fs::read(&archive).unwrap_or_else(|e| panic!("{}: {e}", archive.display()));
    let digest = hex(&Sha256::digest(&bytes));
    assert!(
        digest == release.sha256,
        "{}: SHA-256 is {digest}, expected {}",
        release.url,
        release.sha256
    );
    run(
        Command::new("tar")
            .arg("-xzf")
            .arg(&archive)
            .arg("-C")
            .arg(staging),
        "extracting",
    );

    let extracted = staging.join(release.prefix);
    let stamp = extracted.join(STAMP);
    fs::write(&stamp, release.sha256).unwrap_or_else(|e| panic!("{}: {e}", stamp.display()));
    // Cargo reruns this script for a watched file newer than its last run,
    // which a stamp written now would be, recompiling everything once more.
    fs::File::options()
        .write(true)
        .open(&stamp)
        .and_then(|file| file.set_modified(SystemTime::UNIX_EPOCH))
        .unwrap_or_else(|e| panic!("{}: {e}", stamp.display()));
    // Keep a stale installation intact until its replacement is ready.
    if let Err(e) = fs::rename(&dir, staging.join("previous"))
        && e.kind() != std::io::ErrorKind::NotFound
    {
        panic!("{}: {e}", dir.display());
    }
    fs::rename(&extracted, &dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display()));
    dir
}

/// Source files a library compiles, as paths relative to the crate root.
///
/// A `windows:`, `linux:` or `macos:` prefix marks a file that bazel adds
/// through a platform `select()`. The script compiles it only when the target
/// OS matches.
fn read_filelist(path: &Path) -> Vec<String> {
    let target_os = env::var("CARGO_CFG_TARGET_OS").expect("CARGO_CFG_TARGET_OS");
    rerun_if_changed(path);
    let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .filter_map(|line| match line.split_once(':') {
            Some((os, path)) if ["windows", "linux", "macos"].contains(&os) => {
                (os == target_os).then(|| path.to_owned())
            }
            _ => Some(line.to_owned()),
        })
        .collect()
}

/// A C++17 build over `files` with `includes`.
fn cxx_build(includes: &[PathBuf], files: impl IntoIterator<Item = PathBuf>) -> cc::Build {
    let mut build = cc::Build::new();
    // Debug info bloats target directory for no real benefit.
    build.cpp(true).std("c++17").warnings(false).debug(false);
    if build.get_compiler().is_like_msvc() {
        build.flag("/EHsc").flag("/utf-8").flag("/bigobj");
        build.define("NOMINMAX", None);
        build.define("WIN32_LEAN_AND_MEAN", None);
    } else {
        build.flag_if_supported("-fvisibility=hidden");
        build.flag_if_supported("-fvisibility-inlines-hidden");
    }
    if env::var_os("CARGO_FEATURE_NDEBUG").is_some() {
        build.define("NDEBUG", None);
    }
    build.includes(includes).files(files);
    build
}

/// A library over the files `filelists/<name>.txt` records.
fn filelist_build(name: &str, includes: &[PathBuf]) -> cc::Build {
    let root = manifest_dir();
    let files = read_filelist(&root.join(format!("filelists/{name}.txt")))
        .into_iter()
        .map(|file| root.join(file));
    cxx_build(includes, files)
}

fn shim_build(includes: &[PathBuf]) -> cc::Build {
    let shim = manifest_dir().join("shim");
    rerun_if_changed(&shim);
    let mut build = cxx_build(includes, [shim.join("re2_oracle.cc")]);
    build.include(shim);
    build
}

/// Gives dependents' build scripts the include paths as `DEP_RE2_INCLUDE`.
fn export_includes(includes: &[PathBuf]) {
    let includes = env::join_paths(includes).expect("include paths");
    println!("cargo::metadata=include={}", includes.display());
}

/// Links the system's RE2, found by pkg-config, under the shim.
fn link_system() {
    let (min, max) = (
        format!("{RE2_SONAME}.0.0"),
        format!("{}.0.0", RE2_SONAME + 1),
    );
    let probe = |cargo_metadata: bool| {
        pkg_config::Config::new()
            .range_version(min.as_str()..max.as_str())
            .cargo_metadata(cargo_metadata)
            .probe("re2")
            .unwrap_or_else(|e| panic!("RU_RE2_ORACLE_SYSTEM=1: {e}"))
    };
    let includes = probe(false).include_paths;
    export_includes(&includes);
    shim_build(&includes).compile("re2_oracle_shim");
    // After the shim's link directive, so that a static RE2 follows it.
    probe(true);
}

/// Compiles RE2 and abseil from their releases under the shim.
fn link_source(re2: PathBuf) {
    let absl = fetch(&ABSEIL);
    let includes = [re2, absl];
    export_includes(&includes);
    // Static archives must precede the archives they reference on the link
    // line, so compile (and therefore emit link directives) most-dependent
    // first.
    // Not `re2` or `absl`: a switch to RU_RE2_ORACLE_SYSTEM=1 reuses OUT_DIR,
    // where a stale `libre2.a` would shadow the system's `-lre2`.
    shim_build(&includes).compile("re2_oracle_shim");
    filelist_build("re2", &includes).compile("re2_oracle_re2");
    filelist_build("absl", &includes[1..]).compile("re2_oracle_absl");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        println!("cargo::rustc-link-lib=framework=CoreFoundation");
    }
}

fn main() {
    println!("cargo::rerun-if-env-changed=RU_RE2_ORACLE_SYSTEM");
    if env::var_os("CARGO_FEATURE_SOURCES").is_none() || native_build::skip() {
        return;
    }
    let re2 = fetch(&RE2);
    if env::var_os("CARGO_FEATURE_RE2").is_none() {
        return;
    }
    if env::var("RU_RE2_ORACLE_SYSTEM").as_deref() == Ok("1") {
        link_system();
    } else {
        link_source(re2);
    }
}
