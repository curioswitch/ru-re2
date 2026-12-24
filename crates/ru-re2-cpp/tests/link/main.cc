// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

// Main of the link test (BUILD.bazel). One binary contains the compat
// re2::RE2, real RE2's RE2 (real.cc) and other Rust code (other.rs).

#include <cstddef>
#include <cstdio>
#include <type_traits>

#include "re2/re2.h"

static_assert(std::is_same_v<re2::RE2, re2::ru_re2_v0::RE2>,
              "re2/re2.h is not ru-re2's");

bool RealRe2Works();
extern "C" size_t ru_re2_link_other(size_t n);

int main() {
  // ru-re2 rejects \C in UTF-8 and RE2 accepts it, so
  // this tells the two apart.
  bool compat = !RE2("\\C", RE2::Quiet).ok() && RE2::FullMatch("ab", "a|ab");
  bool real = RealRe2Works();
  bool other = ru_re2_link_other(3) == 3;
  std::printf("compat %d, real %d, other %d\n", compat, real, other);
  return compat && real && other ? 0 : 1;
}
