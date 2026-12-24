// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

// Tests of the C++ wrapper's own code that RE2's tests do not cover. Unless
// noted, RE2 gives the same results, apart from the prefix that Abseil adds to
// log messages.

#include <functional>
#include <optional>
#include <string>
#include <utility>
#include <vector>

#include "gtest/gtest.h"
#include "re2/re2.h"
#include "re2/set.h"

namespace {

RE2::Options Quiet() { return RE2::Options(RE2::Quiet); }

std::string Stderr(const std::function<void()>& body) {
  testing::internal::CaptureStderr();
  body();
  return testing::internal::GetCapturedStderr();
}

// Match and DoMatch keep 17 groups on the stack and more on the heap.
TEST(Groups, StackAndHeap) {
  for (int n = 15; n <= 20; n++) {
    std::string pattern, text;
    for (int i = 0; i < n; i++) {
      pattern += "(.)";
      text += static_cast<char>('a' + i);
    }
    const RE2 re(pattern);

    std::vector<re2::StringPiece> groups(n + 2, "unset");
    ASSERT_TRUE(re.Match(text, 0, text.size(), RE2::ANCHOR_BOTH, groups.data(),
                         n + 2));
    EXPECT_EQ(groups[0], text);
    for (int i = 0; i < n; i++) EXPECT_EQ(groups[i + 1], text.substr(i, 1));
    EXPECT_EQ(groups[n + 1].data(), nullptr);

    std::vector<std::string> captured(n);
    std::vector<RE2::Arg> args;
    for (std::string& s : captured) args.emplace_back(&s);
    std::vector<const RE2::Arg*> pointers;
    for (const RE2::Arg& arg : args) pointers.push_back(&arg);
    ASSERT_TRUE(RE2::FullMatchN(text, re, pointers.data(), n));
    for (int i = 0; i < n; i++) EXPECT_EQ(captured[i], text.substr(i, 1));
  }
}

TEST(Options, EachPosixOption) {
  for (int bits = 0; bits < 16; bits++) {
    SCOPED_TRACE(bits);
    const bool perl = bits & 1, word = bits & 2, one_line = bits & 4,
               longest = bits & 8;
    RE2::Options options = Quiet();
    options.set_posix_syntax(true);
    options.set_perl_classes(perl);
    options.set_word_boundary(word);
    options.set_one_line(one_line);
    options.set_longest_match(longest);
    EXPECT_EQ(RE2(R"(\d)", options).ok(), perl);
    EXPECT_EQ(RE2(R"(\b)", options).ok(), word);
    EXPECT_EQ(RE2::PartialMatch("a\nb", RE2("^b$", options)), !one_line);
    std::string found;
    ASSERT_TRUE(RE2::PartialMatch("ab", RE2("(a|ab)", options), &found));
    EXPECT_EQ(found, longest ? "ab" : "a");
  }

  RE2::Options options = Quiet();
  options.set_longest_match(true);
  EXPECT_TRUE(RE2(R"(\d)", options).ok());
}

TEST(Options, MaxMem) {
  RE2::Options options = Quiet();
  EXPECT_TRUE(RE2("[a-z]{1000}", options).ok());
  options.set_max_mem(1000);
  const RE2 re("[a-z]{1000}", options);
  EXPECT_EQ(re.error_code(), RE2::ErrorPatternTooLarge);
  EXPECT_EQ(re.error(), "pattern too large - compile failed");
}

TEST(Errors, TextAndArgument) {
  const RE2 re("a(b", RE2::Quiet);
  EXPECT_EQ(re.error_code(), RE2::ErrorMissingParen);
  EXPECT_EQ(re.error(), "missing ): a(b");
  EXPECT_EQ(re.error_arg(), "a(b");

  // The error quotes this range in UTF-8.
  RE2::Options latin1 = Quiet();
  latin1.set_encoding(RE2::Options::EncodingLatin1);
  const RE2 range("[\xE9-a]", latin1);
  EXPECT_EQ(range.error(), "invalid character class range: \xC3\xA9-a");
  EXPECT_EQ(range.error_arg(), "\xC3\xA9-a");

  RE2::Set set(Quiet(), RE2::UNANCHORED);
  std::string error;
  EXPECT_EQ(set.Add("a(b", &error), -1);
  EXPECT_EQ(error, "missing ): a(b");
}

TEST(Errors, CheckRewriteString) {
  const RE2 re("(a)");
  std::string error;
  EXPECT_FALSE(re.CheckRewriteString("x\\", &error));
  EXPECT_EQ(error, R"(Rewrite schema error: '\' not allowed at end.)");
  EXPECT_FALSE(re.CheckRewriteString(R"(\y)", &error));
  EXPECT_EQ(error, "Rewrite schema error: "
                   R"('\' must be followed by a digit or '\'.)");
  EXPECT_FALSE(re.CheckRewriteString(R"(\2)", &error));
  EXPECT_EQ(error, "Rewrite schema requests 2 matches, but the regexp only has "
                   "1 parenthesized subexpressions.");
}

TEST(Errors, Log) {
  EXPECT_EQ(Stderr([] { RE2("a(b", RE2::Quiet); }), "");
  EXPECT_EQ(Stderr([] { RE2("a(b"); }),
            "Error parsing 'a(b': missing ): a(b\n");
  const std::string pattern = std::string(150, 'a') + "(";
  EXPECT_EQ(Stderr([&] { RE2{pattern}; }),
            "Error parsing '" + pattern.substr(0, 100) + "...': missing ): " +
                pattern + "\n");

  RE2::Options options;
  options.set_max_mem(1000);
  EXPECT_EQ(Stderr([&] { RE2("[a-z]{1000}", options); }),
            "Error compiling '[a-z]{1000}'\n");
  options = RE2::Options();
  options.set_encoding(static_cast<RE2::Options::Encoding>(3));
  EXPECT_EQ(Stderr([&] { RE2("a", options); }), "Unknown encoding 3\n");

  RE2::Set set(RE2::DefaultOptions, RE2::UNANCHORED);
  EXPECT_EQ(Stderr([&] { set.Add("a(b", nullptr); }),
            "Error parsing 'a(b': missing ): a(b\n");
  RE2::Set quiet(Quiet(), RE2::UNANCHORED);
  EXPECT_EQ(Stderr([&] { quiet.Add("a(b", nullptr); }), "");

  const RE2 re("a"), bad("a(b", RE2::Quiet);
  std::string text = "a";
  EXPECT_EQ(Stderr([&] { RE2::Replace(&text, re, R"(\y)"); }),
            "invalid rewrite pattern: \\y\n");
  EXPECT_EQ(Stderr([&] { RE2::PartialMatch("a", bad); }), "");
  EXPECT_EQ(
      Stderr([&] { re.Match("a", 1, 0, RE2::UNANCHORED, nullptr, 0); }),
      "RE2: invalid startpos, endpos pair. [startpos: 1, endpos: 0, "
      "text size: 1]\n");
}

// These abort unless NDEBUG is defined.
TEST(Errors, Misuse) {
  RE2::Set set(RE2::DefaultOptions, RE2::UNANCHORED);
  ASSERT_EQ(set.Add("a", nullptr), 0);
  EXPECT_DEBUG_DEATH(
      {
        RE2::Set::ErrorInfo info = {RE2::Set::kNoError};
        EXPECT_FALSE(set.Match("a", nullptr, &info));
        EXPECT_EQ(info.kind, RE2::Set::kNotCompiled);
      },
      "RE2::Set::Match\\(\\) called before compiling");
  ASSERT_TRUE(set.Compile());
  EXPECT_DEBUG_DEATH(EXPECT_EQ(set.Add("b", nullptr), -1),
                     "RE2::Set::Add\\(\\) called after compiling");
  EXPECT_DEBUG_DEATH(EXPECT_FALSE(set.Compile()),
                     "RE2::Set::Compile\\(\\) called more than once");
  EXPECT_TRUE(set.Match("a", nullptr));

  const RE2 re("a");
  const auto anchor = static_cast<RE2::Anchor>(3);
  EXPECT_DEBUG_DEATH(EXPECT_FALSE(re.Match("a", 0, 1, anchor, nullptr, 0)),
                     "Unexpected re_anchor value: 3");
}

TEST(ProgramSize, Directions) {
  // Only the reverse program is anchored.
  const RE2 re("a+$");
  EXPECT_EQ(re.ProgramSize(), 6);
  EXPECT_EQ(re.ReverseProgramSize(), 4);
}

TEST(Set, MoveKeepsTheAnchorOfAnEmptySet) {
  RE2::Set source(RE2::DefaultOptions, RE2::ANCHOR_BOTH);
  RE2::Set target(std::move(source));
  ASSERT_EQ(target.Add("a", nullptr), 0);
  ASSERT_TRUE(target.Compile());
  EXPECT_TRUE(target.Match("a", nullptr));
  EXPECT_FALSE(target.Match("ab", nullptr));
}

// RE2 dereferences a null pointer in this Match.
TEST(Set, MatchAfterFailedCompile) {
  RE2::Options options = Quiet();
  options.set_max_mem(1000);
  RE2::Set set(options, RE2::UNANCHORED);
  ASSERT_EQ(set.Add("[a-z]{1000}", nullptr), 0);
  EXPECT_FALSE(set.Compile());
  RE2::Set::ErrorInfo info = {RE2::Set::kNoError};
  EXPECT_EQ(Stderr([&] { EXPECT_FALSE(set.Match("a", nullptr, &info)); }), "");
  EXPECT_EQ(info.kind, RE2::Set::kNotCompiled);
}

TEST(Arg, Characters) {
  char c = 'z';
  signed char s = 'z';
  unsigned char u = 'z';
  EXPECT_FALSE(RE2::FullMatch("ab", "(.*)", &c));
  EXPECT_FALSE(RE2::FullMatch("", "(.*)", &c));
  EXPECT_EQ(c, 'z');
  EXPECT_TRUE(RE2::FullMatch("abc", "(.)(.)(.)", &c, &s, &u));
  EXPECT_EQ(c, 'a');
  EXPECT_EQ(s, 'b');
  EXPECT_EQ(u, 'c');
}

TEST(Arg, FloatingPoint) {
  float f = 7;
  double d = 7;
  EXPECT_FALSE(RE2::FullMatch("1e50", "(.*)", &f));
  EXPECT_FALSE(RE2::FullMatch("1e999", "(.*)", &d));
  EXPECT_FALSE(RE2::FullMatch("1.5 ", "(.*)", &d));
  EXPECT_EQ(f, 7);
  EXPECT_EQ(d, 7);
  // Unlike integers, these may start with whitespace and have over 32 digits.
  for (const char* text : {"  1.5", "\t1.5", "\v1.5", "\r1.5",
                           "1.5000000000000000000000000000000000000000"}) {
    d = 7;
    EXPECT_TRUE(RE2::FullMatch(text, "((?s).*)", &d)) << text;
    EXPECT_EQ(d, 1.5) << text;
  }
  // Stop at the end of the group.
  EXPECT_TRUE(RE2::FullMatch("    ", "(  )  ", &d));
  EXPECT_EQ(d, 0);
}

// A longer number would overflow the buffer that it is copied to.
TEST(Arg, FloatingPointLengthLimit) {
  double d = 7;
  EXPECT_FALSE(RE2::FullMatch("1." + std::string(199, '0'), "(.*)", &d));
  EXPECT_EQ(d, 7);
  EXPECT_TRUE(RE2::FullMatch("1." + std::string(198, '0'), "(.*)", &d));
  EXPECT_EQ(d, 1);
}

TEST(Arg, IntegersRejectLeadingWhitespace) {
  int n = 7;
  for (const char* text : {" 1", "\t1", "\n1", "\v1", "\f1", "\r1"})
    EXPECT_FALSE(RE2::FullMatch(text, "((?s).*)", &n));
  EXPECT_EQ(n, 7);
}

TEST(Arg, UnsetGroups) {
  std::optional<int> number = 5;
  re2::StringPiece piece = "z";
  ASSERT_TRUE(RE2::FullMatch("b", "(a)|b", &number));
  EXPECT_FALSE(number.has_value());
  ASSERT_TRUE(RE2::FullMatch("b", "(a)|b", &piece));
  EXPECT_EQ(piece.data(), nullptr);
}

TEST(Arg, VoidPointerMustBeNull) {
  int n;
  EXPECT_FALSE(RE2::FullMatch("a", "(a)", static_cast<void*>(&n)));
  EXPECT_TRUE(RE2::FullMatch("a", "(a)", static_cast<void*>(nullptr)));
}

TEST(Consume, FailureLeavesTheInputAlone) {
  re2::StringPiece input = "abc";
  std::string group;
  int number;
  EXPECT_FALSE(RE2::Consume(&input, "b"));
  EXPECT_FALSE(RE2::Consume(&input, "(a)(b)", &group, &number));
  EXPECT_FALSE(RE2::FindAndConsume(&input, "(b)(c)", &group, &number));
  EXPECT_EQ(input, "abc");
}

TEST(Rewrite, Invalid) {
  const RE2 re("a", RE2::Quiet);
  for (const char* rewrite : {R"(x\y)", "x\\"}) {
    std::string text = "aaa";
    EXPECT_FALSE(RE2::Replace(&text, re, rewrite));
    EXPECT_EQ(text, "aaa");
    EXPECT_EQ(RE2::GlobalReplace(&text, re, rewrite), 3);
    EXPECT_EQ(text, "xxx");
    std::string out = "previous";
    EXPECT_FALSE(RE2::Extract("bab", re, rewrite, &out));
    EXPECT_EQ(out, "x");
  }
  std::string out;
  const re2::StringPiece groups[] = {"a"};
  EXPECT_FALSE(re.Rewrite(&out, R"(\1)", groups, 1));
}

// After an empty match, GlobalReplace skips a character in UTF-8 mode if it
// can decode one, and otherwise a byte. RE2 decodes surrogates.
TEST(Rewrite, EmptyMatchesInMalformedText) {
  struct Case {
    std::string text, utf8, latin1;
  };
  for (const Case& c : {
           Case{"\xC3\xA9", "-\xC3\xA9-", "-\xC3-\xA9-"},
           Case{"\xF0\x9F\x98\x80", "-\xF0\x9F\x98\x80-",
                "-\xF0-\x9F-\x98-\x80-"},
           Case{"\xED\xA0\x80", "-\xED\xA0\x80-", "-\xED-\xA0-\x80-"},
           // Overlong, too large, truncated and without a lead byte.
           Case{"\xC1\x80", "-\xC1-\x80-", "-\xC1-\x80-"},
           Case{"\xE0\x80\x80", "-\xE0-\x80-\x80-", "-\xE0-\x80-\x80-"},
           Case{"\xF0\x80\x80\x80", "-\xF0-\x80-\x80-\x80-",
                "-\xF0-\x80-\x80-\x80-"},
           Case{"\xF4\x90\x80\x80", "-\xF4-\x90-\x80-\x80-",
                "-\xF4-\x90-\x80-\x80-"},
           Case{"\xF8\x88\x80\x80\x80", "-\xF8-\x88-\x80-\x80-\x80-",
                "-\xF8-\x88-\x80-\x80-\x80-"},
           Case{"\xFC\x80\x80\x80", "-\xFC-\x80-\x80-\x80-",
                "-\xFC-\x80-\x80-\x80-"},
           Case{"\xE2\x82", "-\xE2-\x82-", "-\xE2-\x82-"},
           Case{"\xC3(", "-\xC3-(-", "-\xC3-(-"},
           Case{"\x80", "-\x80-", "-\x80-"},
       }) {
    std::string text = c.text;
    RE2::GlobalReplace(&text, "", "-");
    EXPECT_EQ(text, c.utf8);
    text = c.text;
    RE2::GlobalReplace(&text, RE2("", RE2::Latin1), "-");
    EXPECT_EQ(text, c.latin1);
  }
}

}  // namespace
