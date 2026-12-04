// C functions over the C++ wrapper's RE2 (crates/ru-re2-cpp/cpp, in
// namespace ru_re2), for fuzz/src/cpp.rs. Spans are byte offsets from the
// start of the text. An unset group has SIZE_MAX for both ends.

#include <algorithm>
#include <string>
#include <vector>

#include "capi.h"
#include "ru_re2/re2.h"

using ru_re2::RE2;
using ru_re2::StringPiece;

namespace {

void Spans(StringPiece text, const StringPiece* groups, int n, size_t* slots) {
  for (int i = 0; i < n; i++) {
    bool set = groups[i].data() != nullptr;
    slots[2 * i] = set ? groups[i].data() - text.data() : SIZE_MAX;
    slots[2 * i + 1] = set ? slots[2 * i] + groups[i].size() : SIZE_MAX;
  }
}

}  // namespace

extern "C" {

// Receives output. `out` is the caller's buffer.
typedef void (*ru_re2_fuzz_sink)(void* out, const char* data, size_t len);

RE2* ru_re2_fuzz_new(const char* pattern, size_t len,
                     const ru_re2_internal_options* capi) {
  RE2::Options options;
  options.set_encoding(capi->encoding == RE2::Options::EncodingLatin1
                           ? RE2::Options::EncodingLatin1
                           : RE2::Options::EncodingUTF8);
  options.set_case_sensitive(capi->case_sensitive);
  options.set_dot_nl(capi->dot_nl);
  options.set_never_nl(capi->never_nl);
  options.set_never_capture(capi->never_capture);
  options.set_literal(capi->literal);
  options.set_posix_syntax(capi->posix_syntax);
  options.set_longest_match(capi->longest_match);
  options.set_perl_classes(capi->perl_classes);
  options.set_word_boundary(capi->word_boundary);
  options.set_one_line(capi->one_line);
  options.set_log_errors(false);
  return new RE2(StringPiece(pattern, len), options);
}

void ru_re2_fuzz_free(RE2* re) { delete re; }

// Calls RE2::Match with n submatches and writes their spans to 2 * n slots.
bool ru_re2_fuzz_match(const RE2* re, const char* text, size_t len, size_t startpos,
                       size_t endpos, int anchor, int n, size_t* slots) {
  StringPiece view(text, len);
  std::vector<StringPiece> groups(n);
  if (!re->Match(view, startpos, endpos, static_cast<RE2::Anchor>(anchor), groups.data(), n))
    return false;
  Spans(view, groups.data(), n, slots);
  return true;
}

// Returns the number of groups whose spans ru_re2_fuzz_consume writes, 2 slots
// each. This is NumberOfCapturingGroups, or 0 for a pattern that did not
// compile.
int ru_re2_fuzz_groups(const RE2* re) { return std::max(0, re->NumberOfCapturingGroups()); }

// Calls RE2::FindAndConsume (if find is true) or RE2::Consume on text, with a
// StringPiece for each group. Writes the number of bytes consumed to
// `consumed` and the groups' spans, from group 1, to the
// 2 * ru_re2_fuzz_groups(re) slots.
bool ru_re2_fuzz_consume(const RE2* re, bool find, const char* text, size_t len,
                         size_t* consumed, size_t* slots) {
  const StringPiece view(text, len);
  StringPiece input = view;
  int n = ru_re2_fuzz_groups(re);
  std::vector<StringPiece> groups(n);
  std::vector<RE2::Arg> args;
  for (StringPiece& group : groups) args.emplace_back(&group);
  std::vector<const RE2::Arg*> pointers;
  for (const RE2::Arg& arg : args) pointers.push_back(&arg);
  bool found = find ? RE2::FindAndConsumeN(&input, *re, pointers.data(), n)
                    : RE2::ConsumeN(&input, *re, pointers.data(), n);
  if (!found)
    return false;
  *consumed = len - input.size();
  Spans(view, groups.data(), n, slots);
  return true;
}

// Calls RE2::Replace (which = 0), RE2::GlobalReplace (1) or RE2::Extract (2).
// Returns the count or result, and passes the resulting text to `sink`.
int ru_re2_fuzz_rewrite(const RE2* re, int which, const char* text, size_t len,
                        const char* rewrite, size_t rewrite_len, ru_re2_fuzz_sink sink,
                        void* out) {
  std::string result(text, len);
  const StringPiece view(rewrite, rewrite_len);
  int count = which == 0   ? RE2::Replace(&result, *re, view)
              : which == 1 ? RE2::GlobalReplace(&result, *re, view)
                           : RE2::Extract(StringPiece(text, len), *re, view, &result);
  sink(out, result.data(), result.size());
  return count;
}

}  // extern "C"
