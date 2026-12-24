// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

// Includes work from:
//
// Copyright 2022 The RE2 Authors.  All Rights Reserved.
// Use of this source code is governed by a BSD-style
// license that can be found in the LICENSE file.

#ifndef RE2_STRINGPIECE_H_
#define RE2_STRINGPIECE_H_

#include "absl/strings/string_view.h"

namespace re2 {
inline namespace ru_re2_v0 {

// Keep the re2::StringPiece spelling for callers that include this header.
using StringPiece = absl::string_view;

}  // namespace ru_re2_v0
}  // namespace re2

#endif  // RE2_STRINGPIECE_H_
