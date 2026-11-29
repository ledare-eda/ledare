# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""`over_precise` stating the same metal over its placed pair at coverage
"none" on gf180mcuD, where its child, `precise`, draws its own m1 of d1 over
the end of M1's gate: the statement holds the whole finished coverage of the
group's gates, the child's own metal among it, so the lowering refuses it,
as no routing of the parent's can move the child's metal off, naming the
child's shape and the gate: a conflict of the lowering's at the statement's
line and the line of the row of cells that places the child. A sweep of the
block draws the variant in its process, as a tool draws parameters that no
target declares (ledare/sweep), and reports the conflict as the variant's
error. Its parent over `precise_kept`, which keeps its own metal off the
pair, draws: `over_precise_none`.

Usage: over_precise_none_test.py <the rlocation of over_precise_sweep_arguments>
"""

from __future__ import annotations

import sys
import tempfile
import unittest
from pathlib import Path

from google.protobuf import text_format

from ledare.sweep import sweep, sweep_pb2

ARGUMENTS = ""


class InheritedCoverageTest(unittest.TestCase):
    def test_a_childs_own_metal_over_a_gate_refuses_none(self) -> None:
        directory = Path(tempfile.mkdtemp())
        plan = directory / "none.txtpb"
        plan.write_text(
            'pdk: "gf180mcuD"\n'
            'variants { name: "none" parameters: "statement: \\"none\\"" }\n'
        )
        output = directory / "out"
        sweep.main(
            [f"@{ARGUMENTS}", str(plan), f"--out={output}", "--jobs=1", "--workers=1"]
        )
        report = text_format.Parse(
            (output / "report.txtpb").read_text(), sweep_pb2.SweepReport()
        )
        (variant,) = report.variants
        # A conflict of one row of no terms, which no solve can hold, at the
        # statement and the row of cells that places X1, each at its line of
        # the block's own layout as its derived source prints it, without
        # the file's notes, as every diagnostic of the drawing gives it. The
        # drawing program's refusal, in the Python's words, which a drawer in
        # a tool's process raises as its own (`diagram_drawer.DrawingRefused`).
        for words in (
            "DrawingRefused: contradictory geometry constraints: this one can't hold",
            'same_metal(["X1/M1", "X1/M2"], coverage = "none", when = kept) '
            "(layout:72:9): a shape (m1, d1)",
            "drawn before the routing, stands over X1/M1's gate at x = -0.54 to -0.26 "
            "um, in X1 of row.xp (layout:53:17) wherever the rows stand: the statement "
            "keeps all metal off the gates, every drawing's, a placed block's own "
            "among it",
            "layout:53:17: row.xp: the bound of `xp`, as the rows place it\n"
            "                xp := cells(",
            'layout:72:9: same_metal(["X1/M1", "X1/M2"], coverage = "none", when = '
            'kept): the statement same_metal(["X1/M1", "X1/M2"], coverage = "none", '
            "when = kept)\n"
            '        same_metal(["X1/M1", "X1/M2"], coverage = "none", when = kept),',
        ):
            self.assertIn(words, variant.error)


if __name__ == "__main__":
    ARGUMENTS = sys.argv.pop(1)
    unittest.main()
