# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Deterministic clearance between independently placed shape sets.

The spacing is computed in Rust, by the crate `spacing` (spacing.rs), which
this module calls through ledare.layout._core with the rules that its
`Tech` holds (proposals/done/rows_in_rust.md, step 6).

Nothing of the layout's own calls `clearance`. It stays as test support
(deletion F): rows/frames_test.py holds a whole frames placement to it, an
oracle over every pair of the frames' shapes apart from rows/facing.rs's
own reading of the spacing, which no live Rust path reaches from a Python
test's shapes. What it finds is the crate's own tests' (spacing_tests.rs).
"""

from ledare.layout import _core
from ledare.layout.cell import Shape
from ledare.layout.tech import Tech


def clearance(tech: Tech, left: list[Shape], right: list[Shape]) -> int:
    """How far `right` must move right for its shapes to keep the rules'
    space from those of `left`, each shape of either the space that other
    shapes on its layer keep from it where the layout places shapes (the
    crate's `obstacles_of`). Shapes closer together vertically than a rule's
    space keep it horizontally."""
    return _core.clearance(tech._core, left, right, tech.least_rows)
