"""Capacitor rows in native placement (`native.capacitors`): drawn as
`passives.capacitor` draws a MIM capacitor, centred on the axis by its top
plates, its terminals the metal above its bottom plate, its bound keeping
other metal of the plate's layer the drawing's clearance; stacked among the
rows by the rules between their shapes and that clearance, which the rows'
metal of the plate's layer keeps, the rows' implants and wells ending where
a capacitor row stands."""

from __future__ import annotations

import inspect
import unittest
from collections.abc import Sequence
from typing import Any, cast

from ledare import units
from ledare.circuit import circuit_pb2
from ledare.layout.devices import passives
from ledare.layout.geometry import Rect, Transform
from ledare.layout.rows import native, testing
from ledare.layout.rows.declarations import DeclarationError, RowsError, row, tap
from ledare.layout.tech import Tech
from ledare.pdk import pdk as pdk_lib
from ledare.schematic.schematic import Netlist, ground, inout, supply

_IMPLANTS = ("nplus", "pplus", "nwell")


def _block(
    pdk: pdk_lib.Pdk, multiplier: int = 1
) -> tuple[
    dict[str, circuit_pb2.Mosfet],
    dict[str, circuit_pb2.PdkResistor],
    dict[str, circuit_pb2.PdkCapacitor],
]:
    """An inverter's MOSFETs, a second PMOS beside them, MP2, a MIM
    capacitor 6 by 5 um from y to a, CC, of ``multiplier`` top plates, a
    second one, C2, and a resistor 2 um long from vdd to y, R1."""
    core = pdk.device_class("core")
    least = core.min_length_nm
    mim = pdk.capacitor_class("mim")
    netlist = Netlist()
    netlist.add("MP", core.pmos(w=2000, l=least), d="y", g="a", s="vdd", b="vdd")
    netlist.add("MN", core.nmos(w=1000, l=least), d="y", g="a", s="vss", b="vss")
    netlist.add("MP2", core.pmos(w=2000, l=least), d="y", g="a", s="vdd", b="vdd")
    cap = mim.capacitor(w=units.um(6), l=units.um(5), multiplier=multiplier)
    netlist.add("CC", cap, a="y", b="a")
    netlist.add("C2", mim.capacitor(w=units.um(6), l=units.um(5)), a="y", b="vss")
    unit = pdk.resistor_class("poly_high").resistor(l=units.um(2))
    netlist.add("R1", unit, a="vdd", b="y", body="vss")
    block = netlist.build(
        "capacitor_rows",
        [inout("a"), inout("y"), supply("vdd"), ground("vss")],
    )
    devices = block.module.netlist.devices
    mosfets = {d.name: d.mosfet for d in devices if d.HasField("mosfet")}
    resistors = {d.name: d.pdk_resistor for d in devices if d.HasField("pdk_resistor")}
    capacitors = {
        d.name: d.pdk_capacitor for d in devices if d.HasField("pdk_capacitor")
    }
    return mosfets, resistors, capacitors


def _place(
    tech: Tech,
    rows: Sequence[native.Native],
    multiplier: int = 1,
    gaps: Sequence[native.Gap] = (),
) -> native.NativeRows:
    mosfets, resistors, capacitors = _block(tech.pdk, multiplier)
    return testing.place(
        tech,
        rows,
        mosfets,
        resistors=resistors,
        capacitors=capacitors,
        gaps=gaps,
        grounds=("vss",),
    )


def _above(tech: Tech) -> str:
    """The metal above the capacitor's bottom plate, its terminals'."""
    (rules,) = tech.rules.capacitors
    return tech.conductors[tech.conductors.index(rules.bottom) + 1]


def _apart(a: Rect, b: Rect) -> int:
    """How far apart two rectangles are, along the axis that parts them
    more; negative where they overlap."""
    return max(a.x0 - b.x1, b.x0 - a.x1, a.y0 - b.y1, b.y0 - a.y1)


def _line() -> int:
    """The line of the caller's call, where a row's declaration on it
    records its source."""
    frame = inspect.currentframe()
    assert frame is not None and frame.f_back is not None
    return frame.f_back.f_lineno


class RowStringTest(unittest.TestCase):
    def test_a_row_names_one_capacitor_and_its_contacts_side(self) -> None:
        cc = native.capacitors("CC", name="cc", contacts="left")
        self.assertEqual((cc.names, cc.name, cc.contacts), (("CC",), "cc", "left"))
        self.assertEqual(cc.images(), {})
        self.assertEqual(repr(cc), "capacitors('CC', name='cc', contacts='left')")

    def test_a_row_that_isnt_one_is_refused(self) -> None:
        for names, contacts, message in (
            ("", "left", "names no capacitor"),
            ("C1 C2", "left", "names 2 capacitors; a row draws one capacitor"),
            ("C1 | C2", "left", r'it has no axis, "\|"'),
            ("C1", "up", "contacts is 'up'; its bottom plate's cuts stand"),
        ):
            with self.subTest(names=names, contacts=contacts):
                with self.assertRaisesRegex(RowsError, message):
                    native.capacitors(names, name="c", contacts=cast(Any, contacts))

    def test_a_row_turns_its_capacitor(self) -> None:
        cc = native.capacitors("CC", name="cc", contacts="left", turned={"CC": 90})
        self.assertEqual(cc.turned, (("CC", 90),))
        self.assertEqual(
            repr(cc), "capacitors('CC', name='cc', contacts='left', turned={'CC': 90})"
        )
        for turned, message in (
            ({"C2": 90}, "turns C2, which it doesn't name"),
            ({"CC": 45}, "turns CC 45 degrees; a turn is counterclockwise"),
        ):
            with self.subTest(message=message):
                with self.assertRaisesRegex(RowsError, message):
                    native.capacitors("CC", name="cc", contacts="left", turned=turned)


class PlacementTest(unittest.TestCase):
    def test_a_capacitor_alone(self) -> None:
        # Drawn as passives.capacitor draws it, its top plates centred on
        # the axis; its terminals the metal above its bottom plate; its
        # bound the box of its conductors and cuts, which keeps other metal
        # of the bottom plate's layer the drawing's clearance.
        for pdk in testing.PDKS:
            for contacts in ("left", "right"):
                with self.subTest(pdk=pdk, contacts=contacts):
                    tech = testing.tech(pdk)
                    (rules,) = tech.rules.capacitors
                    cc = native.capacitors("CC", name="cc", contacts=contacts)
                    result = _place(tech, (cc,))
                    placed = result.row(cc)
                    _, _, capacitors = _block(tech.pdk)
                    drawing = passives.capacitor(tech, "CC", capacitors["CC"], contacts)
                    plates = [s.rect for s in result.shapes if s.layer == rules.plate]
                    middle = Rect.bounding(plates).x0 + Rect.bounding(plates).x1
                    self.assertLess(abs(middle), 2 * tech.grid)
                    dx = result.shapes[0].rect.x0 - drawing.shapes[0].rect.x0
                    self.assertEqual(
                        sorted(
                            (s.layer, s.rect.moved(-dx, 0), s.net)
                            for s in result.shapes
                        ),
                        sorted((s.layer, s.rect, s.net) for s in drawing.shapes),
                    )
                    self.assertEqual(result.plates, {"CC": 1})
                    self.assertEqual((result.fingers, result.strips), ({}, {}))
                    self.assertEqual(result.reaches, ())
                    self.assertIsNone(placed.rail)
                    a, b = placed.terminal("CC", "a"), placed.terminal("CC", "b")
                    assert a is not None and b is not None
                    self.assertEqual(
                        [c.name for c in placed.contacts],
                        ["cc.CC.b", "cc.CC.a"]
                        if contacts == "left"
                        else ["cc.CC.a", "cc.CC.b"],
                    )
                    for c, net in ((a, "y"), (b, "a")):
                        self.assertEqual(
                            (c.kind, c.up, c.shape.layer, c.shape.net),
                            ("terminal", None, _above(tech), net),
                        )
                        self.assertEqual(result.pins[c.name], c.shape)
                        self.assertEqual(result.anchors[c.name], "cc")
                        self.assertEqual(result.anchors[c.obstacle], "cc")
                    bottom = next(
                        s.rect for s in result.shapes if s.layer == rules.bottom
                    )
                    self.assertEqual(result.objects["row.cc"], bottom)
                    self.assertEqual(placed.active, bottom)
                    self.assertEqual(
                        placed.envelope, Rect.bounding(s.rect for s in result.shapes)
                    )
                    layers = result.object_layers["row.cc"]
                    self.assertIn(rules.bottom, layers)
                    self.assertIn(_above(tech), layers)
                    self.assertFalse(set(layers) & {"cap_mk", "ndmy"})
                    self.assertEqual(
                        result.object_spaces,
                        {
                            "row.cc": {
                                rules.bottom: rules.space_nm,
                                **{layer: 0 for layer in rules.no_straddle},
                            }
                        },
                    )
                    self.assertEqual(set(result.owners), set(result.shapes))

    def test_a_capacitor_turned(self) -> None:
        """A turned capacitor is its drawing turned counterclockwise about
        its origin, its top plates centred on the axis, the side of its
        bottom plate's cuts, terminal b, turning with it: contacts on the
        left stand below its top plates turned 90, at their right turned
        180, and above them turned 270."""
        side = {
            90: lambda a, b: b.cy < a.cy,
            180: lambda a, b: b.cx > a.cx,
            270: lambda a, b: b.cy > a.cy,
        }
        for pdk in testing.PDKS:
            for angle, holds in side.items():
                with self.subTest(pdk=pdk, angle=angle):
                    tech = testing.tech(pdk)
                    (rules,) = tech.rules.capacitors
                    cc = native.capacitors(
                        "CC", name="cc", contacts="left", turned={"CC": angle}
                    )
                    result = _place(tech, (cc,))
                    placed = result.row(cc)
                    _, _, capacitors = _block(tech.pdk)
                    drawing = passives.capacitor(tech, "CC", capacitors["CC"], "left")
                    turn = Transform(0, 0, angle, False)
                    turned = [
                        (s.layer, turn.rect(s.rect), s.net) for s in drawing.shapes
                    ]
                    plates = [s.rect for s in result.shapes if s.layer == rules.plate]
                    box = Rect.bounding(plates)
                    self.assertLess(abs(box.x0 + box.x1), 2 * tech.grid)
                    first = turned[0][1]
                    found = next(
                        s.rect for s in result.shapes if s.layer == turned[0][0]
                    )
                    dx, dy = found.x0 - first.x0, found.y0 - first.y0
                    self.assertEqual(
                        sorted((s.layer, s.rect, s.net) for s in result.shapes),
                        sorted(
                            (layer, r.moved(dx, dy), net) for layer, r, net in turned
                        ),
                    )
                    a, b = placed.terminal("CC", "a"), placed.terminal("CC", "b")
                    assert a is not None and b is not None
                    self.assertTrue(holds(a.shape.rect, b.shape.rect))
                    for c, net in ((a, "y"), (b, "a")):
                        self.assertEqual(
                            (c.shape.layer, c.shape.net), (_above(tech), net)
                        )
                        self.assertEqual(result.pins[c.name], c.shape)
                    self.assertEqual(
                        placed.envelope, Rect.bounding(s.rect for s in result.shapes)
                    )
                    self.assertEqual(set(result.owners), set(result.shapes))

    def test_top_plates_side_by_side_are_centred(self) -> None:
        tech = testing.tech("sky130A")
        cc = native.capacitors("CC", name="cc", contacts="right")
        result = _place(tech, (cc,), multiplier=2)
        self.assertEqual(result.plates, {"CC": 2})
        plates = [s.rect for s in result.shapes if s.layer == "capm"]
        self.assertEqual(len(plates), 2)
        box = Rect.bounding(plates)
        self.assertLess(abs(box.x0 + box.x1), 2 * tech.grid)

    def test_a_capacitor_over_a_resistor(self) -> None:
        # Two passive rows keep each one's clearance: the resistor's, its
        # markers' largest space, from its box, by every shape of the
        # capacitor; the capacitor's, its bottom plate's space, by the
        # resistor's metal of that layer, of which it draws none.
        for pdk in testing.PDKS:
            with self.subTest(pdk=pdk):
                tech = testing.tech(pdk)
                (rules,) = tech.rules.capacitors
                result = _place(
                    tech,
                    (
                        native.capacitors("CC", name="cc", contacts="left"),
                        native.resistors("R1", name="r"),
                    ),
                )
                upper, lower = result.rows
                self.assertEqual(upper.envelope.y0 - lower.envelope.y1, lower.clearance)
                self.assertLess(lower.clearance, rules.space_nm)
                self.assertEqual(result.stated, (native.auto,))

    def test_a_row_between_rows_ends_their_implants_and_wells(self) -> None:
        for pdk in testing.PDKS:
            with self.subTest(pdk=pdk):
                tech = testing.tech(pdk)
                (rules,) = tech.rules.capacitors
                cc = native.capacitors("CC", name="cc", contacts="left")
                result = _place(
                    tech,
                    (
                        tap("vdd", name="power"),
                        row("MP", name="pmos", sd="down"),
                        cc,
                        row("MN", name="nmos", sd="up"),
                        tap("vss", name="ground"),
                    ),
                    gaps=(0, 0, 2000, 0),
                )
                placed = result.row(cc)
                self.assertGreaterEqual(
                    placed.envelope.y0 - result.rows[3].envelope.y1, 2000
                )
                ours = {s for s, r in result.owners.items() if r == "cc"}
                others = [s for s in result.shapes if s not in ours]
                plates = [s.rect for s in ours if s.layer == rules.plate]
                # The rows' implants and wells end at it: none reaches past
                # it.
                implants = [s for s in others if s.layer in _IMPLANTS]
                self.assertTrue(implants)
                for s in implants:
                    self.assertFalse(
                        s.rect.y0 < placed.envelope.y0
                        and s.rect.y1 > placed.envelope.y1,
                        (s, placed.envelope),
                    )
                # Other metal of its bottom plate's layer keeps the plate's
                # space from it, and no shape on a layer that its top plate
                # mustn't straddle (sky130A's capm.10) reaches under it.
                for s in others:
                    if s.layer == rules.bottom:
                        self.assertGreaterEqual(
                            _apart(s.rect, placed.envelope), rules.space_nm, s
                        )
                    if s.layer in rules.no_straddle:
                        for plate in plates:
                            self.assertFalse(s.rect.overlaps(plate), (s, plate))
                # One well, the PMOS row's, which ends above the top plates:
                # it may reach past the row's envelope into the capacitor's,
                # by its enclosure of the diffusion, as no rule but
                # sky130A's capm.10 keeps it from the capacitor.
                wells = [s for s in result.shapes if s.layer == "nwell"]
                self.assertEqual(len(wells), 1)
                self.assertTrue(wells[0].rect.contains(result.rows[1].active))
                self.assertGreaterEqual(
                    wells[0].rect.y0, max(p.y1 for p in plates), wells[0]
                )

    def test_a_row_of_a_capacitor_ends_a_well(self) -> None:
        # Outside wells, as it is drawn, a capacitor row ends a run of rows
        # in a well, as a row of resistors does.
        for pdk in testing.PDKS:
            with self.subTest(pdk=pdk):
                tech = testing.tech(pdk)
                with self.assertRaisesRegex(
                    DeclarationError,
                    "vdd is the bulk of PMOS transistors, so these are a well's "
                    "taps, but no PMOS row is in their well; put the row next to "
                    "a PMOS row, or to a well's taps next to one, with no passive "
                    "row between them, which ends a well",
                ):
                    _place(
                        tech,
                        (
                            tap("vdd", name="power"),
                            native.capacitors("CC", name="cc", contacts="left"),
                            row("MP", name="pmos", sd="down"),
                            row("MN", name="nmos", sd="up"),
                            tap("vss", name="ground"),
                        ),
                    )
                # A PMOS row below it, whose well's taps stand above it.
                with self.assertRaisesRegex(
                    DeclarationError,
                    r"no `?tap\(\"vdd\"\)`? row reaches these PMOS transistors' bulk "
                    r"in their well; add `?tap\(\"vdd\"\)`? in their well, next to "
                    "this row or to another in it, with no passive row between "
                    "them, which ends a well",
                ):
                    _place(
                        tech,
                        (
                            tap("vdd", name="power"),
                            row("MP", name="pmos", sd="down"),
                            native.capacitors("CC", name="cc", contacts="left"),
                            row("MP2", name="pmos2", sd="down"),
                            row("MN", name="nmos", sd="up"),
                            tap("vss", name="ground"),
                        ),
                    )
                # Each well with its own tap, either side of the capacitor.
                result = _place(
                    tech,
                    (
                        tap("vdd", name="power"),
                        row("MP", name="pmos", sd="down"),
                        native.capacitors("CC", name="cc", contacts="right"),
                        row("MP2", name="pmos2", sd="down"),
                        tap("vdd", name="power2"),
                        row("MN", name="nmos", sd="up"),
                        tap("vss", name="ground"),
                    ),
                )
                self.assertEqual(
                    len([s for s in result.shapes if s.layer == "nwell"]), 2
                )
                reaches = {(r.lower, r.upper) for r in result.reaches}
                self.assertIn(("pmos", "power"), reaches)
                self.assertIn(("power2", "pmos2"), reaches)

    def test_rows_that_cant_be_placed(self) -> None:
        tech = testing.tech("gf180mcuD")
        cc = native.capacitors("CC", name="cc", contacts="left")
        cases: tuple[tuple[tuple[native.Native, ...], str], ...] = (
            (
                (native.capacitors("C9", name="x", contacts="left"),),
                r"capacitors\('C9', name='x', contacts='left'\): C9 is no capacitor "
                "of the schematic",
            ),
            (
                (native.capacitors("R1", name="x", contacts="left"),),
                "R1 is no capacitor of the schematic",
            ),
            (
                (native.resistors("CC", name="x"),),
                "CC is no resistor of the schematic",
            ),
            (
                (cc, native.capacitors("CC", name="again", contacts="right")),
                "draws CC in two passive rows; a resistor or a capacitor is drawn once",
            ),
            ((cc, cc), "place_rows repeats row name 'cc'"),
        )
        for rows, message in cases:
            with self.subTest(message=message):
                with self.assertRaisesRegex(RowsError, message):
                    _place(tech, rows)
        # Tap rows alone, with no transistors and no passive row: a problem
        # of the rows as a whole, which the error lists.
        with self.assertRaises(DeclarationError) as raised:
            _place(tech, (tap("vss", name="ground"),))
        self.assertEqual([p.path for p in raised.exception.problems], [""])
        self.assertEqual(
            str(raised.exception),
            "place_rows(...): no row has transistors; list the schematic's "
            "MOSFETs in rows\n"
            "\n"
            "Rows:\n"
            '    tap("vss", name="ground"),  # rows[0]',
        )

    def test_a_tap_row_beside_a_capacitor_alone_ties_the_substrate(self) -> None:
        """A tap row on a ground port that no transistor has as its bulk,
        among passive rows alone, is a substrate tie, which spans them
        (decisions/rows.md, "Taps are rows.")."""
        for pdk in testing.PDKS:
            with self.subTest(pdk=pdk):
                tech = testing.tech(pdk)
                (rules,) = tech.rules.capacitors
                cc = native.capacitors("CC", name="cc", contacts="left")
                result = _place(tech, (cc, tap("vss", name="ground")))
                placed, ground = result.rows
                assert ground.rail is not None
                self.assertEqual(ground.rail.shape.net, "vss")
                # It draws nothing on the bottom plate's layer, so it keeps
                # the rules between their shapes, not the plate's space.
                self.assertIn(
                    placed.envelope.y0 - ground.envelope.y1, range(rules.space_nm)
                )
                for spans in (ground.active, ground.rail.shape.rect):
                    self.assertLessEqual(spans.x0, placed.envelope.x0)
                    self.assertGreaterEqual(spans.x1, placed.envelope.x1)
                # One on a net of no ground is refused, as among transistors.
                with self.assertRaisesRegex(
                    DeclarationError, "vdd is the bulk of no transistor in the rows"
                ):
                    _place(tech, (cc, tap("vdd", name="top")))

    def test_a_rows_refusals_stand_after_its_line(self) -> None:
        """A row of a capacitor records the line that wrote it, as a row
        of transistors does, and its refusals stand after that line: its
        declaration's, at its call, and the placement's."""
        tech = testing.tech("gf180mcuD")
        stray, line = native.capacitors("C9", name="x", contacts="left"), _line()
        self.assertEqual(stray.source, f"capacitor_rows_test.py:{line}")
        with self.assertRaises(RowsError) as raised:
            _place(tech, (stray,))
        self.assertEqual(
            str(raised.exception),
            f"capacitor_rows_test.py:{line}: capacitors('C9', name='x', "
            "contacts='left'): C9 is no capacitor of the schematic",
        )
        with self.assertRaises(RowsError) as raised:
            line = _line() + 1
            native.capacitors("C1 C2", name="cc", contacts="left")
        self.assertTrue(
            str(raised.exception).startswith(
                f"capacitor_rows_test.py:{line}: capacitors('C1 C2', name='cc', "
                "contacts='left'): it names 2 capacitors"
            ),
            str(raised.exception),
        )


if __name__ == "__main__":
    unittest.main()
