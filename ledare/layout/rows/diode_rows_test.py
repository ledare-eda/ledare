# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A row of a diode in native placement: placed through `native.request` and
`native.placed`, its diode drawn once with its own tap, whose rail is the
row's and the diode's terminal in the substrate. Its declaration's checks
and reading from a message are rows/declarations_tests.rs's and
rows/from_message_tests.rs's. Direct exports on the cathode and tap rail
finishing through `draw_for_tests` are in
//ledare/tests/script_layout_test:diode_direct_export_test."""

from __future__ import annotations

import inspect
import unittest

from ledare import units
from ledare.layout.rows import native, testing
from ledare.layout.rows.declarations import RowsError
from ledare.layout.tech import Tech
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import testing as pdk_testing
from ledare.schematic.schematic import Block, Netlist, ground, inout


def _line() -> int:
    """The line of the caller's call."""
    frame = inspect.currentframe()
    assert frame is not None and frame.f_back is not None
    return frame.f_back.f_lineno


def _block(pdk: pdk_lib.Pdk) -> Block:
    """An N+ diode 1 um square, D1, from vss, the substrate, to g."""
    netlist = Netlist()
    diode = pdk.diode_class("ndiode").diode(w=units.um(1), l=units.um(1))
    netlist.add("D1", diode, a="vss", c="g")
    return netlist.build("diode_row", [inout("g"), ground("vss")])


def _place(pdk: pdk_lib.Pdk, row: native.Diodes) -> native.NativeRows:
    """Places `row` on `_block(pdk)` through the rows' placement request."""
    found = native.request(Tech(pdk), _block(pdk).module, rows=(row,))
    return native.placed(found, rows=(row,), mosfets={})


class PlacementTest(unittest.TestCase):
    def test_a_row_draws_its_diode_once_with_its_own_tap(self) -> None:
        for pdk in testing.PDKS:
            with self.subTest(pdk=pdk):
                process = pdk_testing.load(pdk)
                placed = _place(process, native.Diodes(("D1",), "guard"))
                self.assertEqual(dict(placed.diodes), {"D1": 1})
                self.assertEqual(dict(placed.strips), {})
                (row,) = placed.rows
                rail = row.rail
                assert rail is not None
                self.assertEqual((rail.name, rail.kind), ("guard.rail", "rail"))
                self.assertEqual(rail.shape.net, "vss")
                cathode = row.terminal("D1", "c")
                assert cathode is not None
                self.assertEqual(cathode.shape.net, "g")
                self.assertIsNone(row.terminal("D1", "a"))
                self.assertEqual(placed.pins[cathode.name], cathode.shape)

    def test_a_row_of_no_diode_of_the_schematic_is_refused(self) -> None:
        process = pdk_testing.load("sky130A")
        with self.assertRaises(RowsError) as raised:
            line = _line() + 1
            _place(process, native.Diodes(("D9",), "guard"))
        self.assertEqual(
            str(raised.exception),
            f"diode_rows_test.py:{line}: diodes('D9', name='guard'): "
            "D9 is no diode of the schematic",
        )


if __name__ == "__main__":
    unittest.main()
