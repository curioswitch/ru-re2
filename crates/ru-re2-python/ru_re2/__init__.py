# Copyright (c) CurioSwitch (oss@curioswitch.org)
# SPDX-License-Identifier: MIT

"""Search with RE2 patterns using the google-re2 API.

Thread safety:
    The search text must not be mutated while a search or finditer iterator
    is active. This includes writes through other views or threads.
    Concurrent writes cause undefined behavior.
"""

from __future__ import annotations

from typing import TYPE_CHECKING

from ._error import PatternError
from ._ru_re2 import (
    Filter,
    Match,
    Options,
    Regexp,
    Set,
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

if TYPE_CHECKING:
    from typing_extensions import deprecated

    # Type checkers can only report a deprecated class, not a deprecated alias.
    @deprecated("Use `PatternError` instead")
    class error(PatternError):  # noqa: N801, N818 - google-re2 API
        """Deprecated: Use `PatternError` instead."""
else:
    error = PatternError

# The names in google-re2.
_Match = Match
_Regexp = Regexp

__all__ = [
    "Filter",
    "Match",
    "Options",
    "PatternError",
    "Regexp",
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
