# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests Ledare's shared chain (`//ledare/tests/chain_fixture`), whose stages
are a row of cells joined by tracks over them. The domain cell-row placement,
widening, lowering, MIM, and refusal tests live in
`//ledare/layout/draw:draw_cell_rows_test`."""

from __future__ import annotations

import unittest

from ledare.layout import cell_pb2
from ledare.layout.cell import from_library
from ledare.layout.tech import Tech
from ledare.pdk import testing as pdk_testing
from ledare.tests.chain_fixture import testing


class CellRowsTest(unittest.TestCase):
    def test_a_layout_of_a_row_of_cells_finishes(self) -> None:
        """Ledare's shared chain, its stages a row of cells, the second
        mirrored, joined by its stick diagram's tracks over them: `finish`
        checks the placed instances."""
        for name in testing.PDKS:
            with self.subTest(pdk=name):
                cell = testing.draw(pdk_testing.load(name)).cell
                self.assertEqual(
                    sorted(
                        (i.name, i.transform.rotation, i.transform.mirror)
                        for i in cell.instances
                    ),
                    [("X1", 0, False), ("X2", 180, True)],
                )
                # Of each module, the cells given of it are one cell.
                self.assertEqual(len(cell.cells()), 3)

    def test_a_track_lands_where_two_pins_overlap(self) -> None:
        """In the shared chain, as its build drew it, X1's output's pin
        runs from its drain up to its top edge and X2's input's from its
        bottom edge up to its gate, so they overlap over less than either:
        mid's track over the row stands within the overlap, and its vias'
        cuts within the pins, a via on each. Its DRC and LVS are the chain's
        own tests."""
        for name in testing.PDKS:
            with self.subTest(pdk=name):
                cell = from_library(
                    cell_pb2.Library.FromString(
                        testing.built("chain", name).cells.read_bytes()
                    )
                )
                placed = {i.name: i for i in cell.instances}
                output = placed["X1"].pin("y").rect
                into = placed["X2"].pin("a").rect
                low, high = max(output.y0, into.y0), min(output.y1, into.y1)
                self.assertLess(high - low, min(output.height, into.height))
                # Beyond the overlap, each pin runs to its own edge alone.
                self.assertGreater(output.y1, high)
                self.assertLess(into.y0, low)
                cut = Tech(pdk_testing.load(name)).cut_between("m3", "m4").name
                track = [
                    s.rect for s in cell.shapes if s.net == "mid" and s.layer == "m4"
                ]
                cuts = [
                    s.rect for s in cell.shapes if s.net == "mid" and s.layer == cut
                ]
                self.assertTrue(track and cuts)
                for rect in track:
                    self.assertTrue(
                        low <= rect.y0 and rect.y1 <= high, (rect, low, high)
                    )
                # A via on each pin, its cuts within it.
                for pin in (output, into):
                    self.assertTrue([c for c in cuts if pin.contains(c)], (pin, cuts))
                for rect in cuts:
                    self.assertTrue(any(pin.contains(rect) for pin in (output, into)))


if __name__ == "__main__":
    unittest.main()
