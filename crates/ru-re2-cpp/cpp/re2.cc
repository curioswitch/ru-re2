// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

// Includes work from:
//
// Copyright 2003-2009 The RE2 Authors.  All Rights Reserved.
// Use of this source code is governed by a BSD-style
// license that can be found in the LICENSE file.

// RE2's re2/re2.cc implemented on ru-re2's C ABI, in the
// namespace that internal.h selects. This file has RE2::Options, the
// convenience functions, and the code that calls the C ABI to compile,
// match, and get group names and program sizes. rewrite.cc, set.cc and
// arg.cc have the rest.

#include <stddef.h>
#include <stdint.h>

#include <algorithm>
#include <map>
#include <string>
#include <vector>

#include "internal.h"

RU_RE2_NAMESPACE_BEGIN

using internal::Call;
using internal::CapiOptions;
using internal::String;
using internal::Unpoisoned;

// Keep group 0 and up to 16 arguments on the stack in Match and DoMatch.
constexpr int kStackGroups = 17;

RE2::Options::Options(RE2::CannedOptions opt) : Options() {
  if (opt == RE2::Latin1) encoding_ = EncodingLatin1;
  if (opt == RE2::POSIX) posix_syntax_ = longest_match_ = true;
  if (opt == RE2::Quiet) log_errors_ = false;
}

static std::string trunc(StringPiece pattern) {
  if (pattern.size() < 100)
    return std::string(pattern);
  return std::string(pattern.substr(0, 100)) + "...";
}

RE2::RE2(const char* pattern)
    : RE2(StringPiece(pattern == nullptr ? "" : pattern)) {}

RE2::RE2(const std::string& pattern) : RE2(StringPiece(pattern)) {}

RE2::RE2(StringPiece pattern) : RE2(pattern, DefaultOptions) {}

RE2::RE2(StringPiece pattern, const Options& options)
    : pattern_(pattern), options_(options) {
  const ru_re2_internal_options capi = CapiOptions(options_);
  RU_RE2_CHECK_INITIALIZED(pattern.data(), pattern.size());
  regex_.reset(
      Call(ru_re2_internal_compile, pattern.data(), pattern.size(), &capi));
  const ru_re2_internal_error error =
      Unpoisoned(Call(ru_re2_internal_error_info, regex_.get()));
  error_code_ = static_cast<ErrorCode>(error.code);
  if (ok()) {
    num_captures_ = Call(ru_re2_internal_num_captures, regex_.get());
    return;
  }
  num_captures_ = -1;
  error_ = String(error.message, error.message_len);
  error_arg_ = String(error.arg, error.arg_len);
  if (options_.log_errors()) {
    if (error_code_ == ErrorPatternTooLarge)
      RU_RE2_LOG(ERROR) << "Error compiling '" << trunc(pattern_) << "'";
    else
      RU_RE2_LOG(ERROR) << "Error parsing '" << trunc(pattern_) << "': "
                        << error_;
  }
}

void RE2::FreeRegex::operator()(ru_re2_internal_regex* regex) const {
  Call(ru_re2_internal_free, regex);
}

RE2::~RE2() = default;

int RE2::ProgramSize() const {
  return Call(ru_re2_internal_program_size, regex_.get());
}

int RE2::ReverseProgramSize() const {
  return Call(ru_re2_internal_reverse_program_size, regex_.get());
}

void RE2::InitGroupNames() const {
  std::call_once(group_names_once_, [this] {
    for (int i = 1; i <= num_captures_; i++) {
      size_t len;
      const char* name =
          Call(ru_re2_internal_group_name, regex_.get(), i, &len);
      if (name == NULL)
        continue;
      RU_RE2_UNPOISON(&len, sizeof len);
      const auto group = group_names_.emplace(i, String(name, len)).first;
      // This keeps the leftmost group of each name.
      named_groups_.emplace(group->second, i);
    }
  });
}

const std::map<std::string, int>& RE2::NamedCapturingGroups() const {
  InitGroupNames();
  return named_groups_;
}

const std::map<int, std::string>& RE2::CapturingGroupNames() const {
  InitGroupNames();
  return group_names_;
}

/***** Convenience interfaces *****/

bool RE2::FullMatchN(StringPiece text, const RE2& re,
                     const Arg* const args[], int n) {
  return re.DoMatch(text, ANCHOR_BOTH, NULL, args, n);
}

bool RE2::PartialMatchN(StringPiece text, const RE2& re,
                        const Arg* const args[], int n) {
  return re.DoMatch(text, UNANCHORED, NULL, args, n);
}

bool RE2::ConsumeN(StringPiece* input, const RE2& re,
                   const Arg* const args[], int n) {
  size_t consumed;
  if (!re.DoMatch(*input, ANCHOR_START, &consumed, args, n))
    return false;
  input->remove_prefix(consumed);
  return true;
}

bool RE2::FindAndConsumeN(StringPiece* input, const RE2& re,
                          const Arg* const args[], int n) {
  size_t consumed;
  if (!re.DoMatch(*input, UNANCHORED, &consumed, args, n))
    return false;
  input->remove_prefix(consumed);
  return true;
}

/***** Actual matching and rewriting code *****/

bool RE2::Match(StringPiece text,
                size_t startpos,
                size_t endpos,
                Anchor re_anchor,
                StringPiece* submatch,
                int nsubmatch) const {
  if (!ok()) {
    if (options_.log_errors())
      RU_RE2_LOG(ERROR) << "Invalid RE2: " << error_;
    return false;
  }

  if (startpos > endpos || endpos > text.size()) {
    if (options_.log_errors())
      RU_RE2_LOG(ERROR) << "RE2: invalid startpos, endpos pair. ["
                        << "startpos: " << startpos << ", "
                        << "endpos: " << endpos << ", "
                        << "text size: " << text.size() << "]";
    return false;
  }

  if (re_anchor != UNANCHORED && re_anchor != ANCHOR_START &&
      re_anchor != ANCHOR_BOTH) {
    RU_RE2_LOG(DFATAL) << "Unexpected re_anchor value: " << re_anchor;
    return false;
  }

  const int ncap = std::clamp(nsubmatch, 0, 1 + NumberOfCapturingGroups());
  size_t slots_storage[2 * kStackGroups];
  std::vector<size_t> slots_heap;
  size_t* slots = slots_storage;
  if (ncap > kStackGroups) {
    slots_heap.resize(2 * ncap);
    slots = slots_heap.data();
  }
  RU_RE2_CHECK_INITIALIZED(text.data() + startpos, endpos - startpos);
  if (!Call(ru_re2_internal_match, regex_.get(), text.data(), text.size(),
            startpos, endpos, re_anchor, slots, ncap))
    return false;
  RU_RE2_UNPOISON(slots, 2 * ncap * sizeof *slots);
  for (int i = 0; i < ncap; i++) {
    size_t start = slots[2 * i];
    submatch[i] = start == SIZE_MAX
                      ? StringPiece()
                      : StringPiece(text.data() + start, slots[2 * i + 1] - start);
  }

  // Zero submatches that don't exist in the regexp.
  for (int i = ncap; i < nsubmatch; i++)
    submatch[i] = StringPiece();
  return true;
}

// Internal matcher - like Match() but takes Args not string_views.
bool RE2::DoMatch(StringPiece text,
                  Anchor re_anchor,
                  size_t* consumed,
                  const Arg* const* args,
                  int n) const {
  if (!ok()) {
    if (options_.log_errors())
      RU_RE2_LOG(ERROR) << "Invalid RE2: " << error_;
    return false;
  }

  if (n < 0 || n > NumberOfCapturingGroups())
    return false;

  // Check arity before dropping ignored trailing captures. Consume still
  // needs the end of group 0 even when all arguments are ignored.
  if (args == nullptr) n = 0;
  while (n > 0 && (args[n - 1] == nullptr || args[n - 1]->IsIgnored())) --n;
  const int nvec = n == 0 && consumed == nullptr ? 0 : n + 1;

  StringPiece vec_storage[kStackGroups];
  std::vector<StringPiece> vec_heap;
  StringPiece* vec = vec_storage;
  if (nvec > kStackGroups) {
    vec_heap.resize(nvec);
    vec = vec_heap.data();
  }

  if (!Match(text, 0, text.size(), re_anchor, vec, nvec)) {
    return false;
  }

  if (consumed != NULL)
    *consumed = static_cast<size_t>(vec[0].data() + vec[0].size() - text.data());

  for (int i = 0; i < n; i++) {
    StringPiece s = vec[i + 1];
    if (args[i] != nullptr && !args[i]->Parse(s.data(), s.size())) {
      return false;
    }
  }

  return true;
}

RU_RE2_NAMESPACE_END
