"""Patterns, matches, options and sets."""

from __future__ import annotations

import copy
import pickle
import re
import sys
import types

import pytest

import ru_re2


def option_values(options):
    return tuple(getattr(options, name) for name in ru_re2.Options.NAMES)


def test_pickle_and_copy():
    options = ru_re2.Options()
    options.literal = True
    for regexp in (
        ru_re2.compile("a.", options),
        ru_re2.compile(b"a."),
        ru_re2.compile("^a", re.MULTILINE | re.IGNORECASE),
    ):
        for copied in (
            pickle.loads(pickle.dumps(regexp)),
            copy.copy(regexp),
            copy.deepcopy(regexp),
        ):
            assert (copied.pattern, copied.flags) == (regexp.pattern, regexp.flags)
            assert option_values(copied.options) == option_values(regexp.options)
            for text in ("a.", "ab", "\nA"):
                assert bool(copied.search(text)) == bool(regexp.search(text))
    with pytest.raises(ru_re2.error) as caught:
        ru_re2.compile("(")
    error = pickle.loads(pickle.dumps(caught.value))
    assert type(error) is ru_re2.error
    assert error.args == caught.value.args


def test_cache():
    ru_re2.purge()
    text = ru_re2.compile("a")
    binary = ru_re2.compile(b"a")
    assert text is not binary
    assert ru_re2.compile("a") is text
    assert ru_re2.compile(b"a") is binary
    assert ru_re2.compile("a", ru_re2.Options()) is text
    assert ru_re2.compile("a", re.IGNORECASE) is not text
    options = ru_re2.Options()
    regexp = ru_re2.compile("a", options)
    # Neither the options given nor those returned are the regexp's.
    options.case_sensitive = False
    regexp.options.case_sensitive = False
    assert regexp.options.case_sensitive
    assert ru_re2.compile("a", options) is not regexp


def test_purge():
    regexp = ru_re2.compile("a")
    assert ru_re2.compile("a") is regexp
    ru_re2.purge()
    assert ru_re2.compile("a") is not regexp
    assert regexp.fullmatch("a") is not None


def test_cache_evicts_least_recently_used_pattern():
    ru_re2.purge()
    first = ru_re2.compile("first")
    second = ru_re2.compile("second")
    for i in range(126):
        ru_re2.compile(f"pattern{i}")
    assert ru_re2.compile("first") is first
    ru_re2.compile("new")
    assert ru_re2.compile("first") is first
    assert ru_re2.compile("second") is not second


@pytest.mark.parametrize("pattern", ["ab", b"ab"])
def test_copy_reuses_flagged_pattern(pattern):
    ru_re2.purge()
    flags = re.IGNORECASE | re.DOTALL
    regexp = ru_re2.compile(pattern, flags)
    assert copy.copy(regexp) is regexp
    assert pickle.loads(pickle.dumps(regexp)) is regexp
    if isinstance(pattern, str):
        assert ru_re2.compile(pattern, flags | re.UNICODE) is regexp
    assert ru_re2.compile(pattern, flags) is regexp


def test_option_names():
    options = ru_re2.Options()
    assert set(ru_re2.Options.NAMES) <= set(dir(options))
    with pytest.raises(TypeError, match="misspelled"):
        ru_re2.Options(misspelled=True)
    with pytest.raises(AttributeError):
        del options.literal
    options.literal = True
    assert ru_re2.compile("a.", options) is ru_re2.compile(
        "a.", ru_re2.Options(literal=True)
    )


def test_options_are_checked():
    for name in ru_re2.Options.NAMES:
        assert getattr(ru_re2.Options(), name) is not None
    with pytest.raises(AttributeError):
        ru_re2.Options().misspelled = True
    options = ru_re2.Options()
    options.case_sensitive = False
    assert ru_re2.search("a", "A", options)
    options = ru_re2.Options()
    for encoding in ("latin1", 2, 1):
        with pytest.raises(TypeError):
            options.encoding = encoding
        with pytest.raises(TypeError):
            ru_re2.Options(encoding=encoding)
    options.encoding = ru_re2.Options.Encoding.LATIN1
    with pytest.raises(ru_re2.error, match="string type of pattern is str"):
        ru_re2.compile("a", options)
    assert ru_re2.match(b"\\C\xe9", b"\n\xe9", options).span() == (0, 2)
    patterns = ru_re2.Set.SearchSet(options)
    assert (patterns.Add(b"\xe9"), patterns.Add("\xe9"), patterns.Compile()) == (
        0,
        1,
        None,
    )
    assert patterns.Match(b"\xe9") == [0]
    assert patterns.Match("\xe9") == [1]

    with pytest.raises(ru_re2.error) as error:
        ru_re2.compile(b"(\xe9", options)
    assert error.value.args == (b"missing ): (\xe9",)
    assert ru_re2.Options().encoding == ru_re2.Options.Encoding.UTF8
    with pytest.raises(TypeError):
        ru_re2.Options(1)
    options = ru_re2.Options()
    with pytest.raises(TypeError):
        options.max_mem = "much"
    with pytest.raises(TypeError):
        ru_re2.Options(max_mem="much")


@pytest.mark.parametrize("pattern", ["(a)", b"(a)"])
def test_types_of_texts_patterns_and_templates(pattern):
    regexp = ru_re2.compile(pattern)
    for text in (5, None, ["a"]):
        for call in (regexp.search, regexp.findall, regexp.split):
            with pytest.raises(TypeError):
                call(text)
    for text in ("ab", b"ab"):
        assert regexp.search(text).span() == (0, 1)
        for template in (None, 5, lambda _: None):
            with pytest.raises(TypeError):
                regexp.sub(template, text)


def test_named_groups_are_sorted():
    match = ru_re2.search("(?P<z>a)(?P<y>b)", "ab")
    assert list(match.re.groupindex.items()) == [("y", 2), ("z", 1)]
    assert list(match.groupdict().items()) == [("y", "b"), ("z", "a")]


@pytest.mark.parametrize("convert", [str, str.encode])
def test_lastgroup_uses_the_pattern_type(convert):
    regexp = ru_re2.compile(convert("(?P<z>a)|(?P<b>b)|(c)|d"))
    assert regexp.search("a").lastgroup == convert("z")
    assert regexp.search(b"b").lastgroup == convert("b")
    assert regexp.search("c").lastgroup is None
    assert regexp.search("d").lastgroup is None


def test_sparse_set_matches():
    patterns = ru_re2.Set.SearchSet()
    for i in range(100):
        patterns.Add(f"key{i}!")
    patterns.Compile()
    assert patterns.Match("x") is None
    assert patterns.Match("key0!") == [0]
    assert patterns.Match("key99! key0!") == [0, 99]


def test_group_arguments():
    match = ru_re2.search(r"(?P<n>a)(b)?", "a")
    assert match[1] == match["n"] == match.group("n") == "a"
    assert match.span(2) == (-1, -1)
    assert match.start(None) == 0
    for group in (3, -1, "x", 2**70):
        with pytest.raises(IndexError):
            match.group(group)


OPTION_CASES = [
    ("never_nl", True, "(?s)a.b", "a\nb"),
    ("never_nl", True, r"a\nb", "xa\nb"),
    ("never_nl", True, "[^x]", "\n"),
    ("dot_nl", True, "a.b", "a\nb"),
    ("literal", True, "a.b", "axb"),
    ("never_capture", True, "(a)(?P<n>b)", "ab"),
    ("case_sensitive", False, "a", "A"),
]


@pytest.mark.parametrize(("name", "value", "pattern", "text"), OPTION_CASES)
def test_each_option_is_used(name, value, pattern, text):
    regexp = ru_re2.compile(pattern, ru_re2.Options(**{name: value}))
    for searched in (text, text.encode()):
        match = regexp.search(searched)
        if name == "never_capture":
            assert match.groups() == ()
        elif name in ("literal", "never_nl"):
            assert match is None
        else:
            assert match.span() == (0, len(text))


def test_sets_can_be_used_while_they_add_or_match():
    added = ru_re2.Set.SearchSet()

    class Pattern(str):
        def __repr__(self):
            return repr(added.Match("a"))

    with pytest.raises(ru_re2.error):
        added.Add(Pattern("("))
    added.Add("a")
    added.Compile()
    if sys.version_info >= (3, 12):

        class Buffer:
            def __buffer__(self, flags):
                with pytest.raises(ru_re2.error):
                    added.Add("b")
                return memoryview(b"a")

        assert added.Match(Buffer()) == [0]


@pytest.mark.parametrize("fail", [False, True])
def test_compile_consumes_set_builder(fail):
    patterns = ru_re2.Set.SearchSet(ru_re2.Options(max_mem=1000))
    patterns.Add(r"\pL{20}" if fail else "x")
    if fail:
        with pytest.raises(ru_re2.error):
            patterns.Compile()
    else:
        patterns.Compile()
    with pytest.raises(ru_re2.error):
        patterns.Add("y")
    with pytest.raises(ru_re2.error):
        patterns.Compile()
    assert patterns.Match("x") == (None if fail else [0])


class Index:
    """An integer that is not an int."""

    def __init__(self, value):
        self.value = value

    def __index__(self):
        return self.value


def test_match_and_iterator_types():
    match = ru_re2.search("(?P<n>a)", "xa")
    assert match.span("n") == (1, 2)
    with pytest.raises(TypeError):
        pickle.dumps(match)
    assert [m.pos for m in ru_re2.finditer("a", b"aa")] == [0, 0]
    assert not isinstance(ru_re2.finditer("a", "aa"), types.GeneratorType)
    with pytest.raises(TypeError):
        ru_re2.finditer("a", None)


def test_literal_option_type():
    with pytest.raises(TypeError):
        ru_re2.Options(literal="yes")


def test_split_and_sub_limits():
    for limit in (-(2**70), 2**70):
        with pytest.raises(OverflowError):
            ru_re2.split("a", "bab", limit)
    with pytest.raises(OverflowError):
        ru_re2.sub("a", "-", "bab", -(2**70))
    with pytest.raises(TypeError):
        ru_re2.sub("a", "-", "bab", 0.0)


def test_index_arguments():
    for bounds in ((3.0, 1), (None, 2.0)):
        with pytest.raises(TypeError):
            ru_re2.compile("a").search("xaaa", *bounds)
    assert ru_re2.compile("x").search(b"xa", None, Index(1)).endpos == 1
    assert ru_re2.split("a", "bab", Index(1)) == ["b", "b"]


def test_match_and_pattern_are_immutable():
    regexp = ru_re2.compile("a")
    match = regexp.search("a")
    for function in (copy.copy, copy.deepcopy):
        assert function(regexp) is regexp
        assert function(match) is match
    with pytest.raises(AttributeError, match="not writable"):
        match.pos = 1


@pytest.mark.parametrize(
    "encoding", [ru_re2.Options.Encoding.UTF8, ru_re2.Options.Encoding.LATIN1]
)
def test_encoding_round_trip(encoding):
    options = ru_re2.Options(encoding=encoding)
    regexp = ru_re2.compile(b".", options)
    assert regexp.options.encoding == encoding
    assert pickle.loads(pickle.dumps(encoding)) == encoding
    assert pickle.loads(pickle.dumps(regexp)) is regexp
    assert regexp.findall("é".encode()) == (
        [b"\xc3", b"\xa9"]
        if encoding == ru_re2.Options.Encoding.LATIN1
        else ["é".encode()]
    )


def test_options_copy_and_pickle():
    options = ru_re2.Options(literal=True, encoding=ru_re2.Options.Encoding.LATIN1)
    for clone in (
        copy.copy(options),
        copy.deepcopy(options),
        pickle.loads(pickle.dumps(options)),
    ):
        assert option_values(clone) == option_values(options)
        assert clone.encoding == ru_re2.Options.Encoding.LATIN1
        clone.literal = False
        assert options.literal
    with pytest.raises(AttributeError):
        del options.max_mem


def test_errors_are_not_logged(capfd):
    with pytest.raises(ru_re2.error):
        ru_re2.compile("(not logged before")
    assert capfd.readouterr().err == ""
