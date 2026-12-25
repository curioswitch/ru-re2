# Copyright (c) CurioSwitch (oss@curioswitch.org)
# SPDX-License-Identifier: MIT

"""Threads sharing a regexp, a Set, an iterator and texts.

On a free-threaded Python the threads run at the same time. Each thread must
get the answer a single thread would get, and the GIL must still be disabled
after importing ru_re2.
"""

from __future__ import annotations

import gc
import sys
import sysconfig
import threading
import time
import tracemalloc

import pytest

import ru_re2

THREADS = 8
THREAD_TIMEOUT = 30
# Not ASCII, so a lexer loop converts offsets, and over 16 KiB, so a search
# releases the GIL.
TEXT = "aé€😀 bāc 😀😀é z€ x " * 1000
WORD = ru_re2.compile(r"\S+|\s+")
SWAP = ru_re2.compile(r"(\w+) (\w+)")
SET = ru_re2.Set.searchset()
for pattern in ("é€😀", "😀{3}", "x$"):
    SET.add(pattern)
SET.compile()


def together(work):
    """work(index) in each thread, started at once; their results."""
    barrier = threading.Barrier(THREADS, timeout=THREAD_TIMEOUT)
    results, errors = [None] * THREADS, []

    def run(index):
        try:
            barrier.wait()
            results[index] = work(index)
        except BaseException as error:  # noqa: BLE001 - propagate worker failures
            errors.append(error)

    threads = [
        threading.Thread(target=run, args=(index,), daemon=True)
        for index in range(THREADS)
    ]
    for thread in threads:
        thread.start()
    for thread in threads:
        thread.join(THREAD_TIMEOUT)
        assert not thread.is_alive(), "worker did not finish"
    assert not errors, errors
    return results


def answers(text, start):
    """Run a lexer loop, a substitution, set matches and a cached search."""
    spans, pos = [], start
    while pos < 300 and (match := WORD.match(text, pos)):
        spans.append(match.span())
        pos = match.end()
    swapped = SWAP.sub(r"\2 \1", text[:200])
    words = ru_re2.findall(r"\S+|\s+", text)[-3:]
    return spans, swapped, SET.match(text), SET.match(text[:9]), words


@pytest.mark.skipif(
    not sysconfig.get_config_var("Py_GIL_DISABLED"),
    reason="needs a free-threaded Python",
)
def test_the_gil_stays_disabled():
    assert not sys._is_gil_enabled()


@pytest.mark.skipif(
    not sysconfig.get_config_var("Py_GIL_DISABLED"),
    reason="only free-threaded wheels are sure to use Python's allocator",
)
def test_tracemalloc_includes_compiled_patterns():
    tracemalloc.start()
    try:
        before, _ = tracemalloc.get_traced_memory()
        pattern = ru_re2.compile(r"[a-z]{1000}")
        assert pattern.search("a" * 1000)
        compiled, _ = tracemalloc.get_traced_memory()
        del pattern
        ru_re2.purge()
        purged, _ = tracemalloc.get_traced_memory()
    finally:
        tracemalloc.stop()
    size = compiled - before
    assert size > 50_000
    assert purged - before < size / 10


def test_threads_search_while_tracemalloc_is_tracing():
    # A new pattern allocates its search state while the thread is detached.
    # Collecting garbage stops the other threads in a free-threaded Python.
    def search(index):
        found = []
        for round_ in range(5):
            pattern = ru_re2.compile(rf"(\S+) (z€) (x)(?:{index}|{round_}|\s*$)")
            found.append(pattern.search(TEXT).span())
            gc.collect()
        return found

    expected = (len(TEXT) - 9, len(TEXT))
    tracemalloc.start()
    try:
        assert together(search) == [[expected] * 5] * THREADS
    finally:
        tracemalloc.stop()


def test_threads_share_pattern_cache():
    ru_re2.purge()
    patterns = together(lambda _: ru_re2.compile(r"shared(\d+)"))
    assert all(pattern is patterns[0] for pattern in patterns)
    ru_re2.purge()
    assert ru_re2.compile(patterns[0].pattern) is not patterns[0]


def test_threads_share_regexps_sets_and_texts():
    # Fresh texts, whose UTF-8 the threads make at once.
    texts = [TEXT + str(number) for number in range(20)]
    expected = [[answers(text, index) for text in texts] for index in range(THREADS)]
    texts = [TEXT + str(number) for number in range(20)]
    assert together(lambda index: [answers(text, index) for text in texts]) == expected


def test_threads_share_an_iterator():
    text = "é" + "ab " * 20000
    matches = ru_re2.compile(r"\w+").finditer(text)

    def work(_):
        spans = []
        while True:
            try:
                spans.append(next(matches).span())
            except StopIteration:
                return spans
            except ValueError as error:
                if str(error) != "generator already executing":
                    raise

    spans = sorted(span for spans in together(work) for span in spans)
    assert spans == [match.span() for match in ru_re2.finditer(r"\w+", text)]


@pytest.mark.parametrize("fail", [False, True])
def test_only_one_thread_can_consume_the_builder(fail):
    patterns = ru_re2.Set.searchset(ru_re2.Options(max_mem=1000))
    patterns.add(r"\pL{20}" if fail else "x")

    def compile_once(_):
        try:
            patterns.compile()
        except ru_re2.PatternError:
            return False
        return True

    assert sum(together(compile_once)) == (0 if fail else 1)
    with pytest.raises(ru_re2.PatternError):
        patterns.add("y")
    assert patterns.match("x") == (None if fail else [0])


def mutable(text):
    return bytearray(text, "ascii")


@pytest.mark.parametrize(
    "make", [str, str.encode, mutable], ids=["str", "bytes", "bytearray"]
)
@pytest.mark.parametrize("use_set", [False, True], ids=["search", "set"])
def test_other_threads_run_during_a_long_search(use_set, make):
    text = make("abcdefgh " * (8 << 20) + "xyz1")
    ru_re2.purge()
    if use_set:
        patterns = ru_re2.Set.searchset()
        patterns.add(r"[a-z]+\d")
        patterns.compile()
        search = patterns.match
    else:
        regexp = ru_re2.compile(r"[a-z]+\d")
        # A short hit in a different text must not disable GIL release here.
        assert regexp.match("a1" + " " * 20000)
        search = regexp.search

    ready, start, ran = threading.Event(), threading.Event(), threading.Event()

    def work():
        ready.set()
        if start.wait(THREAD_TIMEOUT):
            ran.set()

    thread = threading.Thread(target=work, daemon=True)
    interval = sys.getswitchinterval()
    thread.start()
    try:
        assert ready.wait(THREAD_TIMEOUT), "worker did not start"
        # Keep the interpreter from switching between start.set() and the
        # native call. The worker can run as soon as the search releases
        # the GIL, or immediately on a free-threaded interpreter.
        sys.setswitchinterval(THREAD_TIMEOUT)
        start.set()
        # The system can take longer than a search to wake the worker. Without
        # a GIL release, no number of searches lets it run.
        deadline = time.monotonic() + THREAD_TIMEOUT / 6
        result = search(text)
        while not (progressed := ran.is_set()) and time.monotonic() < deadline:
            search(text)
    finally:
        sys.setswitchinterval(interval)
        start.set()
        thread.join(THREAD_TIMEOUT)
        assert not thread.is_alive(), "worker did not stop"
    if use_set:
        assert result == [0]
    else:
        assert result.span() == (72 << 20, (72 << 20) + 4)
    assert progressed, "worker could not run during the search"


def concurrently(calls, until):
    """Repeat each call on its own thread until until(errors) is true.

    Return the distinct errors raised.
    """
    errors = set()
    stop = threading.Event()

    def repeat(call):
        while not stop.is_set() and not until(errors):
            try:
                call()
            except Exception as error:  # noqa: BLE001 - record all worker failures
                errors.add((type(error), str(error)))

    threads = [
        threading.Thread(target=repeat, args=(call,), daemon=True) for call in calls
    ]
    deadline = time.monotonic() + THREAD_TIMEOUT
    for thread in threads:
        thread.start()
    try:
        for thread in threads:
            thread.join(max(0, deadline - time.monotonic()))
            assert not thread.is_alive(), f"concurrent calls timed out with {errors!r}"
    finally:
        stop.set()
    return errors


def test_an_iterator_advanced_by_two_threads():
    # One thread searches without the GIL while the other calls `next`, which
    # raises as for google-re2's iterator, a generator.
    text = ("abcdefgh " * (1 << 20) + "xyz1 ") * 8
    regexp = ru_re2.compile(r"[a-z]+\d")
    iterators, found = [regexp.finditer(text)], []

    def advance():
        matches = iterators[-1]
        if next(matches, None):
            found.append(matches)
        else:
            iterators.append(regexp.finditer(text))

    errors = concurrently([advance, advance], lambda errors: errors)
    assert errors == {(ValueError, "generator already executing")}
    for matches in iterators:
        assert found.count(matches) + len(list(matches)) == 8


def test_a_set_compiled_again_during_its_match():
    patterns = ru_re2.Set.searchset()
    patterns.add(r"[a-z]+\d")
    patterns.compile()
    text = "abcdefgh " * (8 << 20) + "xyz1"
    matched = []
    errors = concurrently(
        [lambda: matched.append(patterns.match(text)), patterns.compile],
        # Keep matching until the other thread has called Compile.
        lambda errors: matched and errors,
    )
    assert errors == {(ru_re2.PatternError, "failed to compile Set")}
    assert all(found == [0] for found in matched)


def test_a_set_built_during_its_match():
    # Match on a long text releases the GIL, even before Compile. In a
    # free-threaded Python any call can overlap another.
    patterns, text = ru_re2.Set.searchset(), "abcdefgh " * 8192 + "xyz1"
    added = []

    def build():
        if len(added) < 100:
            added.append(patterns.add(rf"[a-z]+{len(added)}\b"))
        else:
            patterns.compile()
            added.append(None)

    interval = sys.getswitchinterval()
    sys.setswitchinterval(1e-6)  # many overlaps
    try:
        errors = concurrently(
            [lambda: patterns.match(text), build], lambda _: None in added
        )
    finally:
        sys.setswitchinterval(interval)
    assert errors == set()
    assert added == [*range(100), None]
    assert patterns.match(text) == [1]
