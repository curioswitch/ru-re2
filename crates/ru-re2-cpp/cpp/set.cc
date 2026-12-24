// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

// Includes work from:
//
// Copyright 2003-2009 The RE2 Authors.  All Rights Reserved.
// Use of this source code is governed by a BSD-style
// license that can be found in the LICENSE file.

// RE2's re2/set.cc implemented on ru-re2's C ABI.

#include <stddef.h>

#include <algorithm>
#include <string>
#include <utility>
#include <vector>

#include "internal.h"

RU_RE2_NAMESPACE_BEGIN

using internal::Call;
using internal::CapiOptions;
using internal::String;
using internal::Unpoisoned;

/***** RE2::Set *****/

RE2::Set::Set(const RE2::Options& options, RE2::Anchor anchor)
    : options_(options), anchor_(anchor) {
  options_.set_never_capture(true);
}

void RE2::Set::FreeSet::operator()(ru_re2_internal_set* set) const {
  Call(ru_re2_internal_set_free, set);
}

RE2::Set::~Set() = default;

RE2::Set::Set(Set&& other) {
  *this = std::move(other);
}

RE2::Set& RE2::Set::operator=(Set&& other) {
  if (this == &other) return *this;
  options_ = other.options_;
  anchor_ = other.anchor_;
  set_ = std::move(other.set_);
  compiled_ = std::exchange(other.compiled_, false);
  size_ = std::exchange(other.size_, 0);
  return *this;
}

// A moved-from Set is an empty, reusable builder with the same options.
// Allocate its replacement only if it is used again.
ru_re2_internal_set* RE2::Set::GetOrCreate() {
  if (!set_) {
    const ru_re2_internal_options capi = CapiOptions(options_);
    set_.reset(Call(ru_re2_internal_set_new, &capi, anchor_));
  }
  return set_.get();
}

int RE2::Set::Size() const {
  return size_;
}

int RE2::Set::Add(StringPiece pattern, std::string* error) {
  if (compiled_) {
    RU_RE2_LOG(DFATAL) << "RE2::Set::Add() called after compiling";
    return -1;
  }

  RU_RE2_CHECK_INITIALIZED(pattern.data(), pattern.size());
  int n = Call(ru_re2_internal_set_add, GetOrCreate(), pattern.data(),
               pattern.size());
  if (n < 0) {
    const ru_re2_internal_error status =
        Unpoisoned(Call(ru_re2_internal_set_error, set_.get()));
    std::string text = String(status.message, status.message_len);
    if (options_.log_errors())
      RU_RE2_LOG(ERROR) << "Error parsing '" << pattern << "': " << text;
    if (error != NULL)
      *error = std::move(text);
    return -1;
  }
  size_ = n + 1;
  return n;
}

bool RE2::Set::Compile() {
  if (compiled_) {
    RU_RE2_LOG(DFATAL) << "RE2::Set::Compile() called more than once";
    return false;
  }
  compiled_ = true;
  return Call(ru_re2_internal_set_compile, GetOrCreate());
}

bool RE2::Set::Match(StringPiece text, std::vector<int>* v) const {
  return Match(text, v, NULL);
}

bool RE2::Set::Match(StringPiece text, std::vector<int>* v,
                     ErrorInfo* error_info) const {
  if (!compiled_) {
    if (error_info != NULL)
      error_info->kind = kNotCompiled;
    RU_RE2_LOG(DFATAL) << "RE2::Set::Match() called before compiling";
    return false;
  }
  RU_RE2_CHECK_INITIALIZED(text.data(), text.size());
  int count;
  if (v == NULL) {
    count = Call(ru_re2_internal_set_match, set_.get(), text.data(),
                 text.size(), NULL, 0);
  } else {
    v->resize(size_);
    count = Call(ru_re2_internal_set_match, set_.get(), text.data(),
                 text.size(), v->data(), v->size());
    v->resize(std::max(count, 0));
    RU_RE2_UNPOISON(v->data(), v->size() * sizeof(int));
  }
  if (error_info != NULL)
    error_info->kind = count >= 0    ? kNoError
                       : count == -1 ? kNotCompiled
                                     : kInconsistent;
  return count > 0;
}

RU_RE2_NAMESPACE_END
