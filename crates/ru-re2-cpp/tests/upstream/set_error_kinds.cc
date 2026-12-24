// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

// Tests the ErrorKind that RE2::Set::Match reports for each failure of the C
// ABI. No input makes the real library panic, so this file links set.cc against
// its own C ABI, whose searches return `result`.

#include "capi.h"
#include "gtest/gtest.h"
#include "ru_re2/re2.h"

namespace {

int32_t result;

}  // namespace

ru_re2_internal_set* ru_re2_internal_set_new(const ru_re2_internal_options*,
                                             int32_t) {
  return nullptr;
}
void ru_re2_internal_set_free(ru_re2_internal_set*) {}
int32_t ru_re2_internal_set_add(ru_re2_internal_set*, const char*, size_t) {
  return 0;
}
bool ru_re2_internal_set_compile(ru_re2_internal_set*) { return true; }
ru_re2_internal_error ru_re2_internal_set_error(const ru_re2_internal_set*) {
  return {};
}
int32_t ru_re2_internal_set_match(const ru_re2_internal_set*, const char*,
                                  size_t, int32_t*, size_t) {
  return result;
}

namespace {

using ru_re2::RE2;

RE2::Set::ErrorKind MatchKind(int32_t returned, bool matches) {
  RE2::Set set(RE2::Options(), RE2::UNANCHORED);
  EXPECT_EQ(set.Add("a", nullptr), 0);
  EXPECT_TRUE(set.Compile());
  result = returned;
  RE2::Set::ErrorInfo info;
  EXPECT_EQ(set.Match("a", nullptr, &info), matches);
  return info.kind;
}

TEST(SetErrorKinds, Match) {
  EXPECT_EQ(MatchKind(1, true), RE2::Set::kNoError);
  EXPECT_EQ(MatchKind(0, false), RE2::Set::kNoError);
  EXPECT_EQ(MatchKind(-1, false), RE2::Set::kNotCompiled);
  // The search panicked.
  EXPECT_EQ(MatchKind(-2, false), RE2::Set::kInconsistent);
}

}  // namespace
