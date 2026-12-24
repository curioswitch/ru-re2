# Copyright (c) CurioSwitch (oss@curioswitch.org)
# SPDX-License-Identifier: MIT

"""Exceptions raised by ru_re2."""

from __future__ import annotations


class error(Exception):  # noqa: N801, N818 - google-re2 API
    """An invalid pattern or option."""

    __slots__ = ()
