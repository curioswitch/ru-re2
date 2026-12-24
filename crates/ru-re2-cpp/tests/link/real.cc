// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

// Real RE2's re2::RE2, used by the link test (main.cc).

#include "re2/re2.h"

bool RealRe2Works() {
  RE2 any_byte("a\\C");
  return any_byte.ok() && RE2::FullMatch("ab", any_byte);
}
