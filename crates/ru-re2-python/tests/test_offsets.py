# Copyright (c) CurioSwitch (oss@curioswitch.org)
# SPDX-License-Identifier: MIT

"""Character offsets in UTF-8 text."""

from __future__ import annotations

import re

import pytest

import ru_re2

# Characters of one to four bytes in UTF-8.
TEXT = "aé€😀 bāc 😀😀é z€ x"
PATTERNS = [r"\S+|\s+", r"(\S)(\S*)", r"[aé😀]+", r"."]


def describe(match):
    if match is None:
        return None
    spans = [match.span(index) for index in range(match.re.groups + 1)]
    return spans, match.group(), match.start(), match.end(), match.pos, match.endpos


def results(regexp, text, pos, endpos):
    return [
        describe(regexp.search(text, pos, endpos)),
        describe(regexp.match(text, pos, endpos)),
        describe(regexp.fullmatch(text, pos, endpos)),
        [describe(match) for match in regexp.finditer(text, pos, endpos)],
        regexp.findall(text, pos, endpos),
    ]


@pytest.mark.parametrize("pattern", PATTERNS)
def test_offsets_match_re(pattern):
    regexp, expected = ru_re2.compile(pattern), re.compile(pattern)
    for pos in range(len(TEXT) + 1):
        for endpos in range(len(TEXT) + 1):
            at = pos, endpos
            assert results(regexp, TEXT, *at) == results(expected, TEXT, *at), at


@pytest.mark.parametrize("pattern", PATTERNS)
def test_offsets_without_pos(pattern):
    def run(module):
        regexp = module.compile(pattern)
        spans = regexp.subn(lambda match: repr(describe(match)), TEXT)
        return spans, regexp.split(TEXT), regexp.sub("-", TEXT)

    assert run(ru_re2) == run(re)


def test_groups_out_of_order():
    # The last iteration sets group 2 before group 1.
    match = ru_re2.search("(?:é(a)|€(b))+", "😀€béa😀")
    assert [match.span(index) for index in range(3)] == [(1, 5), (4, 5), (2, 3)]
    assert match.groups() == ("a", "b")


def test_offsets_of_long_texts():
    text = "é中😀a" * 1000
    matches = list(ru_re2.finditer("(😀)a", text))
    assert [m.span(1) for m in matches] == [(i, i + 1) for i in range(2, 4000, 4)]
    assert matches[-1].span() == (3998, 4000)
    assert ru_re2.compile("a").search(text, 3998, 4000).span() == (3999, 4000)
