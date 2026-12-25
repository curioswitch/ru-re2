# Copyright (c) CurioSwitch (oss@curioswitch.org)
# SPDX-License-Identifier: MIT

"""Behavior that differs from google-re2."""

from __future__ import annotations

import re

import pytest

import ru_re2


def spans(pattern, text):
    return [match.span() for match in ru_re2.finditer(pattern, text)]


def test_other_includes_unassigned_code_points():
    assert spans(r"\p{C}", "\u0378") == [(0, 1)]


def test_unicode_16_case_folding():
    assert spans(r"\pL", "Ᲊ") == [(0, 1)]
    assert spans(r"(?i)\x{1C89}", "ᲊ".encode()) == [(0, 3)]


def test_default_limits():
    assert ru_re2.compile(r"\pL{244}").groups == 0
    for count in (245, 447):
        with pytest.raises(ru_re2.PatternError, match="pattern too large"):
            ru_re2.compile(rf"\pL{{{count}}}")
    with pytest.raises(ru_re2.PatternError, match="nested parentheses/brackets"):
        ru_re2.compile("(" * 300 + "a" + ")" * 300)


def test_program_size():
    regexp = ru_re2.compile(r"\pL+")
    assert regexp.programsize > 1000
    assert regexp.reverseprogramsize > 1000


def test_groups_repeated_zero_times():
    assert ru_re2.compile("(?:(a){0})").groups == 1
    regexp = ru_re2.compile("(?P<n>a){0}(b)")
    assert (regexp.groups, regexp.groupindex) == (2, {"n": 1})
    assert regexp.match("b").groupdict() == {"n": None}


def test_capture_names():
    with pytest.raises(ru_re2.PatternError) as error:
        ru_re2.compile("(?P<é>a)")
    assert error.value.args == ("invalid named capture group: (?P<é>".encode(),)


def test_duplicate_capture_names_refer_to_the_first_group():
    regexp = ru_re2.compile("(?P<n>a)|(?P<n>b)")
    assert regexp.groupindex == {"n": 1}
    match = regexp.match("b")
    assert (match["n"], match.groups()) == (None, (None, "b"))
    assert (match.groupdict(), match.lastgroup) == ({"n": None}, None)
    regexp = ru_re2.compile("(?P<n>a){0}(?P<n>b)")
    assert (regexp.groupindex, regexp.match("b").lastgroup) == ({"n": 1}, None)


def test_capture_names_can_start_with_a_digit():
    regexp = ru_re2.compile("(?P<1x>a)(?P<2>b)")
    assert regexp.groupindex == {"1x": 1, "2": 2}
    match = regexp.match("ab")
    assert match.groupdict() == {"1x": "a", "2": "b"}
    assert (match["1x"], match.group("2")) == ("a", "b")
    assert match.expand(r"\g<1x>") == "a"
    assert ru_re2.compile(b"(?P<1x>a)").groupindex == {b"1x": 1}


def test_fullmatch_preserves_context():
    regexp = ru_re2.compile(r"a\b")
    assert regexp.fullmatch("ab", 0, 1) is None
    assert regexp.fullmatch("a!", 0, 1).span() == (0, 1)
    assert regexp.match("ab", 0, 1) is None
    branches = ru_re2.compile(rb"(a)|(ab)\B")
    assert branches.fullmatch(b"xabc", 1, 3).groups() == (None, b"ab")


def test_set_with_a_small_memory_budget():
    patterns = ru_re2.Set.searchset(ru_re2.Options(max_mem=4096))
    for count in range(10, 14):
        patterns.add(f"a[ab]{{{count}}}c")
    patterns.compile()
    assert patterns.match("ab" * 5000 + "a" * 15 + "c") == [0, 1, 2, 3]


def test_max_mem():
    with pytest.raises(ru_re2.PatternError, match="pattern too large"):
        ru_re2.compile(r"(\d+)", ru_re2.Options(max_mem=200))
    for limit in (450, 0):
        assert ru_re2.compile(r"(\d+)", ru_re2.Options(max_mem=limit)).groups == 1


def test_empty_match_step():
    assert spans(r"\b", "ab cd") == [(0, 0), (2, 2), (3, 3), (5, 5)]
    assert ru_re2.sub("$", "-", "ab") == "ab-"
    assert spans("x*", "é".encode()) == [(0, 0), (1, 1), (2, 2)]


def test_longest_match():
    options = ru_re2.Options(longest_match=True)
    match = ru_re2.search("(a)|(a)b", "xab", options)
    assert [match.span(i) for i in range(3)] == [(1, 3), (-1, -1), (1, 2)]
    assert ru_re2.findall("a|ab", "ab a", options) == ["ab", "a"]
    assert ru_re2.sub("é|éa", "-", "éaé", options=options) == "--"
    assert ru_re2.match("a|ab", "abc", options).end() == 2


def test_posix_syntax():
    options = ru_re2.Options(posix_syntax=True)
    assert ru_re2.findall("^.$", "a\nb", options) == ["a", "b"]
    assert ru_re2.fullmatch("a**", "aa", options)
    for pattern in (r"\d", r"\b", "(?:a)", "[a-b-c]"):
        with pytest.raises(ru_re2.PatternError):
            ru_re2.compile(pattern, options)
        with pytest.raises(ru_re2.PatternError, match="failed to add"):
            ru_re2.Set.searchset(options).add(pattern)
    options.perl_classes = options.word_boundary = options.one_line = True
    assert ru_re2.findall(r"\b\d", "1 a1 2", options) == ["1", "2"]
    assert ru_re2.findall("^.$", "a\nb", options) == []


def test_rejects_any_byte():
    for pattern in (r"\C", rb"^\C$"):
        with pytest.raises(ru_re2.PatternError, match="invalid escape sequence"):
            ru_re2.compile(pattern)
    with pytest.raises(ru_re2.PatternError, match="failed to add"):
        ru_re2.Set.searchset().add(r"\C")


def test_never_capture_disables_named_groups():
    assert ru_re2.compile("(?P<n>a)(b)", ru_re2.Options(never_capture=True)).groups == 0


def test_matches_start_on_character_boundaries():
    assert spans(r"\B", "xéx") == []
    assert spans(r"\B", "xéx".encode()) == [(2, 2)]
    assert spans(rb"\B", "x中") == [(2, 2)]
    patterns = ru_re2.Set.searchset()
    patterns.add(r"\B")
    patterns.compile()
    assert patterns.match("xéx") == [0]


def test_latin1_offsets_in_strings():
    options = ru_re2.Options(encoding=ru_re2.Options.Encoding.LATIN1)
    assert [m.span() for m in ru_re2.finditer(b".", "é", options=options)] == [(0, 1)]
    match = ru_re2.search(b"(.)(.)", "é", options=options)
    assert [match.span(i) for i in range(3)] == [(0, 1), (0, 1), (1, 1)]
    assert (match.groups(), match.lastindex) == (("é", ""), 2)
    assert ru_re2.sub(rb"\C", "-", "éx", options=options) == "--"


def test_latin1_interior_start_cannot_hide_a_later_match():
    options = ru_re2.Options(encoding=ru_re2.Options.Encoding.LATIN1)
    regexp = ru_re2.compile(rb"(\xa9.*)|(a)", options)
    text = "éaéa"
    assert regexp.search(text).span() == (1, 2)
    assert regexp.search(text, 0, 1) is None
    assert regexp.search(text, 1, 2).groups() == (None, "a")
    assert [m.span() for m in regexp.finditer(text)] == [(1, 2), (3, 4)]
    assert regexp.sub("x", text) == "éxéx"
    # A bytes search can still start at the second byte of é.
    assert regexp.search(text.encode()).span() == (1, 6)


def test_latin1_group_offsets_near_end_round_up():
    options = ru_re2.Options(encoding=ru_re2.Options.Encoding.LATIN1)
    match = ru_re2.fullmatch(rb".*(.)(.)(.)", "é" * 10 + "😀", options)
    assert [match.span(i) for i in range(4)] == [(0, 11), (11, 11), (11, 11), (11, 11)]
    assert match.groups() == ("", "", "")


def test_dot_skips_malformed_utf8():
    for text in (
        b"\xe0\x80\x80",
        b"\xed\xa0\x80",
        b"\xf0\x80\x80\x80",
        b"\xf4\x90\x80\x80",
    ):
        assert ru_re2.match(b".", text) is None


def test_malformed_pattern():
    # RE2 blames the `)` in the last one, which comes before the malformed byte.
    for pattern in (b"\xed\xa0\x80", b"\\p\xed\xa0\x80", b")\xff"):
        with pytest.raises(ru_re2.PatternError) as error:
            ru_re2.compile(pattern)
        assert error.value.args == (b"invalid UTF-8",)


def test_nullable_loop_priority():
    assert ru_re2.search("(?:(?:^|a)*)+?", "ab").span() == (0, 0)


def test_repeat_count_overflow():
    with pytest.raises(ru_re2.PatternError, match="invalid repetition size"):
        ru_re2.compile("a{1000000000}")


def test_unsupported_methods():
    regexp = ru_re2.compile("ab*c")
    with pytest.raises(NotImplementedError):
        regexp.possiblematchrange(9)
    with pytest.raises(NotImplementedError):
        regexp.possiblematchrange(maxlen=9)
    for attr in ("programfanout", "reverseprogramfanout"):
        with pytest.raises(NotImplementedError):
            getattr(regexp, attr)
    with pytest.raises(NotImplementedError):
        ru_re2.Filter()


def test_google_names():
    assert ru_re2.error is ru_re2.PatternError
    assert ru_re2._Regexp is ru_re2.Regexp is type(ru_re2.compile("a"))
    assert ru_re2._Match is ru_re2.Match is type(ru_re2.search("a", "a"))


def test_match_is_generic():
    alias = ru_re2.Match[str]
    assert (alias.__origin__, alias.__args__) == (ru_re2.Match, (str,))


@pytest.mark.parametrize(
    ("name", "expected"),
    [("SearchSet", [0, 1]), ("MatchSet", [0]), ("FullMatchSet", None)],
)
def test_google_set_methods(name, expected):
    make = getattr(ru_re2.Set, name.lower())
    google_make = getattr(ru_re2.Set, name)
    # Both names take the same arguments.
    for arguments in ({"options": re.IGNORECASE}, {"flags": re.IGNORECASE}):
        patterns, google = make(**arguments), google_make(**arguments)
        assert [patterns.add("a"), patterns.add(pattern="b")] == [0, 1]
        assert [google.Add("a"), google.Add(pattern="b")] == [0, 1]
        patterns.compile()
        google.Compile()
        assert patterns.match("AB") == patterns.match(text="AB") == expected
        assert google.Match("AB") == google.Match(text="AB") == expected
