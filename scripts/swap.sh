#!/usr/bin/env bash

# Replaces RE2 with ru-re2 in a Bazel workspace, using the local_path_overrides
# from README.md, and then runs Bazel there (DESIGN.md section 8.4). The `swap`
# CI workflow uses it, and so can you.
#
#   scripts/swap.sh <workspace> <bazel command> [args...]
#
# The script does these steps:
#
# 1. Appends overrides for re2 (this checkout's crates/ru-re2-cpp/compat/bazel)
#    and for ru-re2 (this checkout) to <workspace>/MODULE.bazel. It does this
#    once.
# 2. Checks the resolved module graph with jq. Both overrides must be
#    active and a direct rules_rust dependency must keep its version.
# 3. Adds a direct dependency on ru-re2 if --@ru-re2//:rust_runtime needs it.
# 4. Runs `bazel <command> [args...]`.
#
# Diagnostics go to stderr, so the output of
# `scripts/swap.sh <workspace> cquery ...` can be used as input to a test run.

set -euo pipefail

if [[ $# -lt 2 || ! -f "$1/MODULE.bazel" ]]; then
  echo "Usage: $0 <workspace with MODULE.bazel> <bazel command> [args...]" >&2
  exit 2
fi
command -v jq >/dev/null || { echo "swap: jq is required" >&2; exit 1; }
DIR="$(CDPATH= cd "$(dirname "$0")/.." && pwd -P)"
CDPATH= cd -- "$1"
shift

compat="local_path_override(module_name = \"re2\", path = \"${DIR}/crates/ru-re2-cpp/compat/bazel\")"
library="local_path_override(module_name = \"ru-re2\", path = \"${DIR}\")"
if grep -q '^# ru-re2 swap' MODULE.bazel; then
  if ! grep -Fxq "$compat" MODULE.bazel || ! grep -Fxq "$library" MODULE.bazel; then
    echo "swap: existing overrides do not point at $DIR" >&2
    exit 1
  fi
else
  printf '\n# ru-re2 swap (scripts/swap.sh)\n%s\n%s\n' "$compat" "$library" >> MODULE.bazel
fi
# Use Bazel's view of direct dependencies, including aliases and declarations
# from included files. --verbose records the requested version if it changed.
graph="$(bazel mod graph --output=json --verbose)"
jq -er '
  def selected($name): [.. | objects | select(.name == $name) | .key] | unique;
  (selected("re2") + selected("ru-re2")) as $re2 |
  if $re2 != ["re2@_", "ru-re2@_"] then
    error("swap: expected only re2@_ and ru-re2@_, found \($re2)")
  else
    "swap: modules: \($re2 | join(" "))"
  end,
  ((.dependencies[] | select(.name == "rules_rust") | .originalVersion // .version) as $rust |
    if selected("rules_rust") != ["rules_rust@\($rust)"] then
      error("swap: expected only rules_rust@\($rust)")
    else empty end)
' <<<"$graph" >&2

for arg in "$@"; do
  [[ "$arg" == --@ru-re2//:rust_runtime=* ]] || continue
  # The flag needs the module to be visible under this exact name.
  direct="$(jq -r '
    .dependencies[] | select(.name == "ru-re2" or .apparentName == "ru-re2") |
    [.name, .apparentName] | join(" ")
  ' <<<"$graph")"
  case "$direct" in
    "") echo 'bazel_dep(name = "ru-re2", version = "0.1.0")' >> MODULE.bazel ;;
    "ru-re2 ru-re2") ;;
    *) echo "swap: the runtime flag requires ru-re2 without an alias" >&2; exit 1 ;;
  esac
  break
done

exec bazel "$@"
