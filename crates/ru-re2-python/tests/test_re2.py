# Copyright (c) CurioSwitch (oss@curioswitch.org)
# SPDX-License-Identifier: MIT

# Includes work from:
#
# Copyright 2019 The RE2 Authors.  All Rights Reserved.
# Use of this source code is governed by a BSD-style
# license that can be found in the LICENSE file.

"""Port of RE2's `python/re2_test.py`.

Cases that the other test files cover are left out.
"""

from __future__ import annotations

import pytest

import ru_re2

HELLO = "Hello, world."
SYMBOLS = "(?P<S>[\u2600-\u26ff]+).*?(?P<P>[^\\s\\w]+)"

# Most cases apply to both text types.
both_types = pytest.mark.parametrize("convert", [str, str.encode])


def convert_all(convert, value):
    """Convert each str in nested lists and tuples."""
    if isinstance(value, str):
        return convert(value)
    if isinstance(value, (list, tuple)):
        return type(value)(convert_all(convert, item) for item in value)
    return value


def spans(match):
    return match and [match.span(group) for group in range(match.re.groups + 1)]


@pytest.mark.parametrize("name", ru_re2.Options.NAMES)
def test_option(name):
    options = ru_re2.Options()
    value = getattr(options, name)
    if isinstance(value, ru_re2.Options.Encoding):
        value = ru_re2.Options.Encoding.LATIN1
    elif isinstance(value, bool):
        value = not value
    else:
        value += 1
    assert getattr(options, name) != value
    setattr(options, name, value)
    assert getattr(options, name) == value


@both_types
def test_compile(convert):
    regexp = ru_re2.compile(convert("(foo*)(?P<bar>qux+)"))
    assert ru_re2.compile(regexp) is regexp
    assert regexp.groups == 2
    assert regexp.groupindex == {convert("bar"): 2}


def test_program_sizes():
    regexp = ru_re2.compile("a+b")
    assert (regexp.programsize, regexp.reverseprogramsize) == (7, 7)


@both_types
@pytest.mark.parametrize(
    ("pattern", "text", "expected", "matching"),
    [
        (r"\d+", HELLO, None, ()),
        (r"\s+", HELLO, [(6, 7)], ("search",)),
        (r"\w+", HELLO, [(0, 5)], ("search", "match")),
        (r"(\d+)?", HELLO, [(0, 0), (-1, -1)], ("search", "match")),
        (
            "youtube(_device|_md|_gaia|_multiday|_multiday_gaia)?",
            "youtube_ads",
            [(0, 7), (-1, -1)],
            ("search", "match"),
        ),
    ],
)
def test_search_match_and_fullmatch(convert, pattern, text, expected, matching):
    for name in ("search", "match", "fullmatch"):
        match = getattr(ru_re2, name)(convert(pattern), convert(text))
        assert spans(match) == (expected if name in matching else None), name


def test_bounds_outside_the_text():
    regexp = ru_re2.compile(".*")
    text = "I \u2665 RE2!"
    assert regexp.search(text, pos=-100).pos == 0
    assert regexp.search(text, pos=100).pos == 8
    assert regexp.search(text, endpos=-100).endpos == 0
    assert regexp.search(text, endpos=100).endpos == 8
    assert regexp.search(text, pos=100, endpos=-100) is None


@both_types
@pytest.mark.parametrize(
    ("pattern", "text", "expected"),
    [
        ("", "", [(0, 0)]),
        ("", "x", [(0, 0), (1, 1)]),
        ("", "xy", [(0, 0), (1, 1), (2, 2)]),
        (".", "xy", [(0, 1), (1, 2)]),
        ("x", "xy", [(0, 1)]),
        ("y", "xy", [(1, 2)]),
        ("z", "xy", []),
        (r"\w*", HELLO, [(0, 5), (5, 5), (6, 6), (7, 12), (12, 12), (13, 13)]),
    ],
)
def test_finditer(convert, pattern, text, expected):
    matches = ru_re2.finditer(convert(pattern), convert(text))
    assert [match.span() for match in matches] == expected


@pytest.mark.parametrize(
    ("convert", "expected"), [(str, [(0, 1), (2, 3)]), (str.encode, [(0, 3), (4, 7)])]
)
def test_finditer_with_utf8(convert, expected):
    matches = ru_re2.finditer(convert(r"\p{Lo}"), convert("\u0ca0_\u0ca0"))
    assert [match.span() for match in matches] == expected


@both_types
@pytest.mark.parametrize(
    ("pattern", "text", "expected"),
    [
        (r"\w\w+", HELLO, ["Hello", "world"]),
        (r"(\w)\w+", HELLO, ["H", "w"]),
        (r"(\w)(\w+)", HELLO, [("H", "ello"), ("w", "orld")]),
        (r"(\w)(\w+)?", "Hello, w.", [("H", "ello"), ("w", "")]),
    ],
)
def test_findall(convert, pattern, text, expected):
    found = ru_re2.findall(convert(pattern), convert(text))
    assert found == convert_all(convert, expected)


@both_types
@pytest.mark.parametrize(
    ("pattern", "maxsplit", "expected"),
    [
        (r"\W+", -1, [HELLO]),
        (r"\W+", 0, ["Hello", "world", ""]),
        (r"\W+", 1, ["Hello", "world."]),
        (r"(\W+)", -1, [HELLO]),
        (r"(\W+)", 0, ["Hello", ", ", "world", ".", ""]),
        (r"(\W+)", 1, ["Hello", ", ", "world."]),
    ],
)
def test_split(convert, pattern, maxsplit, expected):
    pieces = ru_re2.split(convert(pattern), convert(HELLO), maxsplit)
    assert pieces == convert_all(convert, expected)


def upper(match):
    return match.group().upper()


@both_types
@pytest.mark.parametrize(
    ("pattern", "repl", "text", "count", "expected"),
    [
        (r"\w+", upper, HELLO, -1, (HELLO, 0)),
        (r"\w+", upper, HELLO, 0, ("HELLO, WORLD.", 2)),
        (r"\w+", upper, HELLO, 1, ("HELLO, world.", 1)),
        (r"\w+", "MEEP", HELLO, -1, (HELLO, 0)),
        (r"\w+", "MEEP", HELLO, 0, ("MEEP, MEEP.", 2)),
        (r"\w+", "MEEP", HELLO, 1, ("MEEP, world.", 1)),
        (r"\\", r"\\\\", "Hello,\\world.", 0, (r"Hello,\\world.", 1)),
    ],
)
def test_subn_and_sub(convert, pattern, repl, text, count, expected):
    args = *convert_all(convert, (pattern, repl, text)), count
    expected = convert_all(convert, expected)
    assert ru_re2.subn(*args) == expected
    assert ru_re2.sub(*args) == expected[0]


@both_types
def test_escape(convert):
    assert ru_re2.escape(convert("a*b+c?")) == convert(r"a\*b\+c\?")


@pytest.mark.parametrize(
    ("template", "expected"),
    [
        (r"\1\n\2", "\u2665\n!"),
        (r"\g<1>\n\g<2>", "\u2665\n!"),
        (r"\g<S>\n\g<P>", "\u2665\n!"),
        (r"\\1\\2\n\1\2", "\\1\\2\n\u2665!"),
    ],
)
def test_expand(template, expected):
    assert ru_re2.search(SYMBOLS, "I \u2665 RE2!\n").expand(template) == expected


@pytest.mark.parametrize(
    ("template", "expected"),
    [
        (r"\g<0>", "Hello"),
        (r"\g<10>", "Hello"),
        (r"\0", "\0"),
        (r"\00", "\0"),
        (r"\000", "\0"),
        (r"\0000", "\0" + "0"),
        (r"\1", ""),
        (r"\10", "Hello"),
        (r"\100", "@"),
        (r"\1000", "@0"),
    ],
)
def test_expand_with_octal(template, expected):
    match = ru_re2.search(r"()()()()()()()()()(\w+)", HELLO)
    assert match.expand(template + r"\n") == expected + "\n"


def test_groups():
    text = "Hello, world.\nI \u2665 RE2!\nGoodbye, world.\n"
    match = ru_re2.search(SYMBOLS, text)
    assert match.group() == "\u2665 RE2!"
    for group, expected in [
        (0, "\u2665 RE2!"),
        (1, "\u2665"),
        (2, "!"),
        ("S", "\u2665"),
        ("P", "!"),
    ]:
        assert match[group] == match.group(group) == expected
    assert match.group(1, 2) == match.group("S", "P") == ("\u2665", "!")
    assert match.groups() == ("\u2665", "!")
    assert match.groupdict() == {"S": "\u2665", "P": "!"}


@pytest.mark.parametrize("method", ["group", "start", "end", "span"])
@pytest.mark.parametrize("group", [-1, 3, 2**70, "X"])
def test_group_out_of_range(method, group):
    match = ru_re2.search(SYMBOLS, "I \u2665 RE2!\n")
    with pytest.raises(IndexError):
        getattr(match, method)(group)


@pytest.mark.parametrize(
    ("pattern", "lastgroup"),
    [("(?P<one>(a)(b))((c)(d))", None), ("(?P<one>(a)(b))(?P<four>(c)(d))", "four")],
)
def test_lastindex_and_lastgroup(pattern, lastgroup):
    match = ru_re2.search(pattern, "foo abcd qux")
    assert (match.lastindex, match.lastgroup) == (4, lastgroup)


@pytest.mark.parametrize(
    ("kind", "expected"),
    [("SearchSet", [1, 2]), ("MatchSet", [2]), ("FullMatchSet", None)],
)
def test_set(kind, expected):
    patterns = getattr(ru_re2.Set, kind)()
    assert [patterns.Add(p) for p in (r"\d+", r"\s+", r"\w+")] == [0, 1, 2]
    with pytest.raises(ru_re2.error):
        patterns.Add("(MEEP")
    patterns.Compile()
    assert patterns.Match(HELLO) == expected
