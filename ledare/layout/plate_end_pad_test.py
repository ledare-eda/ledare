# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""G13's end pads beside a MIM capacitor's bottom plate as its decks grow
it (plate_end_pad_case.py): on gf180mcuD the pads that its reading asks at
a via's two cuts 1.275 um below a leg's foot, where the decks' plate ends,
would stand within the capacitor's 1.2 um, of the plate's own net, and G13
draws neither, saying so; and DRC of the finished cell (the check test).
At origin/main G13 drew both, 1.14 um from the plate, where MIMTM.1 finds
them."""

from __future__ import annotations

import os
import sys
import tempfile
import unittest
from pathlib import Path

from ledare.layout import cell_pb2, plate_end_pad_case
from ledare.layout.geometry import Rect
from ledare.pdk import testing as pdk_testing
from ledare.toolbox.drc import drc_check

CHECK = False


def _apart(a: Rect, foot: int) -> int:
    """How far below `foot` the top of `a` stands."""
    return foot - a.y1


class PlateEndPadTest(unittest.TestCase):
    def test_no_end_pad_stands_within_the_grown_plates_space(self) -> None:
        pdk = pdk_testing.load("gf180mcuD")
        case = plate_end_pad_case.build(pdk)
        space = next(
            c.space_nm
            for c in pdk.descriptor.layout.capacitors
            if c.bottom == case.bottom
        )
        self.assertEqual(len(case.cuts), 2, case.cuts)
        at = [
            o
            for o in case.cell.end_pad_outcomes
            if o.metal == case.bottom and o.cut.rect in case.cuts
        ]
        self.assertEqual(len(at), 2, case.cell.end_pad_outcomes)
        for outcome in at:
            self.assertEqual(outcome.status, cell_pb2.END_PAD_BLOCKED, outcome)
            self.assertEqual(outcome.why, "the MIM plate's space", outcome)
        # Every shape of the plate's layer below the foot, what Ledare drew
        # and what G13 added, keeps the capacitor's space from the decks'
        # plate but the stub, which continues the leg.
        below = [
            s
            for s in case.cell.shapes
            if s.layer == case.bottom and s.rect.y1 < case.foot
        ]
        self.assertTrue(below)
        for shape in below:
            self.assertGreaterEqual(_apart(shape.rect, case.foot), space, shape)

    def test_the_finished_cell_passes_drc(self) -> None:
        if not CHECK:
            self.skipTest("the check test's alone")
        pdk = pdk_testing.load("gf180mcuD")
        directory = Path(
            os.environ.get("TEST_UNDECLARED_OUTPUTS_DIR") or tempfile.mkdtemp()
        )
        case = plate_end_pad_case.build(pdk)
        drawing = directory / "plate_end_pad.gds"
        drawing.write_bytes(case.gds)
        drc = drc_check.drc_report(pdk, drawing, directory / "drc")
        self.assertEqual(drc.violations, 0, drc)


if __name__ == "__main__":
    if sys.argv[1:2] == ["--check"]:
        CHECK = True
        del sys.argv[1]
    unittest.main()
