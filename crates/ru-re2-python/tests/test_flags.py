# Copyright (c) CurioSwitch (oss@curioswitch.org)
# SPDX-License-Identifier: MIT

"""Test the Python `re` flags supported by ru-re2."""

from __future__ import annotations

import re

import pytest

import ru_re2

TEXT = "Ab\naB"
# For each flag, a pattern that matches TEXT only when the flag is set.
ACCEPTED = [
    (re.IGNORECASE, "bA|^ab", (0, 2)),
    (re.DOTALL, "b.a", (1, 4)),
    (re.MULTILINE, "^aB$", (3, 5)),
]


@pytest.mark.parametrize("convert", [str, str.encode])
@pytest.mark.parametrize(("flag", "pattern", "expected"), ACCEPTED)
def test_accepted(flag, pattern, expected, convert):
    pattern, text = convert(pattern), convert(TEXT)
    assert ru_re2.search(pattern, text) is None
    regexps = [
        ru_re2.compile(pattern, flag),
        ru_re2.compile(pattern, int(flag)),
        ru_re2.compile(pattern, flags=flag),
        ru_re2.compile(pattern, 0, flag),
        ru_re2.compile(pattern, None, flag),
    ]
    assert len(set(regexps)) == 1  # one cache entry
    assert regexps[0].search(text).span() == expected
    assert regexps[0].flags == (flag | re.UNICODE if isinstance(pattern, str) else flag)
    assert ru_re2.search(pattern, text, flag).span() == expected
    assert ru_re2.search(pattern, text, flags=flag).span() == expected


def test_every_function_takes_flags():
    for options in ({"options": re.IGNORECASE}, {"flags": re.IGNORECASE}):
        assert ru_re2.match("a", "A", **options)
        assert ru_re2.fullmatch("a", "A", **options)
        assert ru_re2.findall("a", "aA", **options) == ["a", "A"]
        assert len(list(ru_re2.finditer("a", "aA", **options))) == 2
        assert ru_re2.split("x", "aXb", **options) == ["a", "b"]
        assert ru_re2.sub("x", "-", "aXb", **options) == "a-b"
        assert ru_re2.subn("x", "-", "aXb", **options) == ("a-b", 1)
        for kind in (
            ru_re2.Set.searchset,
            ru_re2.Set.matchset,
            ru_re2.Set.fullmatchset,
        ):
            patterns = kind(**options)
            patterns.add("a")
            patterns.compile()
            assert patterns.match("A") == [0]


def test_combined():
    flags = re.IGNORECASE | re.DOTALL | re.MULTILINE | re.UNICODE
    regexp = ru_re2.compile("^b.ab$", flags)
    assert regexp.search("a\nB\nAB\n").span() == (2, 6)
    assert regexp.flags == flags
    assert (regexp.options.case_sensitive, regexp.options.dot_nl) == (False, True)
    patterns = ru_re2.Set.searchset(re.MULTILINE)
    patterns.add("^b$")
    patterns.compile()
    assert patterns.match("a\nb\nc") == [0]


def test_unicode():
    assert ru_re2.compile("a", re.UNICODE) is not None
    with pytest.raises(ru_re2.PatternError, match=r"unsupported flags: re\.UNICODE"):
        ru_re2.compile(b"a", re.UNICODE)
    # A set has patterns of both types.
    patterns = ru_re2.Set.searchset(re.UNICODE)
    assert [patterns.add("a"), patterns.add(b"a")] == [0, 1]


@pytest.mark.parametrize(
    "flag", [re.VERBOSE, re.LOCALE, re.DEBUG, re.ASCII, 1 << 20, -1]
)
@pytest.mark.parametrize("pattern", ["a", b"a"])
def test_rejected(flag, pattern):
    for flags in (flag, flag | re.IGNORECASE):
        with pytest.raises(ru_re2.PatternError, match="unsupported flags"):
            ru_re2.compile(pattern, flags)
    with pytest.raises(ru_re2.PatternError, match="unsupported flags"):
        ru_re2.compile(pattern, flags=flag)
    with pytest.raises(ru_re2.PatternError, match="unsupported flags"):
        ru_re2.Set.searchset(flags=flag)


@pytest.mark.parametrize("flags", ["2", 2.5, None])
def test_flags_are_integers(flags):
    for function in (lambda **o: ru_re2.compile("a", **o), ru_re2.Set.searchset):
        with pytest.raises(TypeError):
            function(flags=flags)


def test_with_options():
    for function in (lambda **o: ru_re2.compile("a", **o), ru_re2.Set.searchset):
        for options in (ru_re2.Options(), re.DOTALL):
            with pytest.raises(ru_re2.PatternError, match="options and flags"):
                function(options=options, flags=re.IGNORECASE)
    regexp = ru_re2.compile("a")
    for options in (ru_re2.Options(), re.IGNORECASE, re.UNICODE):
        with pytest.raises(ru_re2.PatternError, match="already compiled"):
            ru_re2.compile(regexp, options)
    assert ru_re2.compile(regexp, 0) is regexp


def test_flags():
    assert ru_re2.compile("a").flags == 32
    assert ru_re2.compile(b"a").flags == 0
    # Unlike re, only the flags given count.
    assert ru_re2.compile("(?i)a").flags == 32
    explicit = ru_re2.compile("a", ru_re2.Options(case_sensitive=False))
    flagged = ru_re2.compile("a", re.IGNORECASE)
    assert explicit.flags == re.UNICODE
    assert flagged.flags == re.UNICODE | re.IGNORECASE
    assert explicit.options.case_sensitive is flagged.options.case_sensitive is False
