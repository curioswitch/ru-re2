# Copyright (c) CurioSwitch (oss@curioswitch.org)
# SPDX-License-Identifier: MIT

"""Griffe extensions for the API docs."""

# Loaded by mkdocstrings from its path, not imported as a package.
# ruff: noqa: INP001

from __future__ import annotations

from copy import copy
from typing import Any

import griffe


class StubOverloads(griffe.Extension):
    """Documents methods that a type stub declares only as overloads.

    Griffe attaches overloads to the implementation that follows them. A stub
    has none, so griffe would leave the method out.
    """

    def on_class_members(self, *, cls: griffe.Class, **kwargs: Any) -> None:  # noqa: ARG002
        """Adds each such method to `cls`, with the last overload's docstring."""
        for name, overloads in cls.overloads.items():
            if overloads and name not in cls.members:
                method = copy(overloads[-1])
                method.overloads = overloads
                cls.set_member(name, method)
