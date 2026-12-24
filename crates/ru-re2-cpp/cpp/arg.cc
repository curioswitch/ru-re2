// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

// Includes work from:
//
// Copyright 2003-2009 The RE2 Authors.  All Rights Reserved.
// Use of this source code is governed by a BSD-style
// license that can be found in the LICENSE file.

// The parsers for RE2::Arg, taken from RE2's re2/re2.cc.

#include <errno.h>
#include <stddef.h>
#include <stdlib.h>
#include <string.h>

#include <limits>
#include <string>
#include <type_traits>

#include "internal.h"

RU_RE2_NAMESPACE_BEGIN

namespace {

bool ascii_isspace(char c) { return c == ' ' || ('\t' <= c && c <= '\r'); }

}  // namespace

/***** Parsers for various types *****/

namespace re2_internal {

template <>
bool Parse(const char* /*str*/, size_t /*n*/, void* dest) {
  // We fail if somebody asked us to store into a non-NULL void* pointer
  return (dest == NULL);
}

template <>
bool Parse(const char* str, size_t n, std::string* dest) {
  if (dest == NULL) return true;
  dest->assign(str, n);
  return true;
}

template <>
bool Parse(const char* str, size_t n, StringPiece* dest) {
  if (dest == NULL) return true;
  *dest = StringPiece(str, n);
  return true;
}

template <typename T>
static bool ParseChar(const char* str, size_t n, T* dest) {
  if (n != 1) return false;
  if (dest != nullptr) *dest = static_cast<T>(str[0]);
  return true;
}

template <>
bool Parse(const char* str, size_t n, char* dest) {
  return ParseChar(str, n, dest);
}

template <>
bool Parse(const char* str, size_t n, signed char* dest) {
  return ParseChar(str, n, dest);
}

template <>
bool Parse(const char* str, size_t n, unsigned char* dest) {
  return ParseChar(str, n, dest);
}

// REQUIRES "buf" must have length at least nbuf.
// Copies "str" into "buf" and null-terminates.
// Returns buf and updates *np on success, or nullptr on invalid input.
static const char* TerminateNumber(char* buf, size_t nbuf, const char* str,
                                   size_t* np, bool accept_spaces) {
  size_t n = *np;
  if (n == 0) return nullptr;
  if (ascii_isspace(*str)) {
    // We are less forgiving than the strtoxxx() routines and do not
    // allow leading spaces. We do allow leading spaces for floats.
    if (!accept_spaces) {
      return nullptr;
    }
    while (n > 0 && ascii_isspace(*str)) {
      n--;
      str++;
    }
  }

  // Although buf has a fixed maximum size, we can still handle
  // arbitrarily large integers correctly by omitting leading zeros.
  // (Numbers that are still too long will be out of range.)
  // Before deciding whether str is too long,
  // remove leading zeros with s/000+/00/.
  // Leaving the leading two zeros in place means that
  // we don't change 0000x123 (invalid) into 0x123 (valid).
  // Skip over leading - before replacing.
  bool neg = false;
  if (n >= 1 && str[0] == '-') {
    neg = true;
    n--;
    str++;
  }

  if (n >= 3 && str[0] == '0' && str[1] == '0') {
    while (n >= 3 && str[2] == '0') {
      n--;
      str++;
    }
  }

  if (neg) {  // make room in buf for -
    n++;
    str--;
  }

  if (n > nbuf-1) return nullptr;

  memmove(buf, str, n);
  if (neg) {
    buf[0] = '-';
  }
  buf[n] = '\0';
  *np = n;
  return buf;
}

// Validate even when the caller supplied a null destination. Only write
// the result after the entire input and the destination range check out.
template <typename T, typename Convert>
static bool ParseFloat(const char* str, size_t n, T* dest, Convert convert) {
  char buf[201];  // At most 200 characters plus the terminator.
  str = TerminateNumber(buf, sizeof buf, str, &n, true);
  if (str == nullptr) return false;
  char* end;
  errno = 0;
  const T value = convert(str, &end);
  if (errno || end != str + n) return false;
  if (dest != nullptr) *dest = value;
  return true;
}

template <>
bool Parse(const char* str, size_t n, float* dest) {
  return ParseFloat(str, n, dest, strtof);
}

template <>
bool Parse(const char* str, size_t n, double* dest) {
  return ParseFloat(str, n, dest, strtod);
}

template <typename T, typename Convert>
static bool ParseInteger(const char* str, size_t n, T* dest, int radix,
                         Convert convert) {
  char buf[33];  // At most 32 characters plus the terminator.
  str = TerminateNumber(buf, sizeof buf, str, &n, false);
  if (str == nullptr) return false;
  // strtoul and strtoull accept negative numbers. RE2 rejects them.
  if (std::is_unsigned_v<T> && str[0] == '-') return false;

  char* end;
  errno = 0;
  const auto value = convert(str, &end, radix);
  if (errno || end != str + n) return false;
  if (value < (std::numeric_limits<T>::min)() ||
      value > (std::numeric_limits<T>::max)()) return false;
  if (dest != nullptr) *dest = static_cast<T>(value);
  return true;
}

template <>
bool Parse(const char* str, size_t n, short* dest, int radix) {
  return ParseInteger(str, n, dest, radix, strtol);
}

template <>
bool Parse(const char* str, size_t n, unsigned short* dest, int radix) {
  return ParseInteger(str, n, dest, radix, strtoul);
}

template <>
bool Parse(const char* str, size_t n, int* dest, int radix) {
  return ParseInteger(str, n, dest, radix, strtol);
}

template <>
bool Parse(const char* str, size_t n, unsigned int* dest, int radix) {
  return ParseInteger(str, n, dest, radix, strtoul);
}

template <>
bool Parse(const char* str, size_t n, long* dest, int radix) {
  return ParseInteger(str, n, dest, radix, strtol);
}

template <>
bool Parse(const char* str, size_t n, unsigned long* dest, int radix) {
  return ParseInteger(str, n, dest, radix, strtoul);
}

template <>
bool Parse(const char* str, size_t n, long long* dest, int radix) {
  return ParseInteger(str, n, dest, radix, strtoll);
}

template <>
bool Parse(const char* str, size_t n, unsigned long long* dest, int radix) {
  return ParseInteger(str, n, dest, radix, strtoull);
}

}  // namespace re2_internal

RU_RE2_NAMESPACE_END
