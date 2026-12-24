// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

// Use ru_re2::RE2 with std::string_view and no Abseil dependency.
// Link the CMake target ru_re2::ru_re2. For code that uses re2::RE2,
// include the compatibility header re2/re2.h instead.

#ifndef RU_RE2_RE2_H_
#define RU_RE2_RE2_H_

#include <string_view>

namespace ru_re2 {
using StringPiece = std::string_view;
}  // namespace ru_re2

#define RU_RE2_NAMESPACE_BEGIN namespace ru_re2 {
#define RU_RE2_NAMESPACE_END }
#include "ru_re2/re2.inc"
#undef RU_RE2_NAMESPACE_BEGIN
#undef RU_RE2_NAMESPACE_END

#endif  // RU_RE2_RE2_H_
