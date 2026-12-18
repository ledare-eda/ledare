# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""DRC of the end pads that G13 draws with the same-net fill of the
notches that they would leave (notch_fill_case.py)."""

from __future__ import annotations

import os
import sys
import tempfile
import unittest
from pathlib import Path

from ledare.layout import cell_pb2, notch_fill_case
from ledare.pdk import testing as pdk_testing
from ledare.toolbox.drc import drc_check

PDK = ""


class NotchFillCheckTest(unittest.TestCase):
    def test_the_filled_pads_pass_drc_and_their_guideline(self) -> None:
        """Both pads are drawn, with two fills, one between them and one
        beside the second, and the deck finds no rule's violation and no
        end landing without its pad."""
        pdk = pdk_testing.load(PDK)
        directory = Path(
            os.environ.get("TEST_UNDECLARED_OUTPUTS_DIR") or tempfile.mkdtemp()
        )
        case = notch_fill_case.build(pdk)
        drawn = [o for o in case.cell.end_pad_outcomes if o.metal == "m1"]
        self.assertEqual(
            [o.status for o in drawn],
            [cell_pb2.END_PAD_DRAWN, cell_pb2.END_PAD_DRAWN],
        )
        added = [s for s in case.cell.shapes if s.layer == "m1" and s.relaxed_strip]
        pads = [s for s in added if any(s.rect.contains(c) for c in case.cuts)]
        self.assertEqual((len(pads), len(added) - len(pads)), (2, 2), added)
        drawing = directory / "layout.gds"
        drawing.write_bytes(case.gds)
        drc = drc_check.drc_report(pdk, drawing, directory / "drc")
        self.assertEqual(drc.violations, 0, drc)
        landings = [
            violation
            for output in drc.guidelines
            if output.name.startswith("DMF.5")
            for violation in output.violations
        ]
        self.assertEqual(landings, [])


if __name__ == "__main__":
    PDK = sys.argv[1]
    del sys.argv[1:2]
    unittest.main()
