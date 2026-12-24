// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

// Includes work from:
//
// Copyright 2003-2009 The RE2 Authors.  All Rights Reserved.
// Use of this source code is governed by a BSD-style
// license that can be found in the LICENSE file.

// Shared declarations adapted from RE2's re2/re2.h and re2/set.h.
//
// See https://github.com/google/re2/blob/main/re2/re2.h for API usage
// and DIFFERENCES.md for compatibility details.
//
// The native and compatibility headers each define StringPiece and the
// namespace macros before including this file. It intentionally has no
// include guard so a translation unit can use both interfaces.
//
// ProgramFanout, ReverseProgramFanout, PossibleMatchRange, Regexp and
// Options::ParseFlags are deleted.

#include <stddef.h>
#include <stdint.h>

#include <map>
#include <memory>
#include <mutex>
#include <optional>
#include <string>
#include <type_traits>
#include <utility>
#include <vector>

// Marks a function that ru-re2 does not support. Calling it fails to compile.
// C++26 also shows the reason in the error message.
#ifndef RU_RE2_ABSENT
#if __cplusplus > 202302L && defined(__cpp_deleted_function) && \
    __cpp_deleted_function >= 202403L
#define RU_RE2_ABSENT(reason) delete (reason)
#else
#define RU_RE2_ABSENT(reason) delete
#endif
#endif

// Both C++ interfaces own the same opaque Rust handles.
namespace ru_re2::internal {
struct RegexHandle;
struct SetHandle;
}  // namespace ru_re2::internal

RU_RE2_NAMESPACE_BEGIN

class Regexp;

class RE2 {
 public:
  class Arg;
  class Options;
  class Set;

  enum ErrorCode {
    NoError = 0,

    // Unexpected error
    ErrorInternal,

    // Parse errors
    ErrorBadEscape,          // bad escape sequence
    ErrorBadCharClass,       // bad character class
    ErrorBadCharRange,       // bad character class range
    ErrorMissingBracket,     // missing closing ]
    ErrorMissingParen,       // missing closing )
    ErrorUnexpectedParen,    // unexpected closing )
    ErrorTrailingBackslash,  // trailing \ at end of regexp
    ErrorRepeatArgument,     // repeat argument missing, e.g. "*"
    ErrorRepeatSize,         // bad repetition argument
    ErrorRepeatOp,           // bad repetition operator
    ErrorBadPerlOp,          // bad perl operator
    ErrorBadUTF8,            // invalid UTF-8 in regexp
    ErrorBadNamedCapture,    // bad named capture group
    ErrorPatternTooLarge     // pattern too large (compile failed)
  };

  enum CannedOptions {
    DefaultOptions = 0,
    Latin1, // treat input as Latin-1 (default UTF-8)
    POSIX, // POSIX syntax, leftmost-longest match
    Quiet // do not log about regexp parse errors
  };

  RE2(const char* pattern);
  RE2(const std::string& pattern);
  RE2(StringPiece pattern);
  RE2(StringPiece pattern, const Options& options);
  ~RE2();

  RE2(const RE2&) = delete;
  RE2& operator=(const RE2&) = delete;
  RE2(RE2&&) = delete;
  RE2& operator=(RE2&&) = delete;

  bool ok() const { return error_code() == NoError; }
  const std::string& pattern() const { return pattern_; }
  const std::string& error() const { return error_; }
  ErrorCode error_code() const { return error_code_; }
  const std::string& error_arg() const { return error_arg_; }

  // Estimated instruction counts for forward and reverse searches.
  // Near a size limit, an estimate can fall on the opposite side of
  // the threshold from RE2's exact count.
  int ProgramSize() const;
  int ReverseProgramSize() const;

  int ProgramFanout(std::vector<int>* histogram) const =
      RU_RE2_ABSENT("ru-re2 has no ProgramFanout: DIFFERENCES.md");
  int ReverseProgramFanout(std::vector<int>* histogram) const =
      RU_RE2_ABSENT("ru-re2 has no ProgramFanout: DIFFERENCES.md");
  class Regexp* Regexp() const =
      RU_RE2_ABSENT("ru-re2 has no Regexp: DIFFERENCES.md");

  // Capture destinations must leave the input bytes intact until all
  // arguments have been parsed. Consume and FindAndConsume advance the
  // input view after parsing the captures.
  static bool FullMatchN(StringPiece text, const RE2& re,
                         const Arg* const args[], int n);
  static bool PartialMatchN(StringPiece text, const RE2& re,
                            const Arg* const args[], int n);
  static bool ConsumeN(StringPiece* input, const RE2& re,
                       const Arg* const args[], int n);
  static bool FindAndConsumeN(StringPiece* input, const RE2& re,
                              const Arg* const args[], int n);

 private:
  template <typename F, typename SP>
  static inline bool Apply(F f, SP sp, const RE2& re) {
    return f(sp, re, NULL, 0);
  }

  template <typename F, typename SP, typename... A>
  static inline bool Apply(F f, SP sp, const RE2& re, const A&... a) {
    const Arg* const args[] = {&a...};
    const int n = sizeof...(a);
    return f(sp, re, args, n);
  }

 public:
  template <typename... A>
  static bool FullMatch(StringPiece text, const RE2& re, A&&... a) {
    return Apply(FullMatchN, text, re, Arg(std::forward<A>(a))...);
  }

  template <typename... A>
  static bool PartialMatch(StringPiece text, const RE2& re, A&&... a) {
    return Apply(PartialMatchN, text, re, Arg(std::forward<A>(a))...);
  }

  template <typename... A>
  static bool Consume(StringPiece* input, const RE2& re, A&&... a) {
    return Apply(ConsumeN, input, re, Arg(std::forward<A>(a))...);
  }

  template <typename... A>
  static bool FindAndConsume(StringPiece* input, const RE2& re, A&&... a) {
    return Apply(FindAndConsumeN, input, re, Arg(std::forward<A>(a))...);
  }

  static bool Replace(std::string* str,
                      const RE2& re,
                      StringPiece rewrite);

  static int GlobalReplace(std::string* str,
                           const RE2& re,
                           StringPiece rewrite);

  static bool Extract(StringPiece text,
                      const RE2& re,
                      StringPiece rewrite,
                      std::string* out);

  static std::string QuoteMeta(StringPiece unquoted);

  bool PossibleMatchRange(std::string* min, std::string* max,
                          int maxlen) const =
      RU_RE2_ABSENT("ru-re2 has no PossibleMatchRange: DIFFERENCES.md");

  enum Anchor {
    UNANCHORED,         // No anchoring
    ANCHOR_START,       // Anchor at start only
    ANCHOR_BOTH         // Anchor at start and end
  };

  int NumberOfCapturingGroups() const { return num_captures_; }

  const std::map<std::string, int>& NamedCapturingGroups() const;
  const std::map<int, std::string>& CapturingGroupNames() const;

  bool Match(StringPiece text,
             size_t startpos,
             size_t endpos,
             Anchor re_anchor,
             StringPiece* submatch,
             int nsubmatch) const;

  bool CheckRewriteString(StringPiece rewrite,
                          std::string* error) const;

  static int MaxSubmatch(StringPiece rewrite);

  bool Rewrite(std::string* out,
               StringPiece rewrite,
               const StringPiece* vec,
               int veclen) const;

  // max_mem sets separate limits for each compiled program and each DFA
  // cache. Concurrent searches may use separate caches. log_errors writes
  // diagnostics to stderr. As in RE2, perl_classes, word_boundary and
  // one_line have an effect only with posix_syntax.
  class Options {
   public:
    static constexpr int kDefaultMaxMem = 8 << 20;

    enum Encoding {
      EncodingUTF8 = 1,
      EncodingLatin1
    };

    Options() :
      max_mem_(kDefaultMaxMem),
      encoding_(EncodingUTF8),
      posix_syntax_(false),
      longest_match_(false),
      log_errors_(true),
      literal_(false),
      never_nl_(false),
      dot_nl_(false),
      never_capture_(false),
      case_sensitive_(true),
      perl_classes_(false),
      word_boundary_(false),
      one_line_(false) {
    }

    /*implicit*/ Options(CannedOptions);

    int64_t max_mem() const { return max_mem_; }
    void set_max_mem(int64_t m) { max_mem_ = m; }

    Encoding encoding() const { return encoding_; }
    void set_encoding(Encoding encoding) { encoding_ = encoding; }

    bool posix_syntax() const { return posix_syntax_; }
    void set_posix_syntax(bool b) { posix_syntax_ = b; }

    bool longest_match() const { return longest_match_; }
    void set_longest_match(bool b) { longest_match_ = b; }

    bool log_errors() const { return log_errors_; }
    void set_log_errors(bool b) { log_errors_ = b; }

    bool literal() const { return literal_; }
    void set_literal(bool b) { literal_ = b; }

    bool never_nl() const { return never_nl_; }
    void set_never_nl(bool b) { never_nl_ = b; }

    bool dot_nl() const { return dot_nl_; }
    void set_dot_nl(bool b) { dot_nl_ = b; }

    bool never_capture() const { return never_capture_; }
    void set_never_capture(bool b) { never_capture_ = b; }

    bool case_sensitive() const { return case_sensitive_; }
    void set_case_sensitive(bool b) { case_sensitive_ = b; }

    bool perl_classes() const { return perl_classes_; }
    void set_perl_classes(bool b) { perl_classes_ = b; }

    bool word_boundary() const { return word_boundary_; }
    void set_word_boundary(bool b) { word_boundary_ = b; }

    bool one_line() const { return one_line_; }
    void set_one_line(bool b) { one_line_ = b; }

    void Copy(const Options& src) {
      *this = src;
    }

    int ParseFlags() const =
        RU_RE2_ABSENT("ru-re2 has no ParseFlags: DIFFERENCES.md");

   private:
    int64_t max_mem_;
    Encoding encoding_;
    bool posix_syntax_;
    bool longest_match_;
    bool log_errors_;
    bool literal_;
    bool never_nl_;
    bool dot_nl_;
    bool never_capture_;
    bool case_sensitive_;
    bool perl_classes_;
    bool word_boundary_;
    bool one_line_;
  };

  const Options& options() const { return options_; }

  template <typename T>
  static Arg CRadix(T* ptr);
  template <typename T>
  static Arg Hex(T* ptr);
  template <typename T>
  static Arg Octal(T* ptr);

 private:
  bool DoMatch(StringPiece text,
               Anchor re_anchor,
               size_t* consumed,
               const Arg* const args[],
               int n) const;

  // Fills named_groups_ and group_names_, once.
  void InitGroupNames() const;

  std::string pattern_;
  Options options_;
  struct FreeRegex {
    void operator()(::ru_re2::internal::RegexHandle* regex) const;
  };
  std::unique_ptr<::ru_re2::internal::RegexHandle, FreeRegex> regex_;
  std::string error_;
  std::string error_arg_;
  ErrorCode error_code_;
  int num_captures_;

  mutable std::map<std::string, int> named_groups_;
  mutable std::map<int, std::string> group_names_;
  mutable std::once_flag group_names_once_;
};

class RE2::Set {
 public:
  enum ErrorKind {
    kNoError = 0,
    kNotCompiled,   // The set is not compiled.
    kOutOfMemory,   // Retained for compatibility. Match never reports it.
    kInconsistent,  // The result is inconsistent. This should never happen.
  };

  struct ErrorInfo {
    ErrorKind kind;
  };

  Set(const RE2::Options& options, RE2::Anchor anchor);
  ~Set();

  Set(const Set&) = delete;
  Set& operator=(const Set&) = delete;
  Set(Set&& other);
  Set& operator=(Set&& other);

  // Returns the zero-based pattern index or -1 on error.
  int Add(StringPiece pattern, std::string* error);
  int Size() const;
  // Call once. Even a failed compilation closes the set to new patterns.
  bool Compile();
  // Fills v with the indices of the matching regexps, in increasing order.
  bool Match(StringPiece text, std::vector<int>* v) const;
  bool Match(StringPiece text, std::vector<int>* v,
             ErrorInfo* error_info) const;

 private:
  struct FreeSet {
    void operator()(::ru_re2::internal::SetHandle* set) const;
  };
  ::ru_re2::internal::SetHandle* GetOrCreate();

  RE2::Options options_;
  RE2::Anchor anchor_;
  std::unique_ptr<::ru_re2::internal::SetHandle, FreeSet> set_;
  bool compiled_ = false;
  int size_ = 0;
};

#include "ru_re2/arg.inc"

// For a static pattern, declare static LazyRE2 re = {".*"} and use *re.
// The compiled pattern lives for the rest of the process.
class LazyRE2 {
 private:
  struct NoArg {};

 public:
  typedef RE2 element_type;  // support std::pointer_traits

  RE2& operator*() const { return *get(); }
  RE2* operator->() const { return get(); }

  RE2* get() const {
    std::call_once(once_, &LazyRE2::Init, this);
    return ptr_;
  }

  // All data fields must be public to support {"foo"} initialization.
  const char* pattern_;
  RE2::CannedOptions options_ = RE2::DefaultOptions;
  NoArg barrier_against_excess_initializers_{};

  mutable RE2* ptr_ = nullptr;
  mutable std::once_flag once_{};

 private:
  static void Init(const LazyRE2* lazy_re2) {
    lazy_re2->ptr_ = new RE2(lazy_re2->pattern_, lazy_re2->options_);
  }

  void operator=(const LazyRE2&) = delete;
};

RU_RE2_NAMESPACE_END
