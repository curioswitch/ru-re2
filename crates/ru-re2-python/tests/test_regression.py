# Copyright (c) CurioSwitch (oss@curioswitch.org)
# SPDX-License-Identifier: MIT

"""Regression tests for argument handling, iteration and object lifetimes."""

from __future__ import annotations

import gc
import signal
import sys
import time
import weakref
from contextlib import suppress

import pytest

import ru_re2


def test_bounds_use_integer_values_without_custom_comparisons():
    class Lying(int):
        def __gt__(self, other):
            return other == 0

    for text in ("abc", b"abc", "日b語"):
        pattern = "b" if isinstance(text, str) else b"b"
        for bounds in ((0, Lying(9)), (Lying(1), Lying(9)), (Lying(9),)):
            found = ru_re2.compile(pattern).search(text, *bounds)
            assert (found and found.span(), found and found.endpos) == (
                ((1, 2), 3) if len(bounds) == 2 else (None, None)
            )


@pytest.mark.parametrize("method", ["span", "start", "end"])
@pytest.mark.parametrize("number", [42, (sys.maxsize + 1)])
def test_group_index_ignores_custom_comparisons(method, number):
    class Index(int):
        def __le__(self, other):
            return True

    match = ru_re2.match("a", "a")
    with pytest.raises(IndexError):
        getattr(match, method)(Index(number))


def test_impossible_class_inside_lazy_loop():
    match = ru_re2.fullmatch(r"((([^\x00-\x{10FFFF}])?a)*?)+", "aa")
    assert match.groups() == ("aa", "a", None)
    assert match.span(1) == (0, 2)


def test_bulk_searches_reuse_slots_without_overwriting_matches():
    regexp = ru_re2.compile("(a)|(b)")
    assert regexp.findall("aba") == [("a", ""), ("", "b"), ("a", "")]
    assert regexp.split("ab") == ["", "a", None, "", None, "b", ""]
    assert regexp.sub(r"<\1:\2>", "aba") == "<a:><:b><a:>"
    retained = []

    def keep(match):
        retained.append(match)
        return "X"

    assert regexp.sub(keep, "aba") == "XXX"
    expected = [("a", None), (None, "b"), ("a", None)]
    assert [m.groups() for m in retained] == expected
    assert [m.span() for m in retained] == [(0, 1), (1, 2), (2, 3)]
    assert [m.groups() for m in list(regexp.finditer("aba"))] == expected


@pytest.mark.parametrize("method", ["search", "match", "fullmatch"])
def test_empty_range_does_not_encode_the_text(method):
    search = getattr(ru_re2.compile(""), method)
    # UTF-8 cannot encode a lone surrogate.
    assert search("a\ud800", 2, 1) is None
    with pytest.raises(UnicodeEncodeError):
        search("a\ud800")


@pytest.mark.skipif(not hasattr(signal, "setitimer"), reason="needs SIGALRM")
def test_long_loops_can_be_interrupted():
    class SearchInterruptedError(Exception):
        pass

    def interrupt(*_):
        raise SearchInterruptedError

    text = "a" * 3_000_000
    started = time.perf_counter()
    ru_re2.findall("a", text)
    whole = time.perf_counter() - started
    previous = signal.signal(signal.SIGALRM, interrupt)
    try:
        signal.setitimer(signal.ITIMER_REAL, whole / 20)
        started = time.perf_counter()
        with pytest.raises(SearchInterruptedError):
            ru_re2.findall("a", text)
        # If the loop did not check for signals, the handler would run only
        # after the loop returned.
        assert time.perf_counter() - started < whole / 2
    finally:
        signal.setitimer(signal.ITIMER_REAL, 0)
        signal.signal(signal.SIGALRM, previous)


@pytest.mark.skipif(not hasattr(signal, "setitimer"), reason="needs SIGALRM")
def test_next_in_a_signal_handler_while_finditer_runs():
    def run(module):
        matches = module.compile("a").finditer("a" * 3_000_000)
        previous = signal.signal(signal.SIGALRM, lambda *_: next(matches))
        try:
            signal.setitimer(signal.ITIMER_REAL, 0.01)
            list(matches)
        except ValueError as error:
            return str(error)
        finally:
            signal.setitimer(signal.ITIMER_REAL, 0)
            signal.signal(signal.SIGALRM, previous)

    assert run(ru_re2) == "generator already executing"


@pytest.mark.parametrize("make", [str, str.encode, bytearray, memoryview])
def test_no_leaks(make):
    # Use offsets above 1024 for str and bytes: CPython caches smaller integers,
    # so they would not show a leak. Python 3.14 and earlier only cache up to 256.
    # PyO3's `PySlice::new` leaks larger integers, so use cached ones for other
    # buffers.
    text = "é" * (1100 if make in (str, str.encode) else 50) + "a" * 20
    text = make(text if make in (str, str.encode) else text.encode())
    regexp = ru_re2.compile("(?P<n>a)")
    repl = "-" if make is str else b"-"

    def use():
        for match in regexp.finditer(text):
            with suppress(TypeError):
                match.expand(repl)
            (
                match[0],
                match.group(0, 1),
                match.groups(),
                match.groupdict(),
                match.span("n"),
            )
        for call in (regexp.findall, regexp.split):
            with suppress(TypeError):
                call(text)
        for value in (repl, lambda match: match[0], None):
            with suppress(TypeError):
                regexp.sub(value, text)

    def growth():
        before = sys.getallocatedblocks()
        for _ in range(100):
            use()
        gc.collect()
        return sys.getallocatedblocks() - before

    # A leak adds 100 or more blocks every round. Noise (up to 134 blocks was
    # seen with a bytearray) does not appear in all three rounds.
    growth()
    assert min(growth() for _ in range(3)) < 100


class Text(str):
    pass


@pytest.mark.parametrize(
    "refer",
    [
        lambda module, text: module.search("a", text),
        lambda module, text: module.compile("a").finditer(text),
        lambda module, text: module.compile(text),
    ],
)
def test_cycles_are_collected(refer):
    text = Text("a")
    text.cycle = refer(ru_re2, text)
    if hasattr(text.cycle, "__next__"):
        next(text.cycle)
    text.mark = mark = Text()
    mark = weakref.ref(mark)
    del text
    ru_re2.purge()
    gc.collect()
    assert mark() is None
