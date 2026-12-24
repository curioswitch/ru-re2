// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

// Includes work from:
//
// Copyright 2003-2009 The RE2 Authors.  All Rights Reserved.
// Use of this source code is governed by a BSD-style
// license that can be found in the LICENSE file.

// Replace, GlobalReplace, Extract, QuoteMeta, CheckRewriteString, MaxSubmatch
// and Rewrite come from RE2's re2/re2.cc. They are built on RE2::Match.

#include <stdint.h>

#include <string>

#include "internal.h"

RU_RE2_NAMESPACE_BEGIN

namespace {

// A rewrite can refer only to the whole match and groups 1 through 9.
constexpr int kRewriteGroups = 10;

bool ascii_isdigit(int c) { return '0' <= c && c <= '9'; }

// Returns how many bytes GlobalReplace skips after an empty match at p. It
// matches what RE2's chartorune decodes: a valid UTF-8 sequence of two to
// four bytes, up to U+10FFFF and including surrogates, counts as one
// character. Anything else counts as one byte.
int RuneLength(const char* p, const char* ep) {
  static const uint32_t kMin[] = {0, 0, 0x80, 0x800, 0x10000};
  const unsigned char c = *p;
  const int n = c >= 0xF8 ? 1 : c >= 0xF0 ? 4 : c >= 0xE0 ? 3 : c >= 0xC0 ? 2 : 1;
  if (n == 1 || ep - p < n)
    return 1;
  uint32_t r = c & (0x7F >> n);
  for (int i = 1; i < n; i++) {
    if ((p[i] & 0xC0) != 0x80)
      return 1;
    r = r << 6 | (p[i] & 0x3F);
  }
  return r < kMin[n] || r > 0x10FFFF ? 1 : n;
}

}  // namespace

bool RE2::Replace(std::string* str,
                  const RE2& re,
                  StringPiece rewrite) {
  StringPiece vec[kRewriteGroups];
  const int nvec = 1 + MaxSubmatch(rewrite);
  if (nvec > 1 + re.NumberOfCapturingGroups())
    return false;
  if (!re.Match(*str, 0, str->size(), UNANCHORED, vec, nvec))
    return false;

  std::string s;
  if (!re.Rewrite(&s, rewrite, vec, nvec))
    return false;

  str->replace(vec[0].data() - str->data(), vec[0].size(), s);
  return true;
}

int RE2::GlobalReplace(std::string* str,
                       const RE2& re,
                       StringPiece rewrite) {
  StringPiece vec[kRewriteGroups];
  const int nvec = 1 + MaxSubmatch(rewrite);
  if (nvec > 1 + re.NumberOfCapturingGroups())
    return 0;

  const char* p = str->data();
  const char* ep = p + str->size();
  const char* lastend = NULL;
  std::string out;
  int count = 0;
  while (p <= ep) {
    if (!re.Match(*str, static_cast<size_t>(p - str->data()),
                  str->size(), UNANCHORED, vec, nvec))
      break;
    if (p < vec[0].data())
      out.append(p, vec[0].data() - p);
    if (vec[0].data() == lastend && vec[0].empty()) {
      // Disallow an empty match at the end of the last match. Skip ahead one
      // character in UTF-8 mode, otherwise one byte.
      if (p == ep)
        break;
      int n = re.options().encoding() == RE2::Options::EncodingUTF8
                  ? RuneLength(p, ep)
                  : 1;
      out.append(p, n);
      p += n;
      continue;
    }
    re.Rewrite(&out, rewrite, vec, nvec);
    p = vec[0].data() + vec[0].size();
    lastend = p;
    count++;
  }

  if (count == 0)
    return 0;

  if (p < ep)
    out.append(p, ep - p);
  str->swap(out);
  return count;
}

bool RE2::Extract(StringPiece text,
                  const RE2& re,
                  StringPiece rewrite,
                  std::string* out) {
  StringPiece vec[kRewriteGroups];
  const int nvec = 1 + MaxSubmatch(rewrite);
  if (nvec > 1 + re.NumberOfCapturingGroups())
    return false;
  if (!re.Match(text, 0, text.size(), UNANCHORED, vec, nvec))
    return false;

  out->clear();
  return re.Rewrite(out, rewrite, vec, nvec);
}

std::string RE2::QuoteMeta(StringPiece unquoted) {
  std::string result;
  result.reserve(unquoted.size() << 1);

  // Escape ASCII bytes other than letters, digits and underscores.
  for (size_t ii = 0; ii < unquoted.size(); ++ii) {
    if ((unquoted[ii] < 'a' || unquoted[ii] > 'z') &&
        (unquoted[ii] < 'A' || unquoted[ii] > 'Z') &&
        (unquoted[ii] < '0' || unquoted[ii] > '9') &&
        unquoted[ii] != '_' &&
        // Preserve non-ASCII bytes in both UTF-8 and Latin-1.
        !(unquoted[ii] & 128)) {
      if (unquoted[ii] == '\0') {  // Special handling for null chars.
        // Use a fixed-width escape so a following digit stays literal.
        result += "\\x00";
        continue;
      }
      result += '\\';
    }
    result += unquoted[ii];
  }

  return result;
}

// Checks that the rewrite string is well-formed with respect to this
// regular expression.
bool RE2::CheckRewriteString(StringPiece rewrite,
                             std::string* error) const {
  int max_token = -1;
  for (const char *s = rewrite.data(), *end = s + rewrite.size();
       s < end; s++) {
    int c = *s;
    if (c != '\\') {
      continue;
    }
    if (++s == end) {
      *error = "Rewrite schema error: '\\' not allowed at end.";
      return false;
    }
    c = *s;
    if (c == '\\') {
      continue;
    }
    if (!ascii_isdigit(c)) {
      *error = "Rewrite schema error: "
               "'\\' must be followed by a digit or '\\'.";
      return false;
    }
    int n = (c - '0');
    if (max_token < n) {
      max_token = n;
    }
  }

  if (max_token > NumberOfCapturingGroups()) {
    *error = "Rewrite schema requests " + std::to_string(max_token) +
             " matches, but the regexp only has " +
             std::to_string(NumberOfCapturingGroups()) +
             " parenthesized subexpressions.";
    return false;
  }
  return true;
}

// Returns the maximum submatch needed for the rewrite to be done by Replace().
// E.g. if rewrite == "foo \\2,\\1", returns 2.
int RE2::MaxSubmatch(StringPiece rewrite) {
  int max = 0;
  for (const char *s = rewrite.data(), *end = s + rewrite.size();
       s < end; s++) {
    if (*s == '\\') {
      if (++s == end)
        break;
      int c = *s;
      if (ascii_isdigit(c)) {
        int n = (c - '0');
        if (n > max)
          max = n;
      }
    }
  }
  return max;
}

// Append the "rewrite" string, with backslash substitutions from "vec",
// to string "out".
bool RE2::Rewrite(std::string* out,
                  StringPiece rewrite,
                  const StringPiece* vec,
                  int veclen) const {
  for (const char *s = rewrite.data(), *end = s + rewrite.size();
       s < end; s++) {
    if (*s != '\\') {
      out->push_back(*s);
      continue;
    }
    s++;
    int c = (s < end) ? *s : -1;
    if (ascii_isdigit(c)) {
      int n = (c - '0');
      if (n >= veclen) {
        if (options_.log_errors()) {
          RU_RE2_LOG(ERROR) << "invalid substitution \\" << n
                            << " from " << veclen << " groups";
        }
        return false;
      }
      StringPiece snip = vec[n];
      if (!snip.empty())
        out->append(snip.data(), snip.size());
    } else if (c == '\\') {
      out->push_back('\\');
    } else {
      if (options_.log_errors())
        RU_RE2_LOG(ERROR) << "invalid rewrite pattern: " << rewrite;
      return false;
    }
  }
  return true;
}

RU_RE2_NAMESPACE_END
