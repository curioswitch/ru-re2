# Copyright (c) CurioSwitch (oss@curioswitch.org)
# SPDX-License-Identifier: MIT

"""Byte buffers, text subclasses and input lifetimes."""

from __future__ import annotations

import array
import gc
import mmap
import weakref

import pytest

import ru_re2


@pytest.mark.parametrize("pattern", [b"z", b"a", b"$"])
def test_exhausted_iterator_releases_input(pattern):
    buf = bytearray(b"abc")
    matches = ru_re2.finditer(pattern, memoryview(buf))
    list(matches)
    buf.extend(b"!")
    assert next(matches, None) is None


def test_match_outlives_iterator():
    buf = bytearray(b"abc")
    matches = ru_re2.finditer(b"a", memoryview(buf))
    match = next(matches)
    assert next(matches, None) is None
    assert match.group() == b"a"
    with pytest.raises(BufferError):
        buf.extend(b"!")
    del match
    buf.extend(b"!")


def signed(data):
    return array.array("b", data)


def signed_view(data):
    return memoryview(data).cast("b")


def mapped(data):
    memory = mmap.mmap(-1, len(data))
    memory[:] = data
    return memory


@pytest.mark.parametrize("make", [bytearray, memoryview, signed, signed_view, mapped])
def test_other_buffers(make):
    text = make(b"xabxa")
    regexp = ru_re2.compile("a(b)?")
    match = regexp.search(text)
    assert match.string is text
    assert bytes(match[0]) == b"ab"
    assert match.span(1) == (2, 3)
    assert [m.span() for m in regexp.finditer(text, 2)] == [(4, 5)]
    assert [bytes(piece or b"-") for piece in regexp.split(text)] == [
        b"x",
        b"b",
        b"x",
        b"-",
        b"-",
    ]
    assert ru_re2.escape(make(b"a.b")) == rb"a\.b"
    assert ru_re2.compile(make(b"a")).search(text).span() == (1, 2)


def test_mutable_pattern():
    pattern = bytearray(b"a")
    regexp = ru_re2.compile(pattern)
    pattern[:] = b"b"
    assert regexp.pattern == b"a"
    assert regexp.fullmatch(b"a")
    assert ru_re2.compile(pattern).fullmatch(b"b")


@pytest.mark.parametrize(
    "text",
    [
        memoryview(b"abc").cast("B", (3, 1)),
        memoryview(b"").cast("H"),
        array.array("H", [0x6161]),
    ],
)
def test_buffers_must_be_one_dimensional_byte_sequences(text):
    with pytest.raises(BufferError):
        ru_re2.search(b".", text)


@pytest.mark.parametrize("text", ["héllo", b"hello"])
def test_full_slices_reuse_immutable_inputs(text):
    assert ru_re2.fullmatch(".*", text).group() is text
    assert ru_re2.split("z", text)[0] is text


class Measured(bytes):
    def __len__(self):
        return 999


class MeasuredText(str):
    def __len__(self):
        return 999


def test_texts_are_measured_without_len():
    regexp = ru_re2.compile(".")
    assert ru_re2.compile(b"a").findall(Measured(b"xa"), 0, 10) == [b"a"]
    for make, text in [(Measured, b"\xc3\xa9xa"), (MeasuredText, "éxa")]:
        for bounds in [(0, 10), (1,), (1, 2), (5, 0)]:
            spans = [
                [m.span() for m in regexp.finditer(t, *bounds)]
                for t in (make(text), text)
            ]
            assert spans[0] == spans[1], (make, bounds)


class Sliced(str):
    def __getitem__(self, key):
        return "X"


def test_slicing_a_str_subclass():
    assert ru_re2.search("a", Sliced("xa")).group() == "a"
    assert ru_re2.sub("a", "-", Sliced("xa")) == "x-"


def test_substitution_pins_input_until_callback_returns():
    text = bytearray(b"abab")

    def replace(_match):
        with pytest.raises(BufferError):
            text.clear()
        return b"-"

    assert ru_re2.subn(b"b", replace, text) == (bytearray(b"a-a-"), 2)
    text.clear()


def test_callback_error_releases_export():
    text = bytearray(b"abc")
    with pytest.raises(BufferError):
        ru_re2.sub(b".", lambda _: text.clear(), text)
    text.clear()


def test_strided_buffers():
    assert ru_re2.search("^ab$", memoryview(b"a1b2")[::2])


def test_sliced_bytes_view():
    text = memoryview(b"xabax")[1:-1].cast("b")
    match = ru_re2.fullmatch(b"^aba$", text)
    assert match.string is text
    assert match.span() == (0, 3)
    assert bytes(match.group()) == b"aba"
    assert [m.span() for m in ru_re2.compile(b"a").finditer(text, 1)] == [(2, 3)]
    patterns = ru_re2.Set.SearchSet()
    patterns.Add(b"^aba$")
    patterns.Add(b"x")
    patterns.Compile()
    assert patterns.Match(text) == [0]


def test_iterator_pins_bytearray_until_exhaustion():
    data = bytearray(b"aa")
    matches = ru_re2.finditer(b"a", data)
    with pytest.raises(BufferError):
        data.extend(b"b")
    match = next(matches)
    with pytest.raises(BufferError):
        data.clear()
    assert [m.span() for m in matches] == [(1, 2)]
    data.clear()
    assert match.string is data


def test_dropping_iterator_releases_view():
    with memoryview(bytearray(b"aa")).toreadonly() as view:
        matches = ru_re2.finditer(b"a", view)
        with pytest.raises(BufferError):
            view.release()
        del matches


def test_buffer_iterator_cycle_is_collected():
    class Data(bytearray):
        pass

    data = Data(b"abc")
    data.matches = ru_re2.finditer(b"a", data)
    ref = weakref.ref(data)
    del data
    gc.collect()
    assert ref() is None


@pytest.mark.parametrize("fmt", ["B", "b", "c", "?"])
def test_one_byte_formats_preserve_raw_bytes(fmt):
    data = bytearray(b"a\x00\xff")
    with memoryview(data).cast(fmt)[::-1] as pattern:
        options = ru_re2.Options(encoding=ru_re2.Options.Encoding.LATIN1)
        regexp = ru_re2.compile(pattern, options)
    data.clear()
    assert regexp.pattern == b"\xff\x00a"
