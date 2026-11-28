"""A row of a diode in native placement: its declaration read from its message
(from_message.py), refused as the rows' crate refuses it, and placed through
`native.request` and `native.placed`, its diode drawn once with its own tap,
whose rail is the row's and the diode's terminal in the substrate. Direct
exports on the cathode and tap rail finishing through `draw_for_tests` are in
//ledare/tests/script_layout_test:diode_direct_export_test."""

from __future__ import annotations

import inspect
import unittest

from ledare import units
from ledare.layout.rows import declarations_pb2, native, testing
from ledare.layout.rows.declarations import RowsError
from ledare.layout.rows.from_message import declared
from ledare.layout.tech import Tech
from ledare.pdk import pdk as pdk_lib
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


class DeclarationTest(unittest.TestCase):
    def test_a_row_is_read_from_its_message(self) -> None:
        message = declarations_pb2.Declarations()
        frame = message.frames.add()
        row = frame.rows.add().diodes
        row.names.append("D1")
        row.name.str = "guard"
        row.source = "diodes.stk:4"
        found = declared(message)
        assert found.rows is not None
        (diodes_row,) = found.rows
        self.assertEqual(
            diodes_row, native.Diodes(("D1",), "guard", source="diodes.stk:4")
        )
        self.assertEqual(repr(diodes_row), "diodes('D1', name='guard')")
        assert isinstance(diodes_row, native.Diodes)
        self.assertEqual(diodes_row.images(), {})
        row.names.append("D2")
        with self.assertRaisesRegex(
            RowsError,
            r"^diodes\.stk:4: diodes\('D1 D2', name='guard'\): it names 2 diodes",
        ):
            declared(message)
        row.ClearField("names")
        row.names.append("D1")
        row.name.int = 3
        with self.assertRaisesRegex(RowsError, "name is 3, not a str"):
            declared(message)


class PlacementTest(unittest.TestCase):
    def test_a_row_draws_its_diode_once_with_its_own_tap(self) -> None:
        for pdk in testing.PDKS:
            with self.subTest(pdk=pdk):
                process = pdk_lib.load(pdk)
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
        process = pdk_lib.load("sky130A")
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
