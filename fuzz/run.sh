#!/usr/bin/env bash
# Copyright (c) CurioSwitch (oss@curioswitch.org)
# SPDX-License-Identifier: MIT

# Run one target with its own dependencies and sanitizer settings.
set -euo pipefail
action=$1
target=$2
shift 2
# Crash reports need the symbols that the release profile strips.
export CARGO_PROFILE_RELEASE_STRIP=none
# On Linux, fat LTO drops coverage symbols that AddressSanitizer refers to, so
# the targets don't link.
export CARGO_PROFILE_RELEASE_LTO=false
# Prebuilt cargo-fuzz can default to musl rather than the host triple.
triple="$(rustc +nightly -vV | sed -n 's/^host: //p')"
if [[ $target != python ]]; then
  exec cargo +nightly fuzz "$action" --target "$triple" --features libfuzzer "$target" "$@"
fi

# The C++ coverage flags are for the native oracles. Leave libFuzzer itself
# uninstrumented when only building the Python target.
unset CFLAGS CXXFLAGS
# Use the pinned google-re2 wheel without installing a second copy of ru_re2.
export UV_PROJECT_ENVIRONMENT="$PWD/target/fuzz-python"
uv sync --locked --project crates/ru-re2-python --only-group bench --no-build-package google-re2
export PYO3_PYTHON="$UV_PROJECT_ENVIRONMENT/bin/python"
PYTHONHOME="$("$PYO3_PYTHON" -c 'import sys; print(sys.base_prefix)')"
site="$("$PYO3_PYTHON" -c 'import sysconfig; print(sysconfig.get_path("platlib"))')"
export PYTHONHOME PYTHONPATH="$PWD/crates/ru-re2-python:$site"
export PYTHONMALLOC=malloc PYTHONDONTWRITEBYTECODE=1
# The embedded interpreter lives for the entire fuzzing process.
export ASAN_OPTIONS="detect_leaks=0${ASAN_OPTIONS:+:${ASAN_OPTIONS}}"
if [[ $action == run || $action == cmin ]]; then
  set -- "$@" -detect_leaks=0
fi
exec cargo +nightly fuzz "$action" --target "$triple" --features python python "$@"
