// C++ wrapper regressions and compatibility differences, run alongside
// the upstream RE2 tests.

#include <memory>
#include <string>
#include <type_traits>
#include <utility>
#include <vector>

#include "gtest/gtest.h"
#include "re2/re2.h"
#include "re2/set.h"

namespace {

// Defines a trait that is true if a call `name(args)` on a `const T&`
// compiles, and false if that member is deleted.
#define RU_RE2_HAS(trait, name, ...)                                    \
  template <typename T, typename = void>                                \
  struct trait : std::false_type {};                                    \
  template <typename T>                                                 \
  struct trait<T, std::void_t<decltype(std::declval<const T&>().name(   \
                      __VA_ARGS__))>> : std::true_type {};

RU_RE2_HAS(HasProgramSize, ProgramSize)
RU_RE2_HAS(HasProgramFanout, ProgramFanout, std::declval<std::vector<int>*>())
RU_RE2_HAS(HasReverseProgramFanout, ReverseProgramFanout,
           std::declval<std::vector<int>*>())
RU_RE2_HAS(HasRegexp, Regexp)
RU_RE2_HAS(HasPossibleMatchRange, PossibleMatchRange,
           std::declval<std::string*>(), std::declval<std::string*>(), 10)
RU_RE2_HAS(HasParseFlags, ParseFlags)

TEST(Options, Posix) {
  const RE2 posix("(a|ab)", RE2::POSIX);
  ASSERT_TRUE(posix.ok());
  std::string found;
  EXPECT_TRUE(RE2::PartialMatch("xab", posix, &found));
  EXPECT_EQ(found, "ab");
  std::string text = "ab a";
  EXPECT_EQ(RE2::GlobalReplace(&text, posix, "-"), 2);
  EXPECT_EQ(text, "- -");

  RE2::Options options(RE2::POSIX);
  options.set_log_errors(false);
  EXPECT_EQ(RE2(R"(\d)", options).error_code(), RE2::ErrorBadEscape);
  EXPECT_EQ(RE2(R"(\b)", options).error_code(), RE2::ErrorBadEscape);
  EXPECT_TRUE(RE2::PartialMatch("a\nb", RE2("^b$", options)));
  options.set_perl_classes(true);
  options.set_word_boundary(true);
  options.set_one_line(true);
  EXPECT_TRUE(RE2::PartialMatch("a 1", RE2(R"(\b\d)", options)));
  EXPECT_FALSE(RE2::PartialMatch("a\nb", RE2("^b$", options)));

  RE2::Set set(options, RE2::ANCHOR_BOTH);
  EXPECT_EQ(set.Add("(?:a)", nullptr), -1);
  EXPECT_EQ(set.Add("a|ab", nullptr), 0);
  ASSERT_TRUE(set.Compile());
  EXPECT_TRUE(set.Match("ab", nullptr));
}

TEST(Options, PosixOnlyOptionsNeedPosixSyntax) {
  RE2::Options options;
  options.set_log_errors(false);
  options.set_perl_classes(true);
  options.set_word_boundary(true);
  options.set_one_line(true);
  const RE2 re(R"(^\w\b)", options);
  ASSERT_TRUE(re.ok());
  EXPECT_FALSE(re.options().log_errors());
  EXPECT_TRUE(re.options().perl_classes());
  EXPECT_TRUE(re.options().word_boundary());
  EXPECT_TRUE(re.options().one_line());
  EXPECT_TRUE(RE2::PartialMatch("a b", re));
  EXPECT_FALSE(RE2::PartialMatch("!\na b", re));
}

TEST(Compatibility, UnsupportedAPIs) {
  static_assert(HasProgramSize<RE2>::value, "the detector finds members");
  static_assert(!HasProgramFanout<RE2>::value, "deleted");
  static_assert(!HasReverseProgramFanout<RE2>::value, "deleted");
  static_assert(!HasRegexp<RE2>::value, "deleted");
  static_assert(!HasPossibleMatchRange<RE2>::value, "deleted");
  static_assert(!HasParseFlags<RE2::Options>::value, "deleted");
}

TEST(Wrapper, InvalidNumbersLeaveTheDestinationAlone) {
  const std::string too_long(300, '1');
  int number = 7;
  EXPECT_FALSE(RE2::FullMatch(" 42", "(.+)", &number));
  EXPECT_FALSE(RE2::FullMatch(too_long, "(.+)", &number));
  EXPECT_EQ(number, 7);
  double value = 1.5;
  EXPECT_FALSE(RE2::FullMatch(too_long, "(.+)", &value));
  EXPECT_EQ(value, 1.5);
}

TEST(Wrapper, NumericCapturesCheckRangeBeforeWriting) {
  short number = 7;
  unsigned short positive = 9;
  EXPECT_FALSE(RE2::FullMatch("32768", "(.+)", &number));
  EXPECT_FALSE(RE2::FullMatch("-1", "(.+)", &positive));
  EXPECT_FALSE(RE2::FullMatch("10000", "(.+)", RE2::Hex(&positive)));
  EXPECT_EQ(number, 7);
  EXPECT_EQ(positive, 9);
  EXPECT_TRUE(RE2::FullMatch("-32768 ffff", "(.+) (.+)", &number,
                             RE2::Hex(&positive)));
  EXPECT_EQ(number, -32768);
  EXPECT_EQ(positive, 65535);
}

TEST(Wrapper, RewriteUsesAtMostNineCaptures) {
  const RE2 re("(a)(b)(c)(d)(e)(f)(g)(h)(i)");
  std::string text = "abcdefghi";
  std::string out;
  EXPECT_TRUE(RE2::Extract(text, re, R"(\9\10)", &out));
  EXPECT_EQ(out, "ia0");
  EXPECT_TRUE(RE2::Replace(&text, re, R"(\9\10)"));
  EXPECT_EQ(text, "ia0");
  text = "abcdefghiabcdefghi";
  EXPECT_EQ(RE2::GlobalReplace(&text, re, R"(\9\10)"), 2);
  EXPECT_EQ(text, "ia0ia0");
}

TEST(Wrapper, NamesReferToTheLeftmostGroup) {
  using Names = std::map<int, std::string>;
  using Groups = std::map<std::string, int>;
  const RE2 re("(?P<1x>a)(?P<n>b)(?P<n>c)");
  EXPECT_EQ(re.CapturingGroupNames(), (Names{{1, "1x"}, {2, "n"}, {3, "n"}}));
  EXPECT_EQ(re.NamedCapturingGroups(), (Groups{{"1x", 1}, {"n", 2}}));
  // A group under {0} keeps its name.
  const RE2 zero("(?P<n>a){0}(?P<n>b)");
  EXPECT_EQ(zero.CapturingGroupNames(), (Names{{1, "n"}, {2, "n"}}));
  EXPECT_EQ(zero.NamedCapturingGroups(), (Groups{{"n", 1}}));
}

TEST(Wrapper, FullMatchPreservesRangeContext) {
  const RE2 word(R"(a\b)");
  EXPECT_FALSE(word.Match("ab", 0, 1, RE2::ANCHOR_BOTH, nullptr, 0));
  EXPECT_TRUE(word.Match("a!", 0, 1, RE2::ANCHOR_BOTH, nullptr, 0));

  const RE2 branches(R"((a)|(ab)\B)");
  re2::StringPiece groups[3];
  ASSERT_TRUE(branches.Match("xabc", 1, 3, RE2::ANCHOR_BOTH, groups, 3));
  EXPECT_EQ(groups[0], "ab");
  EXPECT_EQ(groups[1].data(), nullptr);
  EXPECT_EQ(groups[2], "ab");
}

TEST(Wrapper, ConsumeAdvancesTheOriginalView) {
  re2::StringPiece input = "abc";
  ASSERT_TRUE(RE2::Consume(&input, "a(b)", &input));
  ASSERT_EQ(input.size(), 1u);
  EXPECT_EQ(input, "c");
  input = "zabc";
  ASSERT_TRUE(RE2::FindAndConsume(&input, "a(b)", &input));
  ASSERT_EQ(input.size(), 1u);
  EXPECT_EQ(input, "c");

  input = "abc";
  int number;
  ASSERT_FALSE(RE2::Consume(&input, "a(b)(.)", &input, &number));
  EXPECT_EQ(input, "abc");
}

TEST(Wrapper, NegativeArgumentCountLeavesInputAlone) {
  re2::StringPiece input = "abc";
  ASSERT_FALSE(RE2::ConsumeN(&input, "a", nullptr, -1));
  ASSERT_FALSE(RE2::FindAndConsumeN(&input, "b", nullptr, -1));
  EXPECT_EQ(input, "abc");
}

TEST(Wrapper, IgnoredCapturesStillCountTowardsArity) {
  const RE2 re("(a)(b)(c)");
  std::string piece;
  EXPECT_TRUE(RE2::FullMatch("abc", re, nullptr, &piece, nullptr));
  EXPECT_EQ(piece, "b");
  const RE2::Arg capture(&piece);
  const RE2::Arg* args[] = {nullptr, &capture, nullptr};
  piece.clear();
  EXPECT_TRUE(RE2::FullMatchN("abc", re, args, 3));
  EXPECT_EQ(piece, "b");
  EXPECT_TRUE(RE2::FullMatchN("abc", re, nullptr, 3));
  EXPECT_FALSE(RE2::FullMatchN("abc", re, nullptr, 4));
  EXPECT_FALSE(RE2::FullMatch("abc", re, nullptr, nullptr, nullptr, nullptr));
  EXPECT_FALSE(RE2::FullMatch("abc", re, static_cast<int*>(nullptr)));

  re2::StringPiece input = "abcde";
  EXPECT_TRUE(RE2::Consume(&input, re, nullptr, static_cast<void*>(nullptr)));
  EXPECT_EQ(input, "de");
}

TEST(Wrapper, SetReusesTheOutputVector) {
  RE2::Set set(RE2::DefaultOptions, RE2::UNANCHORED);
  ASSERT_EQ(set.Add("a", nullptr), 0);
  ASSERT_EQ(set.Add("b", nullptr), 1);
  ASSERT_TRUE(set.Compile());
  std::vector<int> matches;
  ASSERT_TRUE(set.Match("ab", &matches));
  EXPECT_EQ(matches, (std::vector<int>{0, 1}));
  ASSERT_TRUE(set.Match("b", &matches));
  EXPECT_EQ(matches, (std::vector<int>{1}));
  ASSERT_FALSE(set.Match("x", &matches));
  EXPECT_TRUE(matches.empty());
}

TEST(Wrapper, ExtractReadsRewriteBeforeUpdatingOutput) {
  std::string rewrite = R"(\1)";
  ASSERT_TRUE(RE2::Extract("abc", "(a)", rewrite, &rewrite));
  EXPECT_EQ(rewrite, "a");
}

TEST(Wrapper, RewriteBoundaries) {
  const char slash[] = {'\\'};
  EXPECT_EQ(RE2::MaxSubmatch({slash, sizeof slash}), 0);
  std::string text;
  EXPECT_EQ(RE2::GlobalReplace(&text, "", "-"), 1);
  EXPECT_EQ(text, "-");
  text = "é";
  EXPECT_EQ(RE2::GlobalReplace(&text, "", "-"), 2);
  EXPECT_EQ(text, "-é-");
}

TEST(Wrapper, SetSelfMove) {
  RE2::Set set(RE2::DefaultOptions, RE2::UNANCHORED);
  ASSERT_EQ(set.Add("a", nullptr), 0);
  RE2::Set& alias = set;
  set = std::move(alias);
  ASSERT_TRUE(set.Compile());
  set = std::move(alias);
  EXPECT_EQ(set.Size(), 1);
  EXPECT_TRUE(set.Match("cat", nullptr));
}

TEST(Wrapper, MoveUncompiledSet) {
  RE2::Set source(RE2::DefaultOptions, RE2::ANCHOR_BOTH);
  EXPECT_EQ(source.Add("a", nullptr), 0);
  RE2::Set target(RE2::DefaultOptions, RE2::UNANCHORED);
  ASSERT_TRUE(target.Compile());
  target = std::move(source);
  EXPECT_EQ(target.Add("b", nullptr), 1);
  ASSERT_TRUE(target.Compile());
  EXPECT_TRUE(target.Match("b", nullptr));
  EXPECT_FALSE(target.Match("ab", nullptr));
  EXPECT_EQ(source.Size(), 0);
  ASSERT_TRUE(source.Compile());
  EXPECT_FALSE(source.Match("a", nullptr));
}

#if defined(__has_feature)
#if __has_feature(memory_sanitizer)
TEST(MemorySanitizer, ReportsUninitializedInput) {
  const std::unique_ptr<char[]> data(new char[8]);
  const re2::StringPiece input(data.get(), 8);
  const char* const report = "use-of-uninitialized-value";
  const RE2 re("a+b");
  RE2::Set set(RE2::DefaultOptions, RE2::UNANCHORED);
  EXPECT_DEATH(RE2{input}, report);
  EXPECT_DEATH(RE2::PartialMatch(input, re), report);
  EXPECT_DEATH(set.Add(input, nullptr), report);
  ASSERT_EQ(set.Add("a", nullptr), 0);
  ASSERT_TRUE(set.Compile());
  EXPECT_DEATH(set.Match(input, nullptr), report);
}

TEST(MemorySanitizer, ChecksOnlyTheSearchedRange) {
  const std::unique_ptr<char[]> data(new char[8]);
  data[2] = 'a';
  data[3] = 'b';
  const re2::StringPiece input(data.get(), 8);
  EXPECT_TRUE(RE2("a+b").Match(input, 2, 4, RE2::ANCHOR_BOTH, nullptr, 0));
}
#endif
#endif

}  // namespace
