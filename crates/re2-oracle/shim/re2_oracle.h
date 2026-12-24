// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

// C interface to the pinned RE2 library for tests.
//
// Inputs use a pointer and byte count. A null pointer is valid only for an
// empty input. Returned buffers preserve embedded NUL bytes. On success,
// each output buffer contains length + 1 bytes, including the terminator.
// Release it with re2_oracle_buffer_free. No C++ exception crosses this ABI.

#ifndef RE2_ORACLE_SHIM_RE2_ORACLE_H_
#define RE2_ORACLE_SHIM_RE2_ORACLE_H_

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
#define RE2_ORACLE_NOEXCEPT noexcept
extern "C" {
#else
#define RE2_ORACLE_NOEXCEPT
#endif

typedef struct re2_oracle re2_oracle;
typedef struct re2_oracle_set re2_oracle_set;

// RE2::Options, with every flag 0 or 1. log_errors is always false;
// latin1 sets EncodingLatin1.
typedef struct re2_oracle_options {
  int case_sensitive;
  int dot_nl;
  int never_nl;
  int never_capture;
  int literal;
  int latin1;
  int posix_syntax;
  int longest_match;
  int perl_classes;
  int word_boundary;
  int one_line;
  // Whether max_mem overrides RE2's default.
  int has_max_mem;
  int64_t max_mem;
} re2_oracle_options;

// RE2::Anchor.
enum {
  RE2_ORACLE_UNANCHORED = 0,
  RE2_ORACLE_ANCHOR_START = 1,
  RE2_ORACLE_ANCHOR_BOTH = 2,
};

// Receives one group's name and index.
typedef void (*re2_oracle_group_fn)(void* context, const char* name,
                                    size_t name_len, int index);

void re2_oracle_buffer_free(char* buffer) RE2_ORACLE_NOEXCEPT;

// Compiles `pattern` into `*out` and returns 1, or returns 0 with RE2's
// message in `*error` and `*error_len` (release with
// re2_oracle_buffer_free) and RE2's error code in `*code`.
int re2_oracle_new(const char* pattern, size_t len,
                   const re2_oracle_options* options, re2_oracle** out,
                   char** error, size_t* error_len,
                   int* code) RE2_ORACLE_NOEXCEPT;

void re2_oracle_free(re2_oracle* regex) RE2_ORACLE_NOEXCEPT;

// Whether `text` contains a match of the pattern, as RE2::PartialMatch.
int re2_oracle_matches(const re2_oracle* regex, const char* text,
                       size_t len) RE2_ORACLE_NOEXCEPT;

int re2_oracle_number_of_capturing_groups(const re2_oracle* regex)
    RE2_ORACLE_NOEXCEPT;

// RE2::NamedCapturingGroups, in RE2's iteration order (by name).
void re2_oracle_named_capturing_groups(const re2_oracle* regex,
                                       re2_oracle_group_fn callback,
                                       void* context) RE2_ORACLE_NOEXCEPT;

// RE2::CapturingGroupNames, in order of the group index.
void re2_oracle_capturing_group_names(const re2_oracle* regex,
                                      re2_oracle_group_fn callback,
                                      void* context) RE2_ORACLE_NOEXCEPT;

// RE2::Match with `submatches` (0 or more) spans. Returns 1 on a match and
// writes each span's byte offsets, counted from the start of `text`, to
// `starts` and `ends`. Both are SIZE_MAX for a group that did not
// participate. Returns 0 for no match, including when startpos > endpos or
// endpos > len. Returns -1 on an internal error.
//
// With 0 submatches, `starts` and `ends` may be null. RE2 then only decides
// whether there is a match, which takes a different code path.
int re2_oracle_match(const re2_oracle* regex, const char* text, size_t len,
                     size_t startpos, size_t endpos, int anchor,
                     int submatches, size_t* starts,
                     size_t* ends) RE2_ORACLE_NOEXCEPT;

// RE2::Replace: 1 and the new text in `*out` and `*out_len`, 0 for no
// replacement, -1 on an internal error.
int re2_oracle_replace(const re2_oracle* regex, const char* text, size_t len,
                       const char* rewrite, size_t rewrite_len, char** out,
                       size_t* out_len) RE2_ORACLE_NOEXCEPT;

// RE2::GlobalReplace: the number of replacements (the new text in `*out`
// and `*out_len`), or -1 on an internal error.
int re2_oracle_global_replace(const re2_oracle* regex, const char* text,
                              size_t len, const char* rewrite,
                              size_t rewrite_len, char** out,
                              size_t* out_len) RE2_ORACLE_NOEXCEPT;

// RE2::Extract: 1 and the rewritten match in `*out` and `*out_len`, 0 for
// no match or a rewrite RE2 rejects, -1 on an internal error.
int re2_oracle_extract(const re2_oracle* regex, const char* text, size_t len,
                       const char* rewrite, size_t rewrite_len, char** out,
                       size_t* out_len) RE2_ORACLE_NOEXCEPT;

// RE2::CheckRewriteString: 1 if valid, else 0 and the message in `*error`
// and `*error_len`; -1 on an internal error.
int re2_oracle_check_rewrite_string(const re2_oracle* regex,
                                    const char* rewrite, size_t rewrite_len,
                                    char** error,
                                    size_t* error_len) RE2_ORACLE_NOEXCEPT;

// RE2::ProgramSize and RE2::ReverseProgramSize (-1 on failure).
int re2_oracle_program_size(const re2_oracle* regex) RE2_ORACLE_NOEXCEPT;
int re2_oracle_reverse_program_size(const re2_oracle* regex)
    RE2_ORACLE_NOEXCEPT;

// RE2::Set. Null on an internal error.
re2_oracle_set* re2_oracle_set_new(const re2_oracle_options* options,
                                   int anchor) RE2_ORACLE_NOEXCEPT;
void re2_oracle_set_free(re2_oracle_set* set) RE2_ORACLE_NOEXCEPT;

// RE2::Set::Add: the pattern's index, or -1 with the message in `*error`
// and `*error_len`.
int re2_oracle_set_add(re2_oracle_set* set, const char* pattern, size_t len,
                       char** error, size_t* error_len) RE2_ORACLE_NOEXCEPT;

// RE2::Set::Compile: 1 on success, else 0.
int re2_oracle_set_compile(re2_oracle_set* set) RE2_ORACLE_NOEXCEPT;

// RE2::Set::ErrorInfo::ErrorKind.
enum {
  RE2_ORACLE_SET_NO_ERROR = 0,
  RE2_ORACLE_SET_NOT_COMPILED = 1,
  RE2_ORACLE_SET_OUT_OF_MEMORY = 2,
  RE2_ORACLE_SET_INCONSISTENT = 3,
};

// RE2::Set::Match with an ErrorInfo, on a compiled set: 1 and the matching
// indexes (`*count` of them, in `*indexes`, released with
// re2_oracle_buffer_free as bytes) on a match, 0 for none, -1 on an
// internal error. On 0, `*error_kind` is RE2's ErrorInfo kind, which tells
// no match (RE2_ORACLE_SET_NO_ERROR) from a failed search.
int re2_oracle_set_match(const re2_oracle_set* set, const char* text,
                         size_t len, int** indexes, size_t* count,
                         int* error_kind) RE2_ORACLE_NOEXCEPT;

#ifdef __cplusplus
}  // extern "C"
#endif

#endif  // RE2_ORACLE_SHIM_RE2_ORACLE_H_
