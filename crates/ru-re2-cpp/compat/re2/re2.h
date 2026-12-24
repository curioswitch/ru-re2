// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

// Includes work from:
//
// Copyright 2003-2009 The RE2 Authors.  All Rights Reserved.
// Use of this source code is governed by a BSD-style
// license that can be found in the LICENSE file.

// Use re2::RE2 with the ru-re2 implementation. The inline namespace
// ru_re2_v0 keeps its linker symbols distinct from upstream RE2. The two
// types cannot be passed interchangeably across a function boundary.
// Build with RU_RE2_INSTALL_RE2_COMPAT=ON and link re2::re2.

#ifndef RE2_RE2_H_
#define RE2_RE2_H_

#include "re2/stringpiece.h"

#define RU_RE2_NAMESPACE_BEGIN namespace re2 { inline namespace ru_re2_v0 {
#define RU_RE2_NAMESPACE_END } }
#include "ru_re2/re2.inc"
#undef RU_RE2_NAMESPACE_BEGIN
#undef RU_RE2_NAMESPACE_END

using re2::RE2;
using re2::LazyRE2;

#endif  // RE2_RE2_H_
