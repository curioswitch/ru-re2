// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

// The benchmarked operations, written against the API that RE2 and ru-re2
// share. The including file defines RE2, StringPiece and RU_RE2_BENCH_LIBRARY,
// the name of the exported table. src/lib.rs declares the same table.

#include <stddef.h>
#include <stdint.h>

#include <string>
#include <vector>

extern "C" {

struct ru_re2_bench_library {
  RE2* (*compile)(const char* pattern, size_t len);
  void (*free)(RE2* re);
  size_t (*find)(const RE2* re, const char* text, size_t len, int nsubmatch);
  bool (*full_match)(const RE2* re, const char* text, size_t len);
  size_t (*find_all)(const RE2* re, const char* text, size_t len,
                     int nsubmatch);
  size_t (*replace_all)(const RE2* re, const char* text, size_t len);
  size_t (*quote_meta)(const char* text, size_t len);
  RE2::Set* (*set_compile)(const char* const* patterns, const size_t* lens,
                           size_t n);
  void (*set_free)(RE2::Set* set);
  size_t (*set_match)(const RE2::Set* set, const char* text, size_t len);
};

// src/lib.rs checks submatch counts against the same limit.
static constexpr int kMaxSubmatch = 32;

// Returns null if the pattern is invalid.
static RE2* Compile(const char* pattern, size_t len) {
  RE2* re = new RE2(StringPiece(pattern, len));
  if (!re->ok()) {
    delete re;
    return nullptr;
  }
  return re;
}

static void Free(RE2* re) { delete re; }

// Returns the length of the last submatch requested, 0 if none was, or
// SIZE_MAX if the pattern does not match.
static size_t Find(const RE2* re, const char* text, size_t len,
                   int nsubmatch) {
  StringPiece submatch[kMaxSubmatch];
  if (!re->Match(StringPiece(text, len), 0, len, RE2::UNANCHORED, submatch,
                 nsubmatch)) {
    return SIZE_MAX;
  }
  return nsubmatch == 0 ? 0 : submatch[nsubmatch - 1].size();
}

static bool FullMatch(const RE2* re, const char* text, size_t len) {
  return RE2::FullMatch(StringPiece(text, len), *re);
}

// Returns the number of matches. Steps one byte past an empty match, so a
// pattern that can match the empty string needs an ASCII text.
static size_t FindAll(const RE2* re, const char* text, size_t len,
                      int nsubmatch) {
  StringPiece view(text, len);
  StringPiece submatch[kMaxSubmatch];
  size_t count = 0;
  size_t pos = 0;
  while (pos <= len && re->Match(view, pos, len, RE2::UNANCHORED, submatch,
                                 nsubmatch)) {
    count++;
    pos = submatch[0].data() - text + submatch[0].size();
    if (submatch[0].empty()) {
      pos++;
    }
  }
  return count;
}

// Deletes every match. Returns the length of the result.
static size_t ReplaceAll(const RE2* re, const char* text, size_t len) {
  std::string result(text, len);
  RE2::GlobalReplace(&result, *re, "");
  return result.size();
}

static size_t QuoteMeta(const char* text, size_t len) {
  return RE2::QuoteMeta(StringPiece(text, len)).size();
}

// Returns null if a pattern is invalid.
static RE2::Set* SetCompile(const char* const* patterns, const size_t* lens,
                            size_t n) {
  RE2::Set* set = new RE2::Set(RE2::Options(), RE2::UNANCHORED);
  bool ok = true;
  for (size_t i = 0; i < n; i++) {
    ok = ok && set->Add(StringPiece(patterns[i], lens[i]), nullptr) >= 0;
  }
  if (!ok || !set->Compile()) {
    delete set;
    return nullptr;
  }
  return set;
}

static void SetFree(RE2::Set* set) { delete set; }

// Returns the number of patterns that match.
static size_t SetMatch(const RE2::Set* set, const char* text, size_t len) {
  std::vector<int> matches;
  set->Match(StringPiece(text, len), &matches);
  return matches.size();
}

extern const ru_re2_bench_library RU_RE2_BENCH_LIBRARY;
const ru_re2_bench_library RU_RE2_BENCH_LIBRARY = {
    Compile,    Free,      Find,       FullMatch, FindAll,
    ReplaceAll, QuoteMeta, SetCompile, SetFree,   SetMatch,
};

}  // extern "C"
