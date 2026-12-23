# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""`over_precise` stating the same metal over its placed pair at coverage
"none" on gf180mcuD, where its child, `precise`, draws its own m1 of d1 over
the end of M1's gate: the statement holds the whole finished coverage of the
group's gates, the child's own metal among it, so the lowering refuses it,
as no routing of the parent's can move the child's metal off, naming the
child's shape and the gate: a conflict of the lowering's at the statement's
line and the line of the row of cells that places the child. Drawn in the
test's process at those parameters, which no target declares, as a golden
test of a block's sizes draws them (ledare/layout/block_golden.py), from the
layout and the children's layouts that the block's arguments name
(`:over_precise_drawer_arguments`), the drawing program's refusal is the
drawer's error. Its parent over `precise_kept`, which keeps its own metal
off the pair, draws: `over_precise_none`.

Usage: over_precise_none_test.py <the rlocation of over_precise_drawer_arguments>
"""

from __future__ import annotations

import sys
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare import parameters
from ledare.layout import child_cells, references
from ledare.pdk import testing as pdk_testing

ARGUMENTS = ""


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


def _values(flag: str) -> list[str]:
    """The values of `flag` in the arguments' file."""
    return [
        line.removeprefix(flag + "=")
        for line in _runfile(ARGUMENTS).read_text().splitlines()
        if line.startswith(flag + "=")
    ]


class InheritedCoverageTest(unittest.TestCase):
    def test_a_childs_own_metal_over_a_gate_refuses_none(self) -> None:
        (reference,) = _values("--layout")
        generator = references.resolve(reference, _runfile)
        ((rlocation,),) = [
            [found.removeprefix("gf180mcuD=")]
            for found in _values("--parameters-file")
            if found.startswith("gf180mcuD=")
        ]
        params = parameters.read_file(
            _runfile(rlocation), generator.schematic.parameters_type, rlocation
        )
        setattr(params, "statement", "none")
        children = child_cells.child_layouts(
            _values("--child-layout"),
            references.resolver(_runfile),
            targets=_values("--child-target"),
            contracts=_values("--child-contract"),
            pdk="gf180mcuD",
            locate=_runfile,
        )
        with self.assertRaises(Exception) as refused:
            child_cells.draw(generator, params, pdk_testing.load("gf180mcuD"), children)
        error = f"{type(refused.exception).__name__}: {refused.exception}"
        # A conflict of one row of no terms, which no solve can hold, at the
        # statement and the row of cells that places X1, each at its line of
        # the block's own layout as its derived source prints it, without
        # the file's notes, as every diagnostic of the drawing gives it. The
        # drawing program's refusal, in the Python's words, which a drawer in
        # a tool's process raises as its own (`diagram_drawer.DrawingRefused`).
        for words in (
            "DrawingRefused: contradictory geometry constraints: this one can't hold",
            'same_metal([part("X1/M1"), part("X1/M2")], coverage = "none", when = kept) '
            "(layout:59:9): a shape (m1, d1)",
            "drawn before the routing, stands over X1/M1's gate at x = -0.54 to -0.26 "
            "um, in X1 of row.xp (layout:41:17) wherever the rows stand: the statement "
            "keeps all metal off the gates, every drawing's, a placed block's own "
            "among it",
            "layout:41:17: row.xp: the bound of `xp`, as the rows place it\n"
            "                xp := cell(",
            'layout:59:9: same_metal([part("X1/M1"), part("X1/M2")], coverage = "none", when = '
            'kept): the statement same_metal([part("X1/M1"), part("X1/M2")], coverage = "none", '
            "when = kept)\n"
            '        same_metal([part("X1/M1"), part("X1/M2")], coverage = "none", when = kept),',
        ):
            self.assertIn(words, error)


if __name__ == "__main__":
    ARGUMENTS = sys.argv.pop(1)
    unittest.main()
