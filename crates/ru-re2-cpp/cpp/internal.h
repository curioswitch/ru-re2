// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

// Includes work from:
//
// Copyright 2003-2009 The RE2 Authors.  All Rights Reserved.
// Use of this source code is governed by a BSD-style
// license that can be found in the LICENSE file.

// Definitions shared by re2.cc, rewrite.cc, set.cc and arg.cc: the
// namespace (ru_re2, or re2::ru_re2_v0 when RU_RE2_COMPAT is defined) and
// helpers for calling the C ABI.

#ifndef RU_RE2_CPP_INTERNAL_H_
#define RU_RE2_CPP_INTERNAL_H_

#include "capi.h"

#ifdef RU_RE2_COMPAT
#include "re2/re2.h"
#define RU_RE2_NAMESPACE_BEGIN namespace re2 { inline namespace ru_re2_v0 {
#define RU_RE2_NAMESPACE_END } }
#else
#include "ru_re2/re2.h"
#define RU_RE2_NAMESPACE_BEGIN namespace ru_re2 {
#define RU_RE2_NAMESPACE_END }
#endif

#include <stddef.h>
#include <stdio.h>

#include <cstdlib>
#include <sstream>
#include <string>
#include <type_traits>

// The Rust code is not instrumented for MemorySanitizer, so MemorySanitizer
// treats memory that Rust wrote as uninitialized. Unpoison it after calls. Rust
// also passes such memory to memcmp, which MemorySanitizer intercepts, so Call
// disables the checks in interceptors while Rust runs. Nothing then checks the
// caller's patterns and text, so check them before calls. The check covers the
// whole range to search, even if a match ends early. It does not cover text
// outside the range, which assertions such as \b can read.
#if defined(__has_feature)
#if __has_feature(memory_sanitizer)
#include <sanitizer/msan_interface.h>
#define RU_RE2_UNPOISON(data, size) __msan_unpoison(data, size)
#define RU_RE2_CHECK_INITIALIZED(data, size) \
  __msan_check_mem_is_initialized(data, size)
#define RU_RE2_DISABLE_INTERCEPTOR_CHECKS() \
  __msan_scoped_disable_interceptor_checks()
#define RU_RE2_ENABLE_INTERCEPTOR_CHECKS() \
  __msan_scoped_enable_interceptor_checks()
#endif
#endif
#ifndef RU_RE2_UNPOISON
#define RU_RE2_UNPOISON(data, size) ((void)0)
#define RU_RE2_CHECK_INITIALIZED(data, size) ((void)0)
#define RU_RE2_DISABLE_INTERCEPTOR_CHECKS() ((void)0)
#define RU_RE2_ENABLE_INTERCEPTOR_CHECKS() ((void)0)
#endif

// Stands in for RE2's ABSL_LOG and writes to stderr. The RU_RE2_ prefix
// avoids a clash with a LOG macro in code that includes the compat headers.
#define RU_RE2_LOG(severity) \
  internal::LogMessage(internal::Severity::k##severity).stream()

RU_RE2_NAMESPACE_BEGIN
namespace internal {

enum class Severity { kERROR, kDFATAL };

// A log message. It is written to stderr in one call when the object is
// destroyed, so messages from different threads do not interleave. Like
// RE2's LOG(DFATAL), a kDFATAL message also aborts unless NDEBUG is defined.
// It does not use std::cerr, which may not be initialized yet when a global RE2
// is constructed.
class LogMessage {
 public:
  explicit LogMessage(Severity severity) : severity_(severity) {}
  LogMessage(const LogMessage&) = delete;
  LogMessage& operator=(const LogMessage&) = delete;

  ~LogMessage() {
    text_ << '\n';
    const std::string text = text_.str();
    fwrite(text.data(), 1, text.size(), stderr);
#ifndef NDEBUG
    if (severity_ == Severity::kDFATAL) std::abort();
#endif
  }

  std::ostream& stream() { return text_; }

 private:
  [[maybe_unused]] Severity severity_;
  std::ostringstream text_;
};

// log_errors has no field because logging stays in C++.
inline ru_re2_internal_options CapiOptions(const RE2::Options& options) {
  if (options.encoding() != RE2::Options::EncodingUTF8 &&
      options.encoding() != RE2::Options::EncodingLatin1 &&
      options.log_errors())
    RU_RE2_LOG(ERROR) << "Unknown encoding " << options.encoding();
  ru_re2_internal_options capi = {};
  capi.max_mem = options.max_mem();
  capi.encoding = options.encoding();
  capi.posix_syntax = options.posix_syntax();
  capi.longest_match = options.longest_match();
  capi.literal = options.literal();
  capi.never_nl = options.never_nl();
  capi.dot_nl = options.dot_nl();
  capi.never_capture = options.never_capture();
  capi.case_sensitive = options.case_sensitive();
  capi.perl_classes = options.perl_classes();
  capi.word_boundary = options.word_boundary();
  capi.one_line = options.one_line();
  return capi;
}

// Calls a function of the C ABI. Make every call through it.
template <typename Result, typename... Params>
Result Call(Result (*function)(Params...),
            std::common_type_t<Params>... args) {
  struct Scope {
    Scope() { RU_RE2_DISABLE_INTERCEPTOR_CHECKS(); }
    ~Scope() { RU_RE2_ENABLE_INTERCEPTOR_CHECKS(); }
  } scope;
  return function(args...);
}

inline std::string String(const char* data, size_t size) {
  RU_RE2_UNPOISON(data, size);
  return std::string(data, size);
}

inline ru_re2_internal_error Unpoisoned(ru_re2_internal_error error) {
  RU_RE2_UNPOISON(&error, sizeof error);
  return error;
}

}  // namespace internal
RU_RE2_NAMESPACE_END

#endif  // RU_RE2_CPP_INTERNAL_H_
