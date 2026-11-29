# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A helper that reads the environment, which a library carries in its
`data` through a filegroup: a fixture of purity_sources_test.py."""

from __future__ import annotations

import os


def offset() -> float:
    """An offset that the environment sets."""
    return float(os.environ.get("OFFSET", "0"))
