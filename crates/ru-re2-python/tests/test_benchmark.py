# Copyright (c) CurioSwitch (oss@curioswitch.org)
# SPDX-License-Identifier: MIT

"""Benchmarks against google-re2 and `re`.

The normal test run calls each one once and skips google-re2 if it is not
installed. `poe bench` installs it and measures.

crates/ru-re2-bench has similar cases for C++.
"""

from __future__ import annotations

import random
import re
import string
from concurrent.futures import ThreadPoolExecutor
from functools import cache

import pytest

ALPHABET = string.ascii_lowercase
EMAIL = r"[a-z0-9._%+-]+@[a-z0-9.-]+\.[a-z]{2,}"
HTTP = r"^(?:GET|POST) +([^ ]+) HTTP"
UNICODE = "héllo wörld 日本 "


@pytest.fixture(params=["ru_re2", "re2", "re"])
def impl(request):
    return pytest.importorskip(request.param)


@cache
def random_text(size):
    """Lines of printable ASCII."""
    printable = [chr(c) for c in range(0x20, 0x7F)]
    weights = [1] * len(printable) + [3]
    return "".join(random.Random(1).choices([*printable, "\n"], weights, k=size))


@cache
def words():
    """About 1 MB of lowercase words of 2 to 10 letters."""
    rng = random.Random(1)
    return " ".join(
        "".join(rng.choices(ALPHABET, k=rng.randint(2, 10))) for _ in range(150_000)
    )


def fresh(text):
    """Copy a str, since CPython keeps the UTF-8 form of a non-ASCII one."""
    return text[:-1] + text[-1:]


# Pattern, text and whether it matches.
SEARCH = {
    "Literal": ("y", "x" * 50 + "y", True),
    "NotLiteral": (".y", "x" * 50 + "y", True),
    "MatchClass": ("[abcdw]", "x" * 80 + "w", True),
    "MatchClass_InRange": ("[ac]", "b" * 80 + "c", True),
    "AnchoredLiteralShortNonMatch": (b"^zbc(d|e)", ALPHABET.encode(), False),
    "AnchoredLiteralLongNonMatch": (b"^zbc(d|e)", ALPHABET.encode() * 2**15, False),
    "AnchoredShortMatch": (b"^.bc(d|e)", ALPHABET.encode(), True),
    "AnchoredLongMatch": (b"^.bc(d|e)", ALPHABET.encode() * 2**15, True),
    "OnePassShortA": (b"^.bc(d|e)*$", b"abcddddddeeeededd", True),
    "NotOnePassShortA": (b".bc(d|e)*$", b"abcddddddeeeededd", True),
    "OnePassShortB": (b"^.bc(?:d|e)*$", b"abcddddddeeeededd", True),
    "NotOnePassShortB": (b".bc(?:d|e)*$", b"abcddddddeeeededd", True),
    "OnePassLongPrefix": (b"^abcdefghijklmnopqrstuvwxyz.*$", ALPHABET.encode(), True),
    "OnePassLongNotPrefix": (
        b"^.bcdefghijklmnopqrstuvwxyz.*$",
        ALPHABET.encode(),
        True,
    ),
    "Digits": (r"\d+", "abc123def", True),
    # Exponential in `re`, so the text is short.
    "NestedAlternation": ("(a|a)*b", "a" * 16, False),
}


@pytest.mark.parametrize("case", SEARCH)
def test_search(benchmark, impl, case):
    pattern, text, matches = SEARCH[case]
    match = benchmark(impl.compile(pattern).search, text)
    assert (match is not None) == matches


# Pattern and whether it matches the whole of a random text.
MATCH = {
    "Easy0": ("ABCDEFGHIJKLMNOPQRSTUVWXYZ$", False),
    "Easy0i": ("(?i)ABCDEFGHIJklmnopqrstuvwxyz$", False),
    "Easy1": ("A[AB]B[BC]C[CD]D[DE]E[EF]F[FG]G[GH]H[HI]I[IJ]J$", False),
    "Medium": ("[XYZ]ABCDEFGHIJKLMNOPQRSTUVWXYZ$", False),
    "Hard": ("[ -~]*ABCDEFGHIJKLMNOPQRSTUVWXYZ$", False),
    "Hard1": ("ABCD|CDEF|EFGH|GHIJ|IJKL|KLMN|MNOP|OPQR|QRST|STUV|UVWX|WXYZ", False),
    "onepass_regex": (r"(?s)\A.*\z", True),
}
SIZES = {"16": 16, "1K": 2**10, "32K": 2**15, "1M": 2**20}


@pytest.mark.parametrize("case", [f"{name}/{size}" for name in MATCH for size in SIZES])
def test_match(benchmark, impl, case):
    name, size = case.split("/")
    pattern, matches = MATCH[name]
    if impl is re:
        pattern = pattern.replace(r"\z", r"\Z")  # `re` has \z from Python 3.14.
    text = random_text(SIZES[size]).encode()
    match = benchmark(impl.compile(pattern.encode()).search, text)
    assert (match is not None) == matches


# Pattern, text and the last group.
GROUP = {
    "Find": (b"a+b+", b"acbbaaabbdd", b"aaabb"),
    "FindString": ("a+b+", "acbbaaabbdd", "aaabb"),
    "FindSubmatch": (b"a(a+b+)b", b"acbbaaabbdd", b"aab"),
    "FindStringSubmatch": ("a(a+b+)b", "acbbaaabbdd", "aab"),
    "HTTPPartialMatch": (HTTP, f"GET /{ALPHABET * 3} HTTP/1.1", f"/{ALPHABET * 3}"),
    "SmallHTTPPartialMatch": (HTTP, "GET /abc HTTP/1.1", "/abc"),
}


@pytest.mark.parametrize("case", GROUP)
def test_group(benchmark, impl, case):
    pattern, text, expected = GROUP[case]
    regexp = impl.compile(pattern)
    group = regexp.groups
    assert benchmark(lambda: regexp.search(text).group(group)) == expected


# Pattern, text and number of matches, or None to compare with `re`.
FINDALL = {
    "NoMatches": (b"a+b+", lambda: b"acddee", 0),
    "TenMatches": (b"a+b+", lambda: b"acddeeabbax" * 10, 10),
    "Digits": (r"\d+", lambda: "a1 b22 c333", 3),
    "Literal": ("QXQXQ", words, 0),
    "Alternation": ("QXQ|ZYZ|WVW", words, 0),
    "Words": (r"\b\w{9}\b", words, None),
    "Unicode": ("[^ ]+", lambda: UNICODE * 2**12, 3 * 2**12),
}


@pytest.mark.parametrize("case", FINDALL)
def test_findall(benchmark, impl, case):
    pattern, make_text, count = FINDALL[case]
    text = make_text()
    if count is None:
        count = len(re.findall(pattern, text))
    assert len(benchmark(impl.compile(pattern).findall, text)) == count


@pytest.mark.parametrize("case", ["Email"])
def test_fullmatch(benchmark, impl, case):  # noqa: ARG001
    regexp = impl.compile(EMAIL)
    assert benchmark(regexp.fullmatch, "john.doe@example.com") is not None


# Pattern, replacement, text and result.
SUB = {
    "ReplaceAll": ("[cjrw]", "", ALPHABET, "abdefghiklmnopqstuvxyz"),
    "Whitespace": (r"\s+", " ", "a  b   c    d", "a b c d"),
}


@pytest.mark.parametrize("case", SUB)
def test_sub(benchmark, impl, case):
    pattern, replacement, text, expected = SUB[case]
    assert benchmark(impl.compile(pattern).sub, replacement, text) == expected


ESCAPE = {"QuoteMetaAll": r"\.+*?()|[]{}^$", "QuoteMetaNone": ALPHABET}


@pytest.mark.parametrize("case", ESCAPE)
def test_escape(benchmark, impl, case):
    text = ESCAPE[case]
    assert impl.fullmatch(benchmark(impl.escape, text), text) is not None


COMPILE = {
    "Onepass": "^a.[l-nA-Cg-j]?e$",
    "Medium": "^((a|b|[d-z0-9])*(日){4,5}.)+$",
    "Hard": "((abc)*|" * 50 + ")" * 50,
    "Email": EMAIL,
    "Unicode": r"^\p{L}[\p{L}\p{N}_]{0,62}$",
    "Repeat": r"\w{50}",
}


@pytest.mark.parametrize("case", COMPILE)
def test_compile(benchmark, impl, case):
    pattern = COMPILE[case]
    if impl is re and r"\p" in pattern:
        pytest.skip(r"`re` has no \p")

    def purge_and_compile():
        impl.purge()
        return impl.compile(pattern)

    assert benchmark(purge_and_compile).pattern == pattern


@cache
def logs():
    """About 32 KB of request logs, where only the last line is an error."""
    rng = random.Random(1)
    lines = [
        f"2026-12-24T10:20:{rng.randrange(60):02}.{rng.randrange(1000):03}Z INFO"
        f" request id={rng.randrange(1_000_000)} path=/api/v1/items status=200"
        f" took {rng.randrange(250)}ms\n"
        for _ in range(350)
    ]
    lines.append(
        "2026-12-24T10:21:00.000Z ERROR request id=1 path=/api/v1/items status=503"
        " took 5000ms: timeout\n"
    )
    return "".join(lines)


def line():
    return logs().partition("\n")[0]


# Routes that start and end with an anchor, so that at most one matches.
ROUTES = [
    "^/healthz$",
    "^/login$",
    "^/static/.+$",
    "^/api/v1/items$",
    "^/api/v1/items/([0-9]+)$",
    "^/api/v1/users$",
    "^/api/v1/users/([0-9]+)$",
    "^/api/v1/users/([0-9]+)/items$",
]
# Words to look for in logs, most of which have none.
WORDS = [
    "ERROR",
    "FATAL",
    "aborted",
    "denied",
    "panic",
    "refused",
    "segfault",
    "timeout",
]
# Parts of a log line. The last one is never there, so that a search can't
# stop before the end of the text.
FIELDS = [
    r"\.[0-9]{3}Z",
    "WARN|ERROR",
    "id=[0-9]+",
    r"path=/api/v[0-9]+/\S+",
    "status=5[0-9][0-9]",
    "[0-9]+ms",
    "took [0-9]{4,}ms",
    "user=[a-z]+",
]
# Patterns that match at most positions, the slowest kind of set. The last one
# never matches.
DENSE = [r"\w+", r"\S+", "[a-z]+", "[0-9]", ".", "user="]
# Patterns, text and the indexes of the patterns that match.
SET = {
    "Routes": (ROUTES, lambda: "/api/v1/users/1234567", [6]),
    "Words/Line": (WORDS, line, []),
    "Words/32K": (WORDS, logs, [0, 7]),
    "Fields/Line": (FIELDS, line, [0, 2, 3, 5]),
    "Fields/32K": (FIELDS, logs, [0, 1, 2, 3, 4, 5, 6]),
    "Dense/Line": (DENSE, line, [0, 1, 2, 3, 4]),
    "Dense/32K": (DENSE, logs, [0, 1, 2, 3, 4]),
}


@pytest.mark.parametrize("case", SET)
def test_set(benchmark, impl, case):
    if impl is re:
        pytest.skip("`re` has no Set")
    regexps, make_text, expected = SET[case]
    patterns = impl.Set.SearchSet()
    for pattern in regexps:
        patterns.Add(pattern)
    patterns.Compile()
    # google-re2 returns the indexes in any order.
    assert sorted(benchmark(patterns.Match, make_text()) or []) == expected


@pytest.mark.parametrize("case", ["1M"])
def test_search_threaded(benchmark, impl, case):
    """One search of the whole text in each of 4 threads that share the regexp."""
    regexp = impl.compile(r"\d{3}-\d{4}x")
    texts = [random_text(SIZES[case])] * 4
    with ThreadPoolExecutor(max_workers=len(texts)) as executor:
        matches = benchmark(lambda: list(executor.map(regexp.search, texts)))
    assert matches == [None] * len(texts)


@pytest.mark.parametrize("case", ["1M"])
def test_search_fresh_unicode(benchmark, impl, case):
    """Search a str that has not been converted to UTF-8 yet."""
    text = UNICODE * (SIZES[case] // len(UNICODE))
    regexp = impl.compile("zzzzqqq")
    match = benchmark.pedantic(
        regexp.search, setup=lambda: ((fresh(text),), {}), rounds=50
    )
    assert match is None


@pytest.mark.parametrize("case", ["2K", "8K"])
def test_lexer(benchmark, impl, case):
    """Match repeatedly by position, which converts offsets in non-ASCII text."""
    text = (UNICODE * 2**10)[: {"2K": 2**11, "8K": 2**13}[case]]
    regexp = impl.compile(r"[^ ]+| +")

    def lex(text):
        pos = 0
        while pos < len(text):
            pos = regexp.match(text, pos).end()
        return pos

    end = benchmark.pedantic(lex, setup=lambda: ((fresh(text),), {}), rounds=10)
    assert end == len(text)
