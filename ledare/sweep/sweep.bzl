# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Sweeps as Bazel targets, for any package to load: `ledare_sweep`, a variant
of a block for each of its variants with every check of the block at it, and
the table of them; and `grid`, its variants as every combination of fields'
values (docs/sweeps.md, "A sweep as Bazel targets"). Both are ledare.bzl's.

    load("@ledare//ledare/sweep:sweep.bzl", "grid", "ledare_sweep")
"""

load("//ledare:ledare.bzl", _grid = "grid", _ledare_sweep = "ledare_sweep")

visibility("public")

ledare_sweep = _ledare_sweep

grid = _grid
