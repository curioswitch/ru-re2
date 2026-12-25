# Copyright (c) CurioSwitch (oss@curioswitch.org)
# SPDX-License-Identifier: MIT

"""Exceptions raised by ru_re2."""

from __future__ import annotations


class PatternError(Exception):
    """An invalid pattern or option."""

    __slots__ = ()
