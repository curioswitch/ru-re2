// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

// Uses ru_re2::RE2 and the compat re2::RE2 from the installed packages in
// one binary and one translation unit. ABSL_CHECK checks that re2::re2 brings
// Abseil's libraries along, as RE2's own package does.

#include <string>

#include "absl/log/absl_check.h"
#include "re2/re2.h"
#include "re2/set.h"
#include "ru_re2/re2.h"

#if __has_include("ru_re2/capi.h") || defined(RU_RE2_INTERNAL_CAPI_H_)
#error "The installed C++ package must not expose the private C ABI"
#endif

int main() {
  int n = 0;
  if (!ru_re2::RE2::FullMatch("a42", "a(\\d+)", &n) || n != 42) return 1;
  std::string s = "yabba dabba doo";
  if (RE2::GlobalReplace(&s, "b+", "d") != 2 || s != "yada dada doo") return 2;
  RE2::Set set(RE2::DefaultOptions, RE2::UNANCHORED);
  if (set.Add("a", nullptr) != 0 || !set.Compile() || !set.Match("ba", nullptr)) return 3;
  ABSL_CHECK(!set.Match("b", nullptr));
  return 0;
}
