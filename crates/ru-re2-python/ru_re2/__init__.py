# Copyright (c) CurioSwitch (oss@curioswitch.org)
# SPDX-License-Identifier: MIT

"""Search with RE2 patterns using the google-re2 API.

Thread safety:
    The search text must not be mutated while a search or finditer iterator
    is active. This includes writes through other views or threads.
    Concurrent writes can crash the interpreter.
"""

from __future__ import annotations

from ._error import error
from ._ru_re2 import (
    Filter,
    Options,
    Set,
    _Match as _Match,
    _Regexp as _Regexp,
    compile,  # noqa: A004 - google-re2 API
    escape,
    findall,
    finditer,
    fullmatch,
    match,
    purge,
    search,
    split,
    sub,
    subn,
)

__all__ = [
    "Filter",
    "Options",
    "Set",
    "compile",
    "error",
    "escape",
    "findall",
    "finditer",
    "fullmatch",
    "match",
    "purge",
    "search",
    "split",
    "sub",
    "subn",
]
