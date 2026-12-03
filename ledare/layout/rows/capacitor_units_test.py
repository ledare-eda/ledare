# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Rows of capacitor units in native placement (`native.CapacitorUnits`):
its units placed through the placement's request, their terminals, the row's
bound and its spaces, the plates that it counts, among other rows of units
and beside a tap row that ties the substrate. Its declaration's checks and
reading from a message are rows/declarations_tests.rs's and
rows/from_message_tests.rs's; its drawing's own figures, its pitch, legs and
turns, are rows/units_tests.rs's; a cell's record of its turned units is
//ledare/tests/capacitor_units_test:turned_units_record_test's."""

from __future__ import annotations

import unittest
from collections.abc import Sequence

from ledare import units
from ledare.circuit import circuit_pb2
from ledare.layout.rows import native, testing
from ledare.layout.rows.declarations import RowsError, tap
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


class PlacementTest(unittest.TestCase):
    def test_units_of_two_rows_over_a_tie(self) -> None:
        for pdk in testing.PDKS:
            with self.subTest(pdk=pdk):
                tech = testing.tech(pdk)
                (rules,) = tech.rules.capacitors
                upper = native.CapacitorUnits(("C1", "-", "C1"), "upper", "down")
                lower = native.CapacitorUnits(
                    ("C2", "C2"), "lower", "up", (("C2", 270),)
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
                (native.CapacitorUnits(("C1", "-"), "units", "down"),),
                "place_rows draws 1 unit of C1 in rows units, but the "
                "schematic's C1 has 2",
            ),
            (
                (
                    native.CapacitorUnits(("C2",), "upper", "down", (("C2", 90),)),
                    native.CapacitorUnits(("C1", "C2", "C1"), "lower", "down"),
                ),
                "its units are of one extent as drawn",
            ),
            (
                (
                    native.CapacitorUnits(("C2",), "upper", "down", (("C2", 90),)),
                    native.CapacitorUnits(("C2",), "lower", "down"),
                    native.CapacitorUnits(("C1", "C1"), "third", "down"),
                ),
                "C2 isn't square, but row 'upper' turns its units a quarter and "
                "row 'lower' doesn't",
            ),
        ):
            with self.subTest(message=message):
                with self.assertRaisesRegex(RowsError, message):
                    _place(tech, rows)

    def test_a_capacitor_drawn_whole_and_as_units_is_refused(self) -> None:
        rows = (
            native.Capacitors(("C1",), "whole", "left"),
            native.CapacitorUnits(("C2", "C1", "C2"), "units", "down"),
        )
        for pdk in testing.PDKS:
            with self.subTest(pdk=pdk):
                with self.assertRaises(RowsError) as raised:
                    _place(testing.tech(pdk), rows)
                self.assertEqual(
                    str(raised.exception),
                    "place_rows draws C1 in a row of its own and in rows of "
                    "capacitor units; a capacitor is drawn whole or as units",
                )

    def test_mirrored_row_of_units_places_through_the_request(self) -> None:
        for pdk in testing.PDKS:
            with self.subTest(pdk=pdk):
                tech = testing.tech(pdk)
                row = native.CapacitorUnits(
                    ("C1", "-"), "caps", "down", right=("-", "C1")
                )
                self.assertEqual(row.images(), {"C1": "C1"})
                self.assertEqual(
                    repr(row),
                    "capacitor_units('C1 - | - C1', name='caps', legs='down')",
                )
                result = _place(tech, (row,))
                self.assertEqual(dict(result.plates), {"C1": 2})
                (placed,) = result.rows
                a0 = placed.terminal("C1", "a.0")
                a1 = placed.terminal("C1", "a.1")
                assert a0 is not None and a1 is not None
                self.assertEqual(a0.shape.rect.x0, -a1.shape.rect.x1)
                self.assertEqual(a0.shape.rect.x1, -a1.shape.rect.x0)

    def test_empty_token_legacy_declaration_is_refused(self) -> None:
        with self.assertRaises(RowsError) as raised:
            native.CapacitorUnits(("- -",), "caps", "down")
        self.assertIn("it names no capacitor", str(raised.exception))

    def test_conflicting_unit_images_are_refused(self) -> None:
        for left, right, expected in (
            (
                ("A", "A"),
                ("B", "C"),
                "A is mirrored to C and to B; every unit of a capacitor must "
                "mirror onto units of one capacitor",
            ),
            (
                ("A", "B"),
                ("C", "C"),
                "C is mirrored to A and to B; every unit of a capacitor must "
                "mirror onto units of one capacitor",
            ),
        ):
            with self.subTest(left=left, right=right):
                row = native.CapacitorUnits(left, "caps", "down", right=right)
                with self.assertRaises(RowsError) as raised:
                    row.images()
                self.assertIn(expected, str(raised.exception))


if __name__ == "__main__":
    unittest.main()
