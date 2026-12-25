# Copyright (c) CurioSwitch (oss@curioswitch.org)
# SPDX-License-Identifier: MIT

"""Type-check representative uses of the public API with all three checkers."""

# Report deprecated names, and ignore comments that suppress nothing.
# mypy: enable-error-code="deprecated", warn-unused-ignores
# pyright: reportDeprecated=true, reportUnnecessaryTypeIgnoreComment=true

from __future__ import annotations

import copy
import re
from typing import Any, assert_type

import ru_re2


def test_text_and_bytes() -> None:
    regexp = ru_re2.compile(r"(?P<number>\d+)")
    assert_type(regexp.groupindex["number"], int)
    assert_type(ru_re2.compile(regexp), ru_re2.Regexp)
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
    assert_type(ru_re2.Set.fullmatchset(), ru_re2.Set)
    assert_type(ru_re2.Set.matchset(re.IGNORECASE), ru_re2.Set)
    patterns = ru_re2.Set.searchset(ru_re2.Options(literal=True))
    assert_type(patterns, ru_re2.Set)
    assert_type(patterns.add("a."), int)
    patterns.compile()
    assert_type(patterns.match("a."), list[int] | None)


def test_options() -> None:
    assert_type(ru_re2.Options.NAMES, tuple[str, ...])
    options = ru_re2.Options(encoding=ru_re2.Options.Encoding.LATIN1)
    assert_type(options.encoding, ru_re2.Options.Encoding)
    options.case_sensitive = False
    regexp = ru_re2.compile(b"a", options)
    assert_type(regexp.options.case_sensitive, bool)
    assert_type(regexp.pattern, str | bytes)
    assert_type(ru_re2.escape(b"a"), bytes)


def test_deprecated_names() -> None:
    # The checkers must report each of these, but nothing warns at runtime.
    ru_re2.Set.MatchSet()  # type: ignore[deprecated]  # ty: ignore[deprecated]
    ru_re2.Set.FullMatchSet()  # type: ignore[deprecated]  # ty: ignore[deprecated]
    patterns = ru_re2.Set.SearchSet()  # type: ignore[deprecated]  # ty: ignore[deprecated]
    assert_type(patterns, ru_re2.Set)
    assert_type(patterns.Add("a"), int)  # type: ignore[deprecated]  # ty: ignore[deprecated]
    patterns.Compile()  # type: ignore[deprecated]  # ty: ignore[deprecated]
    assert_type(patterns.Match("a"), list[int] | None)  # type: ignore[deprecated]  # ty: ignore[deprecated]
    try:
        ru_re2.compile("(")
    except ru_re2.error as error:  # type: ignore[deprecated]  # ty: ignore[deprecated]
        assert_type(error.args, tuple[Any, ...])


def test_google_type_names() -> None:
    regexp: ru_re2._Regexp = ru_re2.compile("a")
    assert_type(regexp, ru_re2.Regexp)
    match: ru_re2._Match[str] | None = regexp.search("a")
    assert_type(match, ru_re2.Match[str] | None)
