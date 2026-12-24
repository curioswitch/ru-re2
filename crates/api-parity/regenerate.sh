#!/usr/bin/env bash
# Copyright (c) CurioSwitch (oss@curioswitch.org)
# SPDX-License-Identifier: MIT

# Regenerates regex-1.13-api.txt, the list of regex 1.13's public items and
# trait impls. Review the diff and extend the consumer tests when upgrading.
#
# Usage: crates/api-parity/regenerate.sh [path/to/regex-1.13.x/src]
#
# The source directory defaults to the newest regex-1.13.* in the cargo
# registry. Fetch it with `cargo fetch` first if it is missing.

set -o errexit -o errtrace -o nounset -o pipefail

readonly script_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
readonly output="${script_dir}/regex-1.13-api.txt"

find_regex_source() {
  local found
  found="$(
    find "${HOME}/.cargo/registry/src" -maxdepth 2 -type d -name 'regex-1.13.*' \
      | sort -V | tail -n 1
  )" || return 1
  [[ -n "${found}" ]] || return 1
  printf '%s/src\n' "${found}"
}

# Prints the items of one regex source file. extract.awk documents the format.
# It reads the file twice: the first pass collects the type names and the
# second pass prints the items.
extract() {
  local file="$1"
  local module="$2"
  awk -v module="${module}" -f "${script_dir}/extract.awk" "${file}" "${file}"
}

main() {
  local source_dir="${1:-}"
  if [[ -z "${source_dir}" ]]; then
    source_dir="$(find_regex_source)" || {
      echo "regex 1.13 source not found in the cargo registry" >&2
      return 1
    }
  fi
  {
    extract "${source_dir}/regex/string.rs" string
    extract "${source_dir}/regex/bytes.rs" bytes
    extract "${source_dir}/regexset/string.rs" string
    extract "${source_dir}/regexset/bytes.rs" bytes
    extract "${source_dir}/builders.rs" string \
      | awk '/^(type|fn) (string|bytes)::(Regex|RegexSet)Builder/ \
          || /^impl (string|bytes) .* for (Regex|RegexSet)Builder$/'
    extract "${source_dir}/error.rs" common
    printf 'fn common::escape\n'
    printf 'macro string::regex\n'
    printf 'macro bytes::regex\n'
  } | LC_ALL=C sort -u > "${output}"
  echo "wrote $(wc -l < "${output}" | tr -d ' ') items to ${output}"
}

main "$@"
