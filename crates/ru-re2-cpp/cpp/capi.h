// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

// Private ABI between the Rust and C++ parts of ru-re2-cpp. Build both
// sides from the same revision.
//
// Pass strings as a pointer and a byte count. No NUL terminator is required.
// A null pointer is valid for a zero-length input. Search input can contain
// arbitrary bytes.
//
// Read-only calls may share a live handle. Freeing a handle, adding a
// pattern or compiling a set requires exclusive access, even after a failed
// compilation. Output buffers must be exclusively writable and disjoint
// from the inputs and handle storage.
//
// The handle owns returned strings, including those of an error. Read them
// before freeing it. A failed set_add or set_compile also invalidates the
// strings of the previous error.
//
// Rust panics cannot unwind across the ABI. A caught panic is reported
// as a failure.

#ifndef RU_RE2_INTERNAL_CAPI_H_
#define RU_RE2_INTERNAL_CAPI_H_

#include <stddef.h>
#include <stdint.h>

namespace ru_re2::internal {
struct RegexHandle;
struct SetHandle;
}  // namespace ru_re2::internal
using ru_re2_internal_regex = ru_re2::internal::RegexHandle;
using ru_re2_internal_set = ru_re2::internal::SetHandle;

extern "C" {

// The same struct as Options in src/lib.rs. Both files assert the offsets.
struct ru_re2_internal_options {
  // For positive values, each program gets a limit of max_mem + max_mem / 4
  // bytes and each lazy DFA cache gets max_mem / 4 bytes. Nonpositive values
  // select the defaults of 10 MiB per program and 2 MiB per cache.
  int64_t max_mem;
  int32_t encoding;    // RE2::Options::Encoding
  bool posix_syntax;
  bool longest_match;
  bool literal;
  bool never_nl;
  bool dot_nl;
  bool never_capture;  // named groups too
  bool case_sensitive;
  // These have an effect only with posix_syntax.
  bool perl_classes;
  bool word_boundary;
  bool one_line;
};
static_assert(offsetof(ru_re2_internal_options, max_mem) == 0);
static_assert(offsetof(ru_re2_internal_options, encoding) == 8);
static_assert(offsetof(ru_re2_internal_options, posix_syntax) == 12);
static_assert(offsetof(ru_re2_internal_options, longest_match) == 13);
static_assert(offsetof(ru_re2_internal_options, literal) == 14);
static_assert(offsetof(ru_re2_internal_options, never_nl) == 15);
static_assert(offsetof(ru_re2_internal_options, dot_nl) == 16);
static_assert(offsetof(ru_re2_internal_options, never_capture) == 17);
static_assert(offsetof(ru_re2_internal_options, case_sensitive) == 18);
static_assert(offsetof(ru_re2_internal_options, perl_classes) == 19);
static_assert(offsetof(ru_re2_internal_options, word_boundary) == 20);
static_assert(offsetof(ru_re2_internal_options, one_line) == 21);
static_assert(sizeof(ru_re2_internal_options) == 24);

// code is the numeric value of RE2::ErrorCode. message and arg correspond
// to RE2::error() and RE2::error_arg(). On success, code is NoError (0)
// and both strings are empty.
struct ru_re2_internal_error {
  int32_t code;
  const char* message;
  size_t message_len;
  const char* arg;
  size_t arg_len;
};

// Returns a handle even if the pattern is invalid. Check the code from
// ru_re2_internal_error_info and release the handle with ru_re2_internal_free
// in either case.
ru_re2_internal_regex* ru_re2_internal_compile(
    const char* pattern, size_t len, const ru_re2_internal_options* options);

// Frees a handle from ru_re2_internal_compile. NULL is ignored.
void ru_re2_internal_free(ru_re2_internal_regex* regex);

// Returns the regex's error. If the pattern compiled, the error code is 0.
ru_re2_internal_error ru_re2_internal_error_info(
    const ru_re2_internal_regex* regex);

// Searches text[startpos, endpos). Assertions such as ^, $ and \b can see
// the entire input, including when both ends of the range are anchored.
//
// On success, slots receives nsubmatch pairs of byte offsets into text,
// starting with the whole match. Provide room for 2 * nsubmatch values.
// Both offsets are SIZE_MAX for unmatched or nonexistent groups.
// When nsubmatch <= 0, slots may be NULL and no offsets are written.
//
// Returns false if there is no match, the pattern or anchor is invalid,
// startpos > endpos, or endpos > len. anchor is an RE2::Anchor. Ignore slots
// on failure.
bool ru_re2_internal_match(const ru_re2_internal_regex* regex, const char* text,
                           size_t len, size_t startpos, size_t endpos,
                           int32_t anchor, size_t* slots, int32_t nsubmatch);

// RE2::NumberOfCapturingGroups. Returns -1 for an invalid regex.
int32_t ru_re2_internal_num_captures(const ru_re2_internal_regex* regex);

// Returns the group name and writes its byte length to *len. Group numbers
// start at 1. Returns NULL for an invalid index or an unnamed group.
const char* ru_re2_internal_group_name(const ru_re2_internal_regex* regex,
                                       int32_t index, size_t* len);

// RE2::ProgramSize and RE2::ReverseProgramSize. The sizes are estimates,
// computed on each call. Both return -1 for an invalid regex.
int32_t ru_re2_internal_program_size(const ru_re2_internal_regex* regex);
int32_t ru_re2_internal_reverse_program_size(
    const ru_re2_internal_regex* regex);

// RE2::Set(options, anchor). It always returns a handle. Free the handle with
// ru_re2_internal_set_free. If the anchor is invalid, every add and compile
// fails and the set keeps the matching error.
ru_re2_internal_set* ru_re2_internal_set_new(
    const ru_re2_internal_options* options, int32_t anchor);

// Frees a handle from ru_re2_internal_set_new. NULL is ignored.
void ru_re2_internal_set_free(ru_re2_internal_set* set);

// RE2::Set::Add. Returns the pattern's index, counting from 0. If the pattern
// is invalid, returns -1 and stores the error for ru_re2_internal_set_error.
// As in RE2, it fails once ru_re2_internal_set_compile has run, even if that
// compile failed. The stored error then stays as it is.
int32_t ru_re2_internal_set_add(ru_re2_internal_set* set, const char* pattern,
                                size_t len);

// Compiles the set once. If compilation fails, returns false and stores the
// error for ru_re2_internal_set_error. If it was already attempted, returns
// false and leaves the stored error as it is.
bool ru_re2_internal_set_compile(ru_re2_internal_set* set);

// Returns the last error that the set stored. The code is 0 if there is none.
ru_re2_internal_error ru_re2_internal_set_error(
    const ru_re2_internal_set* set);

// Returns -1 unless the set compiled successfully, and -2 if the search
// panicked, so that a bug in ru-re2 does not look like a misused set.
// If matches is NULL, returns 1 on the first match and 0 if none match.
// Otherwise, returns the total number of matching patterns and writes up
// to capacity indices to matches in ascending order.
int32_t ru_re2_internal_set_match(const ru_re2_internal_set* set,
                                  const char* text, size_t len,
                                  int32_t* matches, size_t capacity);

}  // extern "C"

#endif  // RU_RE2_INTERNAL_CAPI_H_
