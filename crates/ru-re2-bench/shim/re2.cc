// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

#include "re2/re2.h"

#include "absl/strings/string_view.h"
#include "re2/set.h"

using StringPiece = absl::string_view;

#define RU_RE2_BENCH_LIBRARY ru_re2_bench_re2
#include "bench.inc"
