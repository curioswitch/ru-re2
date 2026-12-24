# Copyright (c) CurioSwitch (oss@curioswitch.org)
# SPDX-License-Identifier: MIT

"""Differential checks for the Python bindings, loaded once by python.rs."""

import importlib
import sys
from bisect import bisect_left
from collections import namedtuple

import _ru_re2

import re2

if _ru_re2.__spec__.origin != "built-in":
    raise RuntimeError("expected the instrumented Rust extension")
sys.modules["ru_re2._ru_re2"] = _ru_re2

ru_re2 = importlib.import_module("ru_re2")
MatchResult = namedtuple(
    "MatchResult", "spans group groups groupdict lastindex lastgroup"
)


def compile_one(module, pattern, flags, latin1):
    options = module.Options()
    options.log_errors = False
    for name in flags:
        if name == "ignore_case":
            options.case_sensitive = False
        else:
            # Each of these is off by default, and a typo must not pass.
            same(name, False, getattr(options, name))
            setattr(options, name, True)
    if latin1:
        options.encoding = options.Encoding.LATIN1
    try:
        return module.compile(pattern, options)
    except module.error as error:
        (message,) = error.args
        return message


def compile_pair(pattern, flags, latin1):
    google = compile_one(re2, pattern, flags, latin1)
    ours = compile_one(ru_re2, pattern, flags, latin1)
    if isinstance(google, bytes) or isinstance(ours, bytes):
        if isinstance(google, bytes) and isinstance(ours, bytes):
            return None
        return google, ours
    if not (0 <= google.programsize <= 9999 and 0 <= google.reverseprogramsize <= 9999):
        return None
    return google, ours


def same(operation, expected, actual):
    if expected != actual:
        raise AssertionError(f"{operation}: expected {expected!r}, got {actual!r}")


def check_malformed(pattern, flags):
    error = compile_one(ru_re2, pattern, flags, False)
    same("malformed pattern", b"invalid UTF-8", error)


def result(match):
    if match is None:
        return None
    return MatchResult(
        tuple(match.span(i) for i in range(match.re.groups + 1)),
        match.group(),
        match.groups(),
        match.groupdict(),
        match.lastindex,
        match.lastgroup,
    )


class Expected(re2._Regexp):
    """google-re2's bulk methods over the expected matches and groups. With
    never_capture, ru_re2 has fewer groups than google-re2."""

    groups = groupindex = None

    def __init__(self, groups, names):
        self.groups, self.groupindex = groups, names
        self.matches = []

    def finditer(self, text, pos=None, endpos=None):
        return iter(self.matches)


def loop_priority(google, expected, data, match, spans):
    """`spans` is the replay of a search in which a nullable loop took
    part, or None. It decides the end and the captures if it starts where
    google-re2's match does and google-re2 accepts its whole span."""
    if (
        spans is None
        or spans[0][0] != match.start()
        or google.fullmatch(data, *spans[0]) is None
    ):
        return match
    return re2._Match(expected, data, match.pos, match.endpos, spans)


def expected_matches(google, expected, text, method, start, end, replay):
    """Yield each match that ru_re2 must find, as a match object for the bulk
    methods and as the result that ru_re2 must report."""
    # Ask google-re2 for byte offsets, including for a Latin-1
    # pattern on str. Resume after a rejected start, even if the rejected
    # match would have consumed a valid, later start.
    if isinstance(text, str):
        data = text.encode()
        offsets = [i for i, b in enumerate(data) if b & 0xC0 != 0x80]
        offsets.append(len(data))
    else:
        data, offsets = text, range(len(text) + 1)
    pos, endpos = start, end
    while start <= endpos:
        bounds = offsets[start], offsets[endpos]
        match = getattr(google, method)(data, *bounds)
        if match is None:
            break
        start = bisect_left(offsets, match.start())
        if offsets[start] != match.start():
            continue
        if replay is not None:
            match = loop_priority(google, expected, data, match, replay(*bounds))

        # A group can begin or end inside a character. Round each endpoint
        # up independently, keeping the last group selected by raw byte end.
        spans = [
            tuple(-1 if i == -1 else bisect_left(offsets, i) for i in match.span(group))
            for group in range(expected.groups + 1)
        ]
        rounded = re2._Match(expected, text, pos, endpos, spans)
        yield (
            rounded,
            result(rounded)._replace(
                lastindex=match.lastindex if expected.groups else None,
                lastgroup=match.lastgroup if expected.groups else None,
            ),
        )
        if method != "search":
            break
        # After an empty match, step forward instead of repeating it
        # (google/re2#595).
        start = spans[0][1] + (match.start() == match.end())


def compare(google, ours, text, method, start, end, replay, rewritten):
    groups = google.groups
    names = google.groupindex
    if google.options.never_capture:  # Drops named groups too.
        groups, names = 0, {}
    same("groups", groups, ours.groups)
    same("groupindex", names, ours.groupindex)

    if rewritten is not None:
        # Use the same Unicode 16 reference as the native targets.
        options = google.options
        options.literal = False
        google = re2.compile(
            rewritten if isinstance(text, str) else rewritten.encode(), options
        )

    found = getattr(ours, method)(text, start, end)
    if found is not None:
        same("bounds", (start, end), (found.pos, found.endpos))
    expected = Expected(groups, names)
    matches = expected_matches(google, expected, text, method, start, end, replay)
    first = next(matches, None)
    same(method, first and first[1], result(found))

    # Bound the work and output of bulk operations on empty matches.
    if method != "search" or (len(text) + 1) * (groups + 1) > 1024:
        return
    if start == 0 and end == len(text):
        # A literal needs only group 0. A callback gets all groups.
        marker = b"-" if isinstance(text, bytes) else "-"
        same("literal subn", ours.subn(lambda _: marker, text), ours.subn(marker, text))
    every = [] if first is None else [first, *matches]
    same(
        "finditer",
        [wanted for _, wanted in every],
        list(map(result, ours.finditer(text, start, end))),
    )
    expected.matches = [match for match, _ in every]
    same("findall", expected.findall(text), ours.findall(text, start, end))
    if start == 0 and end == len(text):
        same("split", expected.split(text), ours.split(text))
        repl = r"[\1]" if groups else r"[\g<0>]"
        if isinstance(text, bytes):
            repl = repl.encode()
        same("subn", expected.subn(repl, text), ours.subn(repl, text))
