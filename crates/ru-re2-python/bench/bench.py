# Copyright (c) CurioSwitch (oss@curioswitch.org)
# SPDX-License-Identifier: MIT

"""Benchmark ru-re2 against google-re2 and `re`.

For each criterion it prints the measured ratio and the ratio the criterion
needs, and it exits with status 1 if any criterion fails. Every search gets a
fresh str, so no UTF-8 conversion cached on an earlier str is reused. Timings
are noisy on a shared machine, so run it more than once.
`cargo make python-bench` builds the package and runs it.
"""

from __future__ import annotations

import random
import re
import string
import sys
import time
import timeit

import re2

import ru_re2

MODULES = {"re": re, "re2": re2, "ru_re2": ru_re2}

random.seed(1)
WORDS = [
    "".join(random.choices(string.ascii_lowercase, k=random.randint(2, 10)))
    for _ in range(200000)
]
BIG = " ".join(WORDS)
BIG_U = BIG[: len(BIG) // 2] + " café 日本 " + BIG[len(BIG) // 2 :]

# Name, pattern, text, statement and calls.
CASES = [
    ("small search hit \\d+", r"\d+", "abc123def", "r.search(t)", 200000),
    ("small match miss", r"\d+", "abc123def", "r.match(t)", 200000),
    (
        "small fullmatch email-ish",
        r"[a-z0-9._%+-]+@[a-z0-9.-]+\.[a-z]{2,}",
        "john.doe@example.com",
        "r.fullmatch(t)",
        200000,
    ),
    (
        "small search + group(1)",
        r"(\w+)@(\w+)",
        "mail bob@host now",
        "r.search(t).group(1)",
        200000,
    ),
    ("small findall 3 hits", r"\d+", "a1 b22 c333", "r.findall(t)", 100000),
    ("small sub", r"\s+", "a  b   c    d", "r.sub(' ', t)", 100000),
    ("1.3MB search literal miss", r"zzzzqqq", BIG, "r.search(t)", 20),
    ("1.3MB search alt miss", r"qxqxq|zyzyz|wvwvw", BIG, "r.search(t)", 20),
    ("1.3MB search [a-z]+ing$miss", r"[a-z]+ingxq\b", BIG, "r.search(t)", 5),
    ("1.3MB findall \\b\\w{9}\\b", r"\b\w{9}\b", BIG, "r.findall(t)", 3),
    ("1.3MB non-ascii str search miss", r"zzzzqqq", BIG_U, "r.search(t)", 20),
    ("1.3MB bytes search miss", rb"zzzzqqq", BIG.encode(), "r.search(t)", 20),
] + [
    (f"(a|a)*b on 'a'*{n}", r"(a|a)*b", "a" * n, "r.search(t)", 1) for n in (16, 20, 24)
]

# Patterns for measuring uncached compilation.
COMPILED = [
    r"\d+",
    r"[a-z0-9._%+-]+@[a-z0-9.-]+\.[a-z]{2,}",
    r"^\p{L}[\p{L}\p{N}_]{0,62}$",
    r"(?i)\b(foo|bar|baz|qux)\w*",
    r"\w{50}",
    r"(\d+)-(\d+)",
    r"\w+",
    r"\b\w{5,10}\b",
    r"(?i)hello\s+world",
    r".*",
    r"(?s).{1,100}x",
]


def best(statement, names, calls):
    """Nanoseconds per call, best of 5."""
    return (
        min(timeit.repeat(statement, globals=names, number=calls, repeat=5))
        / calls
        * 1e9
    )


def fresh(statement, text, regexp, calls):
    """`statement` on a new copy of `text`, less the cost of the copy."""
    copy = "t = s[:-1] + s[-1:]"
    names = {"s": text, "r": regexp}
    return best(f"{copy}; {statement}", names, calls) - best(copy, names, calls)


def lexer(module, size):
    """Microseconds per `match(s, pos)` of a loop over non-ASCII text."""
    text = ("héllo wörld " * (size // 12 + 1))[:size]
    text = text[:-1] + text[-1:]
    regexp, pos, calls = module.compile(r"\S+|\s+"), 0, 0
    start = time.perf_counter()
    while pos < len(text):
        pos = regexp.match(text, pos).end()
        calls += 1
    return (time.perf_counter() - start) / calls * 1e6


failures = []


def check(name, value, limit, unit):
    """Print the ratio and record a failure if it exceeds `limit`."""
    status = "ok" if value <= limit else "FAIL"
    print(f"  {name:44s} {value:8.2f}{unit} (needs <= {limit}{unit}) {status}")
    if value > limit:
        failures.append(name)


print("search, ns per call on fresh texts, best of 5")
print(f"{'case':36s}" + "".join(f"{name:>12s}" for name in MODULES))
times = {}
for name, pattern, text, statement, calls in CASES:
    row = times[name] = {}
    for module_name, module in MODULES.items():
        if module is re and name.startswith("(a|a)"):
            continue  # `re` takes exponential time on this pattern.
        row[module_name] = fresh(statement, text, module.compile(pattern), calls)
    print(f"{name:36s}" + "".join(f"{row.get(m, float('nan')):12.0f}" for m in MODULES))
for name, row in times.items():
    check(f"{name} vs re2", row["ru_re2"] / row["re2"], 1, "x")
for name, row in times.items():
    if name.startswith("small"):
        check(f"{name} vs re", row["ru_re2"] / row["re"], 2.6, "x")

print("purge and compile, us, best of 5")
for pattern in COMPILED:
    row = {
        name: best(
            "module.purge(); module.compile(p)", {"module": module, "p": pattern}, 200
        )
        / 1000
        for name, module in (("re2", re2), ("ru_re2", ru_re2))
    }
    print(
        f"  {pattern[:40]:42s} "
        + " ".join(f"{name}={us:.1f}" for name, us in row.items())
    )
    check(f"compile {pattern[:30]} vs re2", row["ru_re2"] / row["re2"], 10, "x")

print("lexer loop, us per match(s, pos) on non-ASCII text, best of 5")
lexed = {}
for size in (2000, 8000, 32000):
    lexed[size] = {
        name: min(lexer(module, size) for _ in range(5))
        for name, module in MODULES.items()
    }
    print(
        f"  {size:6d} chars "
        + " ".join(f"{name}={us:.3f}" for name, us in lexed[size].items())
    )
for size, row in lexed.items():
    check(f"lexer {size} chars vs re2", row["ru_re2"] / row["re2"], 1, "x")

print(
    f"{len(failures)} criteria failed: {', '.join(failures)}"
    if failures
    else "all criteria met"
)
sys.exit(1 if failures else 0)
