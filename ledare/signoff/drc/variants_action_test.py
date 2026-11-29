# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests DRC's two actions as a layout's target runs them (`layout_drc`: the
package's hierarchical run of the decks, then the adapter), on a layout
whose violation is in a child two levels down, in a cell that the top places
twice, once mirrored (variants_fixture.py): the deck reports it in two
variants of the child, and the report keeps each place's cell, variant and
the one placement of it that KLayout's report lists, which the sign-off
table places it at (drc_tests.rs, `the_fixtures_variants_are_placed`)."""

from __future__ import annotations

import sys
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare.signoff.drc import drc_report_pb2


class VariantsActionTest(unittest.TestCase):
    def test_a_violation_in_two_variants_keeps_their_placements(self) -> None:
        files = runfiles.Create()
        assert files is not None
        located = files.Rlocation(sys.argv[1])
        assert located is not None
        report = drc_report_pb2.DrcReport.FromString(Path(located).read_bytes())
        (deck,) = [d for d in report.decks if d.deck == "gf180mcu.drc"]
        (width,) = [r for r in deck.rules if r.name == "M1.1"]
        self.assertEqual(width.violations, 2)
        self.assertEqual(
            sorted(
                (
                    p.cell,
                    p.variant,
                    (p.bounds_nm.x0, p.bounds_nm.y0, p.bounds_nm.x1, p.bounds_nm.y1),
                    (
                        p.first_placement.angle_degrees,
                        p.first_placement.mirror,
                        p.first_placement.magnification,
                        p.first_placement.dx_nm,
                        p.first_placement.dy_nm,
                    ),
                )
                for p in width.places
            ),
            [
                ("CHILD", "m90", (0, 2000, 2000, 2100), (180.0, True, 1.0, 19000, 0)),
                ("CHILD", "r0", (0, 2000, 2000, 2100), (0.0, False, 1.0, 1000, 0)),
            ],
        )


if __name__ == "__main__":
    unittest.main(argv=sys.argv[:1])
