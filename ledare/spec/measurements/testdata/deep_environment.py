# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A helper that reads the environment, which a library carries in its
`data` directly, beneath another: a fixture of purity_sources_test.py."""

from __future__ import annotations

import os


def scale() -> float:
    """A scale that the environment sets."""
    return float(os.environ.get("SCALE", "1"))
