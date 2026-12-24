# Copyright (c) CurioSwitch (oss@curioswitch.org)
# SPDX-License-Identifier: MIT

"""Replacement callbacks, templates and capture expansion."""

from __future__ import annotations

import pytest

import ru_re2


def test_sub_makes_the_empty_text_first():
    # google-re2 calls type(text)() before it searches. A memoryview raises
    # TypeError there, before a bad group in the template can raise
    # IndexError.
    for pattern in ("a", b"a", "", b""):
        with pytest.raises(TypeError):
            ru_re2.sub(pattern, r"\1", memoryview(b"xa"))


def test_stateful_replacement():
    replacements = iter(["one", "two", "three"])
    assert ru_re2.subn(r"\d", lambda _: next(replacements), "1 2 3") == (
        "one two three",
        3,
    )


@pytest.mark.parametrize("pattern", ["(b*)a", "(b)?a"])
def test_expand_with_an_empty_group(pattern):
    for text, template, expected in [("a", r"\1-", "-"), (b"a", rb"\1-", b"-")]:
        assert ru_re2.search(pattern, text).expand(template) == expected
        assert ru_re2.sub(pattern, template, text) == expected


def test_adjacent_backreferences():
    regexp = ru_re2.compile("(a)?b")
    assert regexp.sub(r"\1\1", "abb") == "aa"
    assert regexp.sub(rb"\1\1", b"abb") == b"aa"
    with pytest.raises(TypeError):
        regexp.sub(rb"\1\1", "b")


@pytest.mark.parametrize("convert", [str, str.encode])
def test_literal_substitution_and_split(convert):
    regexp = ru_re2.compile("(a)|(b)")
    text = convert("abba")
    assert regexp.subn(convert(""), text) == (convert(""), 4)
    assert regexp.subn(convert("-"), text, 2) == (convert("--ba"), 2)
    assert regexp.subn(convert("-"), text, -1) == (text, 0)
    assert regexp.split(text, 1) == [convert(""), convert("a"), None, convert("bba")]


def test_invalid_literal_checked_only_on_a_match():
    regexp = ru_re2.compile("(a)")
    assert regexp.sub(b"", "z") == "z"
    with pytest.raises(TypeError):
        regexp.sub(b"", "a")
    assert regexp.sub("\ud800", "z") == "z"
    with pytest.raises(UnicodeEncodeError):
        regexp.sub("\ud800", "a")


TEMPLATE_ERRORS = [
    r"ab\x4z",
    r"q\xzz",
    r"\x4\1",
    r"abc\u12",
    r"\u00\101",
    r"ab\N{nope}",
]
TEMPLATE_ERRORS += [r"\N{", r"\N{foo(}", "a\\", "abc\\\\\\", r"\1\x", r"\1-\x4g\2"]


@pytest.mark.filterwarnings("ignore:.*invalid escape:DeprecationWarning")
@pytest.mark.parametrize(
    "template", TEMPLATE_ERRORS + [t.encode() for t in TEMPLATE_ERRORS]
)
def test_expand_and_sub_report_the_same_template_errors(template):
    pattern, text = "(x)(y)", "xy"
    if isinstance(template, bytes):
        pattern, text = pattern.encode(), text.encode()

    # Bytes templates leave Unicode escapes untouched.
    if isinstance(template, bytes) and template.startswith(
        (b"abc\\u", b"\\u", b"ab\\N", b"\\N")
    ):
        assert ru_re2.sub(pattern, template, text) == ru_re2.search(
            pattern, text
        ).expand(template)
        return
    with pytest.raises(ValueError, match=r"escape|decode|Trailing") as expanded:
        ru_re2.search(pattern, text).expand(template)
    with pytest.raises(type(expanded.value)) as replaced:
        ru_re2.sub(pattern, template, text)
    assert expanded.value.args == replaced.value.args


@pytest.mark.parametrize(
    "template", ["\\é", "x\\é\\1\\ß", b"\\\xff", b"\\\xc3\xa9\\1", b"\\q"]
)
def test_template_escapes_warn(template):
    pattern, text = ("(a)", "a") if isinstance(template, str) else (b"(a)", b"a")

    with pytest.warns(DeprecationWarning, match="invalid escape"):
        result = ru_re2.sub(pattern, template, text)
    expected = (
        template.replace("\\1", "a")
        if isinstance(template, str)
        else template.replace(b"\\1", b"a")
    )
    assert result == expected


def test_unicode_templates():
    assert ru_re2.sub("a", "é", "a") == "é"
    assert ru_re2.search("(a)", "a").expand(r"\1é中\n") == "aé中\n"
    with pytest.warns(DeprecationWarning, match="invalid escape"):
        assert ru_re2.sub("a", r"\é", "a") == r"\é"
    with pytest.warns(DeprecationWarning, match="invalid escape") as caught:
        ru_re2.sub("a", r"\q", "aaa")
    assert len(caught) == 1
