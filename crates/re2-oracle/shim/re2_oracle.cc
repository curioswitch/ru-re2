// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

#include "re2_oracle.h"

#include <cstdint>
#include <cstdlib>
#include <cstring>
#include <memory>
#include <new>
#include <string>
#include <vector>

#include "absl/strings/string_view.h"
#include "re2/re2.h"
#include "re2/set.h"

namespace {

RE2::Options ToRe2Options(const re2_oracle_options* options) {
  RE2::Options result;
  result.set_log_errors(false);
  if (options == nullptr) {
    return result;
  }
  result.set_case_sensitive(options->case_sensitive != 0);
  result.set_dot_nl(options->dot_nl != 0);
  result.set_never_nl(options->never_nl != 0);
  result.set_never_capture(options->never_capture != 0);
  result.set_literal(options->literal != 0);
  result.set_posix_syntax(options->posix_syntax != 0);
  result.set_longest_match(options->longest_match != 0);
  result.set_perl_classes(options->perl_classes != 0);
  result.set_word_boundary(options->word_boundary != 0);
  result.set_one_line(options->one_line != 0);
  if (options->latin1 != 0) {
    result.set_encoding(RE2::Options::EncodingLatin1);
  }
  if (options->has_max_mem != 0) {
    result.set_max_mem(options->max_mem);
  }
  return result;
}

// A null pointer is valid for an empty view.
absl::string_view View(const char* data, size_t len) {
  return absl::string_view(data == nullptr ? "" : data, len);
}

// Copies `bytes` into a malloc'd buffer with a trailing NUL. Returns false
// when out of memory.
bool Copy(const std::string& bytes, char** out, size_t* out_len) {
  char* copy = static_cast<char*>(std::malloc(bytes.size() + 1));
  if (copy == nullptr) {
    return false;
  }
  if (!bytes.empty()) {
    std::memcpy(copy, bytes.data(), bytes.size());
  }
  copy[bytes.size()] = '\0';
  *out = copy;
  *out_len = bytes.size();
  return true;
}

RE2::Anchor ToAnchor(int anchor) {
  switch (anchor) {
    case RE2_ORACLE_ANCHOR_START:
      return RE2::ANCHOR_START;
    case RE2_ORACLE_ANCHOR_BOTH:
      return RE2::ANCHOR_BOTH;
    default:
      return RE2::UNANCHORED;
  }
}

}  // namespace

struct re2_oracle {
  re2_oracle(absl::string_view pattern, const RE2::Options& options)
      : re(pattern, options) {}

  RE2 re;
};

struct re2_oracle_set {
  re2_oracle_set(const RE2::Options& options, RE2::Anchor anchor)
      : set(options, anchor) {}

  RE2::Set set;
};

extern "C" {

void re2_oracle_buffer_free(char* buffer) RE2_ORACLE_NOEXCEPT {
  std::free(buffer);
}

int re2_oracle_new(const char* pattern, size_t len,
                   const re2_oracle_options* options, re2_oracle** out,
                   char** error, size_t* error_len,
                   int* code) RE2_ORACLE_NOEXCEPT {
  try {
    auto regex = std::make_unique<re2_oracle>(View(pattern, len),
                                              ToRe2Options(options));
    if (!regex->re.ok()) {
      *code = static_cast<int>(regex->re.error_code());
      if (!Copy(regex->re.error(), error, error_len)) {
        *error = nullptr;
        *error_len = 0;
      }
      return 0;
    }
    *out = regex.release();
    return 1;
  } catch (...) {
    *code = static_cast<int>(RE2::ErrorInternal);
    *error = nullptr;
    *error_len = 0;
    return 0;
  }
}

void re2_oracle_free(re2_oracle* regex) RE2_ORACLE_NOEXCEPT { delete regex; }

int re2_oracle_matches(const re2_oracle* regex, const char* text,
                       size_t len) RE2_ORACLE_NOEXCEPT {
  try {
    return RE2::PartialMatch(View(text, len), regex->re) ? 1 : 0;
  } catch (...) {
    return 0;
  }
}

int re2_oracle_number_of_capturing_groups(const re2_oracle* regex)
    RE2_ORACLE_NOEXCEPT {
  return regex->re.NumberOfCapturingGroups();
}

void re2_oracle_named_capturing_groups(const re2_oracle* regex,
                                       re2_oracle_group_fn callback,
                                       void* context) RE2_ORACLE_NOEXCEPT {
  try {
    for (const auto& [name, index] : regex->re.NamedCapturingGroups()) {
      callback(context, name.data(), name.size(), index);
    }
  } catch (...) {
  }
}

void re2_oracle_capturing_group_names(const re2_oracle* regex,
                                      re2_oracle_group_fn callback,
                                      void* context) RE2_ORACLE_NOEXCEPT {
  try {
    for (const auto& [index, name] : regex->re.CapturingGroupNames()) {
      callback(context, name.data(), name.size(), index);
    }
  } catch (...) {
  }
}

int re2_oracle_match(const re2_oracle* regex, const char* text, size_t len,
                     size_t startpos, size_t endpos, int anchor,
                     int submatches, size_t* starts,
                     size_t* ends) RE2_ORACLE_NOEXCEPT {
  if (startpos > endpos || endpos > len || submatches < 0) {
    return 0;
  }
  try {
    const absl::string_view view = View(text, len);
    std::vector<absl::string_view> spans(submatches);
    // RE2 takes a null array for no submatches.
    absl::string_view* data = submatches == 0 ? nullptr : spans.data();
    if (!regex->re.Match(view, startpos, endpos, ToAnchor(anchor), data,
                         submatches)) {
      return 0;
    }
    for (int i = 0; i < submatches; i++) {
      if (spans[i].data() == nullptr) {
        starts[i] = SIZE_MAX;
        ends[i] = SIZE_MAX;
      } else {
        starts[i] = static_cast<size_t>(spans[i].data() - view.data());
        ends[i] = starts[i] + spans[i].size();
      }
    }
    return 1;
  } catch (...) {
    return -1;
  }
}

int re2_oracle_replace(const re2_oracle* regex, const char* text, size_t len,
                       const char* rewrite, size_t rewrite_len, char** out,
                       size_t* out_len) RE2_ORACLE_NOEXCEPT {
  try {
    std::string result(View(text, len));
    if (!RE2::Replace(&result, regex->re, View(rewrite, rewrite_len))) {
      return 0;
    }
    return Copy(result, out, out_len) ? 1 : -1;
  } catch (...) {
    return -1;
  }
}

int re2_oracle_global_replace(const re2_oracle* regex, const char* text,
                              size_t len, const char* rewrite,
                              size_t rewrite_len, char** out,
                              size_t* out_len) RE2_ORACLE_NOEXCEPT {
  try {
    std::string result(View(text, len));
    const int count =
        RE2::GlobalReplace(&result, regex->re, View(rewrite, rewrite_len));
    return Copy(result, out, out_len) ? count : -1;
  } catch (...) {
    return -1;
  }
}

int re2_oracle_extract(const re2_oracle* regex, const char* text, size_t len,
                       const char* rewrite, size_t rewrite_len, char** out,
                       size_t* out_len) RE2_ORACLE_NOEXCEPT {
  try {
    std::string result;
    if (!RE2::Extract(View(text, len), regex->re, View(rewrite, rewrite_len),
                      &result)) {
      return 0;
    }
    return Copy(result, out, out_len) ? 1 : -1;
  } catch (...) {
    return -1;
  }
}

int re2_oracle_check_rewrite_string(const re2_oracle* regex,
                                    const char* rewrite, size_t rewrite_len,
                                    char** error,
                                    size_t* error_len) RE2_ORACLE_NOEXCEPT {
  try {
    std::string message;
    if (regex->re.CheckRewriteString(View(rewrite, rewrite_len), &message)) {
      return 1;
    }
    return Copy(message, error, error_len) ? 0 : -1;
  } catch (...) {
    return -1;
  }
}

int re2_oracle_program_size(const re2_oracle* regex) RE2_ORACLE_NOEXCEPT {
  return regex->re.ProgramSize();
}

int re2_oracle_reverse_program_size(const re2_oracle* regex)
    RE2_ORACLE_NOEXCEPT {
  return regex->re.ReverseProgramSize();
}

re2_oracle_set* re2_oracle_set_new(const re2_oracle_options* options,
                                   int anchor) RE2_ORACLE_NOEXCEPT {
  try {
    return new re2_oracle_set(ToRe2Options(options), ToAnchor(anchor));
  } catch (...) {
    return nullptr;
  }
}

void re2_oracle_set_free(re2_oracle_set* set) RE2_ORACLE_NOEXCEPT {
  delete set;
}

int re2_oracle_set_add(re2_oracle_set* set, const char* pattern, size_t len,
                       char** error, size_t* error_len) RE2_ORACLE_NOEXCEPT {
  try {
    std::string message;
    const int index = set->set.Add(View(pattern, len), &message);
    if (index < 0 && !Copy(message, error, error_len)) {
      *error = nullptr;
      *error_len = 0;
    }
    return index;
  } catch (...) {
    *error = nullptr;
    *error_len = 0;
    return -1;
  }
}

int re2_oracle_set_compile(re2_oracle_set* set) RE2_ORACLE_NOEXCEPT {
  try {
    return set->set.Compile() ? 1 : 0;
  } catch (...) {
    return 0;
  }
}

int re2_oracle_set_match(const re2_oracle_set* set, const char* text,
                         size_t len, int** indexes, size_t* count,
                         int* error_kind) RE2_ORACLE_NOEXCEPT {
  try {
    std::vector<int> matched;
    RE2::Set::ErrorInfo info{RE2::Set::kNoError};
    if (!set->set.Match(View(text, len), &matched, &info)) {
      *error_kind = static_cast<int>(info.kind);
      return 0;
    }
    *error_kind = RE2_ORACLE_SET_NO_ERROR;
    int* copy = static_cast<int*>(
        std::malloc((matched.size() + 1) * sizeof(int)));
    if (copy == nullptr) {
      return -1;
    }
    if (!matched.empty()) {
      std::memcpy(copy, matched.data(), matched.size() * sizeof(int));
    }
    *indexes = copy;
    *count = matched.size();
    return 1;
  } catch (...) {
    return -1;
  }
}

}  // extern "C"
