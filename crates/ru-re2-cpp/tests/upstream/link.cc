// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

// Links ru-re2 with another Rust static library, ../link/other.rs. Each has
// its own copy of Rust's std.

#include <cstddef>

#include "ru_re2/re2.h"

extern "C" size_t ru_re2_link_other(size_t n);

int main() {
  return ru_re2::RE2::FullMatch("ab", "a|ab") && ru_re2_link_other(3) == 3 ? 0 : 1;
}
