# Copyright (c) CurioSwitch (oss@curioswitch.org)
# SPDX-License-Identifier: MIT

"""Type-check representative uses of the public API with all three checkers."""

from __future__ import annotations

import copy
import re
from typing import assert_type

import ru_re2


def test_text_and_bytes() -> None:
    regexp = ru_re2.compile(r"(?P<number>\d+)")
    assert_type(regexp.groupindex["number"], int)
    assert_type(ru_re2.compile(regexp), ru_re2._Regexp)
    text = regexp.search("x42")
    binary = ru_re2.search(regexp, b"x42")
    assert text is not None
    assert binary is not None
    assert_type(text.string, str)
    assert_type(binary.string, bytes)
    assert_type(text.group(), str)
    assert_type(copy.copy(text).group(), str)
    assert_type(text.group(1), str | None)
    assert_type(binary.group(), bytes)
    assert_type(binary[1], bytes | None)
    assert_type(binary.group(0, 1), tuple[bytes | None, ...])
    assert_type(next(regexp.finditer("x42")).group(), str)
    assert_type(next(ru_re2.finditer(regexp, b"x42")).group(), bytes)
    assert_type(text.span(1), tuple[int, int])
    assert_type(binary.expand(rb"<\1>"), bytes)
    assert_type(regexp.sub("-", "x42"), str)
    assert_type(regexp.sub(lambda match: match.group(), "x42"), str)
    assert_type(ru_re2.sub(regexp, lambda match: match.group(), b"x42"), bytes)
    assert_type(ru_re2.subn(regexp, b"-", b"x42"), tuple[bytes, int])


def test_set() -> None:
    assert_type(ru_re2.Set.FullMatchSet(), ru_re2.Set)
    assert_type(ru_re2.Set.MatchSet(re.IGNORECASE), ru_re2.Set)
    patterns = ru_re2.Set.SearchSet(ru_re2.Options(literal=True))
    assert_type(patterns, ru_re2.Set)
    assert_type(patterns.Add("a."), int)
    patterns.Compile()
    assert_type(patterns.Match("a."), list[int] | None)


def test_options() -> None:
    assert_type(ru_re2.Options.NAMES, tuple[str, ...])
    options = ru_re2.Options(encoding=ru_re2.Options.Encoding.LATIN1)
    assert_type(options.encoding, ru_re2.Options.Encoding)
    options.case_sensitive = False
    regexp = ru_re2.compile(b"a", options)
    assert_type(regexp.options.case_sensitive, bool)
    assert_type(regexp.pattern, str | bytes)
    assert_type(ru_re2.escape(b"a"), bytes)
