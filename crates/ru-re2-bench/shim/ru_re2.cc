// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

#include "ru_re2/re2.h"

using ru_re2::RE2;
using ru_re2::StringPiece;

#define RU_RE2_BENCH_LIBRARY ru_re2_bench_ru_re2
#include "bench.inc"
