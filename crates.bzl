# Copyright (c) CurioSwitch (oss@curioswitch.org)
# SPDX-License-Identifier: MIT

"""The crates ru-re2 depends on, for Bazel, at Cargo.lock's versions."""

# Each crate's features and dependencies, as Cargo builds them for
# ru-re2-cpp (cargo tree -p ru-re2-cpp -e normal -f '{p} [{f}]').
UNICODE = ["unicode"] + ["unicode-" + name for name in ["age", "bool", "case", "gencat", "perl", "script", "segment"]]
PERF = ["perf-inline", "perf-literal"]
CRATES = {
    "memchr": (["alloc", "std"], []),
    "aho-corasick": (["perf-literal", "std"], ["memchr"]),
    "once_cell": (["alloc", "race"], []),
    "regex-syntax": (["std"] + UNICODE, []),
    "regex-automata": (
        ["alloc", "dfa-onepass", "hybrid", "meta", "nfa-backtrack", "nfa-pikevm", "nfa-thompson", "std", "syntax"] +
        ["perf-literal-multisubstring", "perf-literal-substring", "unicode-word-boundary"] + PERF + UNICODE,
        ["aho-corasick", "memchr", "regex-syntax"],
    ),
    "regex": (
        ["perf", "perf-backtrack", "perf-cache", "perf-dfa", "perf-onepass", "std"] + PERF + UNICODE,
        ["aho-corasick", "memchr", "regex-automata", "regex-syntax"],
    ),
}

def _crates_impl(rctx):
    # Cargo.lock's version and SHA-256 of each crate, which crates.io serves.
    locked = {}
    name, version = None, None
    for line in rctx.read(Label("//:Cargo.lock")).splitlines():
        if line.startswith("name = "):
            name = line[8:-1]
        elif line.startswith("version = "):
            version = line[11:-1]
        elif line.startswith("checksum = ") and name in CRATES:
            locked[name] = (name + "-" + version, line[12:-1])
    build = ['load("@rules_rust//rust:defs.bzl", "rust_library")']
    for name, (features, deps) in CRATES.items():
        directory, sha256 = locked[name]
        rctx.download_and_extract(
            "https://static.crates.io/crates/%s/%s.crate" % (name, directory),
            sha256 = sha256,
            type = "tar.gz",
        )
        build.append(RUST_LIBRARY.format(
            name = name,
            directory = directory,
            features = features,
            deps = [":" + dep for dep in deps],
        ))
    rctx.file("BUILD.bazel", "\n".join(build))

RUST_LIBRARY = """
rust_library(
    name = "{name}",
    srcs = glob(["{directory}/src/**/*.rs"]),
    crate_features = {features},
    edition = "2021",
    rustc_flags = ["--cap-lints=allow"],
    visibility = ["//visibility:public"],
    deps = {deps},
)
"""

crates = repository_rule(implementation = _crates_impl)
