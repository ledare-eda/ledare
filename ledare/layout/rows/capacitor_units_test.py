"""Rows of capacitor units in native placement (`native.capacitor_units`):
the declaration and what it refuses, at its line; its units placed through
the placement's request, their terminals, the row's bound and its spaces,
the plates that it counts, among other rows of units and beside a tap row
that ties the substrate; read from its message; and the turned units that
`Layout` records in its cell, its rows placed from a procedural layout of
rows alone. Its drawing's own figures, its pitch, legs and
turns, are rows/units_tests.rs's."""

from __future__ import annotations

import inspect
import unittest
from collections.abc import Sequence
from typing import Any, cast

from ledare import units
from ledare.circuit import circuit_pb2
from ledare.layout.layout import Layout, LayoutError, tap
from ledare.layout.rows import declarations_pb2, native, testing
from ledare.layout.rows.declarations import RowsError
from ledare.layout.rows.from_message import declared
from ledare.layout.stick.cases import script_rows
from ledare.layout.tech import Tech
from ledare.pdk import pdk as pdk_lib
from ledare.schematic.schematic import Block, Netlist, ground, inout


def _block(pdk: pdk_lib.Pdk) -> Block:
    """Two capacitors of two units each, from top to b1 and b2, C1 5 um
    square and C2 5 um wide and 8 um long, and a ground port, vss."""
    mim = pdk.capacitor_class("mim")
    netlist = Netlist()
    netlist.add(
        "C1",
        mim.capacitor(w=units.um(5), l=units.um(5), multiplier=2),
        a="top",
        b="b1",
    )
    netlist.add(
        "C2",
        mim.capacitor(w=units.um(5), l=units.um(8), multiplier=2),
        a="top",
        b="b2",
    )
    return netlist.build(
        "capacitor_units",
        [inout("top"), inout("b1"), inout("b2"), ground("vss", no_connect=True)],
    )


def _capacitors(pdk: pdk_lib.Pdk) -> dict[str, circuit_pb2.PdkCapacitor]:
    devices = _block(pdk).module.netlist.devices
    return {d.name: d.pdk_capacitor for d in devices if d.HasField("pdk_capacitor")}


def _place(tech: Tech, rows: Sequence[native.Native]) -> native.NativeRows:
    return testing.place(
        tech, rows, {}, capacitors=_capacitors(tech.pdk), grounds=("vss",)
    )


def _line() -> int:
    """The line of the caller's call."""
    frame = inspect.currentframe()
    assert frame is not None and frame.f_back is not None
    return frame.f_back.f_lineno


class DeclarationTest(unittest.TestCase):
    def test_a_row_names_a_capacitor_or_none_at_each_place(self) -> None:
        row = native.capacitor_units(
            "C1 - C2 C1", name="units", legs="down", turned={"C2": 90}
        )
        self.assertEqual(row.places, ("C1", "-", "C2", "C1"))
        self.assertEqual(row.names, ("C1", "C2"))
        self.assertEqual((row.legs, row.turned), ("down", (("C2", 90),)))
        self.assertEqual(row.images(), {})
        self.assertEqual(
            repr(row),
            "capacitor_units('C1 - C2 C1', name='units', legs='down', "
            "turned={'C2': 90})",
        )

    def test_a_row_that_isnt_one_is_refused_at_its_line(self) -> None:
        for pattern, legs, turned, message in (
            ("C1 | C1", "down", None, "its pattern holds '|'"),
            ("- -", "down", None, "it names no capacitor"),
            ("C1", "left", None, "legs is 'left'; its units' legs leave them"),
            ("C1", "up", {"C2": 90}, "turns C2, which it doesn't name"),
            ("C1", "up", {"C1": 45}, "turns C1 45 degrees"),
        ):
            with self.subTest(message=message):
                with self.assertRaises(RowsError) as raised:
                    line = _line() + 1
                    native.capacitor_units(
                        pattern, name="units", legs=cast(Any, legs), turned=turned
                    )
                self.assertTrue(
                    str(raised.exception).startswith(
                        f"capacitor_units_test.py:{line}: capacitor_units("
                    ),
                    str(raised.exception),
                )
                self.assertIn(message, str(raised.exception))

    def test_a_row_is_read_from_its_message(self) -> None:
        message = declarations_pb2.Declarations()
        frame = message.frames.add()
        row = frame.rows.add().capacitor_units
        row.places.extend(["C1", "-", "C1"])
        row.name.str = "units"
        row.legs.str = "up"
        row.turned.add(instance="C1", degrees=180)
        row.source = "units.stk.star:4"
        found = declared(message)
        assert found.rows is not None
        (units_row,) = found.rows
        self.assertEqual(
            units_row,
            native.CapacitorUnits(
                ("C1", "-", "C1"),
                "units",
                "up",
                (("C1", 180),),
                source="units.stk.star:4",
            ),
        )
        row.legs.str = "left"
        with self.assertRaisesRegex(RowsError, "legs is 'left', not 'down' or 'up'"):
            declared(message)


class PlacementTest(unittest.TestCase):
    def test_units_of_two_rows_over_a_tie(self) -> None:
        for pdk in testing.PDKS:
            with self.subTest(pdk=pdk):
                tech = testing.tech(pdk)
                (rules,) = tech.rules.capacitors
                upper = native.capacitor_units("C1 - C1", name="upper", legs="down")
                lower = native.capacitor_units(
                    "C2 C2", name="lower", legs="up", turned={"C2": 270}
                )
                result = _place(tech, (upper, lower, tap("vss", name="tie")))
                self.assertEqual(dict(result.plates), {"C1": 2, "C2": 2})
                top, bottom, tie = result.rows
                # Each unit's terminals: its pad, a, over its top plate, and
                # its leg's foot, b, k counting the capacitor's units in the
                # row.
                a = top.terminal("C1", "a.0")
                b = top.terminal("C1", "b.1")
                assert a is not None and b is not None
                self.assertEqual((a.kind, a.shape.net), ("terminal", "top"))
                self.assertEqual((b.shape.layer, b.shape.net), (rules.bottom, "b1"))
                self.assertIsNone(top.terminal("C1", "a.2"))
                self.assertEqual(result.pins[b.name], b.shape)
                self.assertEqual(result.anchors[b.name], "upper")
                # The upper row's feet below it, the lower's above it: the
                # channel between them, from foot to foot.
                self.assertEqual(top.active.y0, b.shape.rect.y0)
                foot = bottom.terminal("C2", "b.0")
                assert foot is not None
                self.assertEqual(bottom.active.y1, foot.shape.rect.y1)
                self.assertGreaterEqual(
                    top.envelope.y0 - bottom.envelope.y1, rules.space_nm
                )
                self.assertEqual(
                    result.object_spaces["row.upper"][rules.bottom], rules.space_nm
                )
                # The tie spans the rows of units below them. It draws
                # nothing on the bottom plate's layer, so it keeps the rules
                # between their shapes, not the plate's space.
                assert tie.rail is not None
                for row in (top, bottom):
                    self.assertLessEqual(tie.rail.shape.rect.x0, row.envelope.x0)
                    self.assertGreaterEqual(tie.rail.shape.rect.x1, row.envelope.x1)
                self.assertIn(
                    bottom.envelope.y0 - tie.envelope.y1, range(rules.space_nm)
                )

    def test_what_the_rows_taken_refuse(self) -> None:
        tech = testing.tech("sky130A")
        for rows, message in (
            (
                (native.capacitor_units("C1 -", name="units", legs="down"),),
                "place_rows draws 1 unit of C1 in rows units, but the "
                "schematic's C1 has 2",
            ),
            (
                (
                    native.capacitor_units(
                        "C2", name="upper", legs="down", turned={"C2": 90}
                    ),
                    native.capacitor_units("C1 C2 C1", name="lower", legs="down"),
                ),
                "its units are of one extent as drawn",
            ),
            (
                (
                    native.capacitor_units(
                        "C2", name="upper", legs="down", turned={"C2": 90}
                    ),
                    native.capacitor_units("C2", name="lower", legs="down"),
                    native.capacitor_units("C1 C1", name="third", legs="down"),
                ),
                "C2 isn't square, but row 'upper' turns its units a quarter and "
                "row 'lower' doesn't",
            ),
        ):
            with self.subTest(message=message):
                with self.assertRaisesRegex(RowsError, message):
                    _place(tech, rows)


# Two rows of units over a tie, the lower's turned a quarter, and a row of
# C1 whole beside its units, as procedural layouts of rows alone, which a
# `Layout` places as the drawing step's script mode does (`script_rows.rows`).
_TURNED = """def layout():
    place_rows([
        capacitor_units("upper", "C1 C1", legs = "down"),
        capacitor_units("lower", "C2 C2", legs = "up", turned = {"C2": 90}),
        rail("tie", "vss"),
    ])
"""
_WHOLE_AND_UNITS = """def layout():
    place_rows([
        capacitors("whole", "C1", contacts = "left"),
        capacitor_units("units", "C2 C1 C2", legs = "down"),
    ])
"""


class LayoutTest(unittest.TestCase):
    def test_a_cell_records_its_turned_units(self) -> None:
        """The units turned a quarter are recorded in the cell, each
        capacitor once with its turned units' top plates, as a row of a
        capacitor turned a quarter is, so that LVS compares a capacitor whose
        units Magic reads swapped with its width and length swapped."""
        for pdk in testing.PDKS:
            with self.subTest(pdk=pdk):
                process = pdk_lib.load(pdk)
                layout = Layout(_block(process), process)
                script_rows.rows(layout, "turned_units.stk.star", text=_TURNED)
                (record,) = layout._turned_devices()
                self.assertEqual((record.device, record.rotation), ("C2", 90))
                self.assertEqual(len(record.plates), 2)
                for plate in record.plates:
                    self.assertEqual((plate.width, plate.height), (8000, 5000))
                placed = layout.native_rows
                assert placed is not None
                self.assertEqual(dict(placed.plates), {"C1": 2, "C2": 2})

    def test_a_capacitor_drawn_whole_and_as_units_is_refused(self) -> None:
        process = pdk_lib.load("gf180mcuD")
        layout = Layout(_block(process), process)
        with self.assertRaisesRegex(
            LayoutError, "draws C1 in a row of its own and in rows of capacitor units"
        ):
            script_rows.rows(layout, "whole_and_units.stk.star", text=_WHOLE_AND_UNITS)


if __name__ == "__main__":
    unittest.main()
