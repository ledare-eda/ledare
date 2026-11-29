# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A library whose helpers, which read the environment, are in its `data`
and its dependency's: a fixture of purity_sources_test.py."""

from __future__ import annotations


def level() -> float:
    """A level."""
    return 1.0
