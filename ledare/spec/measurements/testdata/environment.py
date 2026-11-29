# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A helper that reads the environment, which no type's code may: the
fixture of purity_sources_test.py."""

from __future__ import annotations

import os


def level() -> float:
    """A level that the environment sets, which a simulation would then
    depend on."""
    return float(os.environ.get("LEVEL", "1"))
