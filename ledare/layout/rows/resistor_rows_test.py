# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Resistor rows in native placement (`native.resistors`): drawn as matched
resistors are, centred on the axis, a mirrored one's halves mirror images,
their terminals holding a via's pad either way, and stacked among the rows
by the rules between their shapes and the drawing's clearance, the rows'
implants and wells ending where a resistor row stands."""

from __future__ import annotations

import inspect
import math
import unittest
from collections.abc import Sequence

from ledare import units
from ledare.circuit import circuit_pb2
from ledare.layout.geometry import Rect
from ledare.layout.rows import native, testing
from ledare.layout.rows.declarations import DeclarationError, RowsError, row, tap
from ledare.layout.tech import Tech
from ledare.pdk import pdk as pdk_lib
from ledare.schematic.schematic import Netlist, ground, inout, supply

_IMPLANTS = ("nplus", "pplus", "nwell")


def _block(
    pdk: pdk_lib.Pdk, multipliers: Sequence[int] = (1, 1, 1, 1)
) -> tuple[dict[str, circuit_pb2.Mosfet], dict[str, circuit_pb2.PdkResistor]]:
    """An inverter's MOSFETs, a second PMOS beside them, MP2, and four
    resistors 2 um long between its nets, R1 to R4, of ``multipliers``
    strips each."""
    core = pdk.device_class("core")
    least = core.min_length_nm
    netlist = Netlist()
    netlist.add("MP", core.pmos(w=2000, l=least), d="y", g="a", s="vdd", b="vdd")
    netlist.add("MN", core.nmos(w=1000, l=least), d="y", g="a", s="vss", b="vss")
    netlist.add("MP2", core.pmos(w=2000, l=least), d="y", g="a", s="vdd", b="vdd")
    nets = [("vdd", "xa"), ("vdd", "xb"), ("xa", "y"), ("xb", "y")]
    for k, ((a, b), m) in enumerate(zip(nets, multipliers, strict=True), start=1):
        unit = pdk.resistor_class("poly_high").resistor(l=units.um(2), multiplier=m)
        netlist.add(f"R{k}", unit, a=a, b=b, body="vss")
    block = netlist.build(
        "resistor_rows",
        [inout(n) for n in ("a", "y", "xa", "xb")] + [supply("vdd"), ground("vss")],
    )
    devices = block.module.netlist.devices
    mosfets = {d.name: d.mosfet for d in devices if d.WhichOneof("kind") == "mosfet"}
    resistors = {
        d.name: d.pdk_resistor
        for d in devices
        if d.WhichOneof("kind") == "pdk_resistor"
    }
    return mosfets, resistors


def _place(
    tech: Tech,
    rows: Sequence[native.Native],
    multipliers: Sequence[int] = (1, 1, 1, 1),
    gaps: Sequence[native.Gap] = (),
) -> native.NativeRows:
    mosfets, resistors = _block(tech.pdk, multipliers)
    return testing.place(tech, rows, mosfets, resistors=resistors, gaps=gaps)


def _line() -> int:
    """The line of the caller's call, where a row's declaration on it
    records its source."""
    frame = inspect.currentframe()
    assert frame is not None and frame.f_back is not None
    return frame.f_back.f_lineno


def _pad(tech: Tech) -> int:
    """The side of the square that a via's "m1" pad fits in either way."""
    via = tech.cut_between("m1", tech.conductors[tech.conductors.index("m1") + 1])
    return via.size_nm + 2 * tech.enclosure("m1", via.name).ends


def _clearance(tech: Tech) -> int:
    """The resistors' drawing's clearance: their markers' largest space, of
    `_block`'s class, "poly_high"."""
    cell = tech.pdk.resistor_class("poly_high").descriptor.cell
    (rules,) = [r for r in tech.rules.resistors if r.cell == cell]
    return max(tech.layer(m.layer).min_space_nm for m in rules.markers)


def _mirrored(rect: Rect) -> Rect:
    return Rect(-rect.x1, rect.y0, -rect.x0, rect.y1)


class RowStringTest(unittest.TestCase):
    def test_a_row_names_resistors_left_to_right(self) -> None:
        loads = native.resistors("R1 | R2", name="loads", tap="down")
        self.assertEqual((loads.left, loads.right), (("R1",), ("R2",)))
        self.assertEqual(loads.tap, "down")
        self.assertEqual(loads.images(), {"R1": "R2", "R2": "R1"})
        chain = native.resistors(
            "R0 R1 R2", name="chain", tap="down", flipped=("R1",)
        )
        self.assertEqual(
            (chain.left, chain.right, chain.tap, chain.flipped),
            (("R0", "R1", "R2"), None, "down", ("R1",)),
        )
        self.assertEqual(
            repr(chain),
            "resistors('R0 R1 R2', name='chain', tap='down', flipped=('R1',))",
        )
        up = native.resistors("R1 R2", name="up", tap="up")
        self.assertEqual(up.tap, "up")
        self.assertEqual(repr(up), "resistors('R1 R2', name='up', tap='up')")

    def test_a_row_that_isnt_one_is_refused(self) -> None:
        for names, flipped, message in (
            ("", (), "names no resistors"),
            ("R1 | R2 | R3", (), "2 axes"),
            ("R1 R3 | R2", (), "a mirrored row names as many on each side"),
            ("R1|R2", (), r'"\|", the axis, stands apart'),
            ("R1 R2 R1", (), "names R1 more than once"),
            ("R1 R2", ("R3",), "flips R3, which it doesn't name"),
            ("R1 R2", "R1", r"it names resistors, as flipped=\('R1',\)"),
        ):
            with self.subTest(names=names, flipped=flipped):
                with self.assertRaisesRegex(RowsError, message):
                    native.resistors(names, name="r", tap="down", flipped=flipped)
        with self.assertRaisesRegex(RowsError, "tap is 'left'"):
            native.resistors("R1", name="r", tap="left")  # type: ignore[arg-type]

    def test_a_row_turns_resistors_a_quarter(self) -> None:
        across = native.resistors(
            "R1 R2", name="across", tap="down", turned={"R1": 90, "R2": 270}
        )
        self.assertEqual(across.turned, (("R1", 90), ("R2", 270)))
        self.assertEqual(
            repr(across),
            "resistors('R1 R2', name='across', tap='down', turned={'R1': 90, 'R2': 270})",
        )

    def test_a_turn_that_isnt_one_is_refused(self) -> None:
        for names, flipped, turned, message in (
            ("R1 R2", (), {"R3": 90}, "turns R3, which it doesn't name"),
            (
                "R1 R2",
                (),
                {"R1": 45},
                "turns R1 45 degrees; a turn is counterclockwise",
            ),
            ("R1 R2", (), {"R1": 180}, "a resistor stands upside down by `flipped`"),
            ("R1 R2", ("R1",), {"R1": 90}, "turns R1 a quarter and flips it"),
            (
                "R1 | R2",
                (),
                {"R1": 90},
                "turns R1 a quarter, but not R2, its mirror image",
            ),
        ):
            with self.subTest(message=message):
                with self.assertRaisesRegex(RowsError, message):
                    native.resistors(
                        names, name="r", tap="down", flipped=flipped, turned=turned
                    )


class PlacementTest(unittest.TestCase):
    def test_a_mirrored_row_above_the_rows(self) -> None:
        for pdk in testing.PDKS:
            with self.subTest(pdk=pdk):
                tech = testing.tech(pdk)
                loads = native.resistors("R1 | R2", name="loads", tap="down")
                result = _place(
                    tech,
                    (
                        loads,
                        tap("vdd", name="power"),
                        row("MP", name="pmos", sd="down"),
                        row("MN", name="nmos", sd="up"),
                        tap("vss", name="ground"),
                    ),
                )
                placed = result.row(loads)
                self.assertEqual(result.strips, {"R1": 1, "R2": 1})
                self.assertEqual(result.fingers, {"MP": 1, "MN": 1})
                # Its terminals, by device and terminal, left to right, each
                # holding a via's pad either way, and its tap's rail.
                names = [c.name for c in placed.contacts]
                self.assertEqual(
                    sorted(names),
                    sorted(f"loads.R{k}.{t}" for k in (1, 2) for t in "ab"),
                )
                for c in placed.contacts:
                    self.assertEqual(
                        (c.kind, c.up, c.shape.layer), ("terminal", None, "m1")
                    )
                    self.assertGreaterEqual(
                        min(c.shape.rect.width, c.shape.rect.height), _pad(tech)
                    )
                    self.assertEqual(result.pins[c.name], c.shape)
                    self.assertTrue(
                        any(
                            s.layer == "m1"
                            and s.net == c.shape.net
                            and s.rect.contains(c.shape.rect)
                            for s in result.shapes
                        )
                    )
                a1, a2 = placed.terminal("R1", "a"), placed.terminal("R2", "a")
                assert a1 is not None and a2 is not None
                self.assertEqual(a1.shape.net, "vdd")
                self.assertEqual(_mirrored(a1.shape.rect), a2.shape.rect)
                self.assertIsNone(placed.terminal("R3", "a"))
                assert placed.rail is not None
                self.assertEqual(placed.rail.shape.net, "vss")
                self.assertEqual(placed.rail.name, "loads.rail")
                # The strips are centred on the axis.
                strips = {
                    s.rect
                    for s, r in result.owners.items()
                    if r == "loads" and s.layer == tech.rules.resistors[0].body
                }
                self.assertEqual(len(strips), 2)
                self.assertEqual({_mirrored(r) for r in strips}, strips)
                # What moves with it, and its bound, of its own layers.
                for c in (*placed.contacts, placed.rail):
                    self.assertEqual(result.anchors[c.name], "loads")
                    self.assertEqual(result.anchors[f"native.{c.name}"], "loads")
                self.assertEqual(result.objects["row.loads"], placed.active)
                self.assertFalse(
                    set(result.object_layers["row.loads"])
                    & {*_IMPLANTS, "rpm", "hres", "res_mk", "sab", "npc", "polyres"}
                )
                self.assertIn("m1", result.object_layers["row.loads"])
                self.assertTrue(placed.envelope.contains(placed.active))
                # Every other shape, the rows' implants and wells among
                # them, keeps the drawing's clearance from it.
                ours = {s for s, r in result.owners.items() if r == "loads"}
                for s in result.shapes:
                    if s not in ours:
                        self.assertGreaterEqual(
                            placed.envelope.y0 - s.rect.y1, _clearance(tech), s
                        )

    def test_a_row_between_rows_ends_their_implants_and_wells(self) -> None:
        for pdk in testing.PDKS:
            with self.subTest(pdk=pdk):
                tech = testing.tech(pdk)
                middle = native.resistors("R1 R2", name="middle", tap="down")
                result = _place(
                    tech,
                    (
                        tap("vdd", name="power"),
                        row("MP", name="pmos", sd="down"),
                        middle,
                        row("MN", name="nmos", sd="up"),
                        tap("vss", name="ground"),
                    ),
                    gaps=(0, 0, 1000, 0),
                )
                placed = result.row(middle)
                self.assertGreaterEqual(
                    placed.envelope.y0 - result.rows[3].envelope.y1, 1000
                )
                ours = {s for s, r in result.owners.items() if r == "middle"}
                implants = [
                    s for s in result.shapes if s.layer in _IMPLANTS and s not in ours
                ]
                self.assertTrue(implants)
                for s in implants:
                    apart = max(
                        s.rect.y0 - placed.envelope.y1, placed.envelope.y0 - s.rect.y1
                    )
                    self.assertGreaterEqual(apart, _clearance(tech), s)
                wells = [s for s in result.shapes if s.layer == "nwell"]
                self.assertEqual(len(wells), 1)
                self.assertTrue(wells[0].rect.contains(result.rows[1].active))

    def test_a_row_of_resistors_ends_a_well(self) -> None:
        # Outside wells, as it is drawn, a row of resistors ends a run of
        # rows in a well: a well tap beyond it doesn't reach a PMOS row,
        # and a PMOS row either side of it needs a tap in its own well.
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
                            native.resistors("R1 R2", name="middle", tap="down"),
                            row("MP", name="pmos", sd="down"),
                            row("MN", name="nmos", sd="up"),
                            tap("vss", name="ground"),
                        ),
                    )
                # Each well with its own tap, either side of the resistors.
                rows: tuple[native.Native, ...] = (
                    tap("vdd", name="power"),
                    row("MP", name="pmos", sd="down"),
                    native.resistors("R1 R2", name="middle", tap="down"),
                    row("MP2", name="pmos2", sd="down"),
                    tap("vdd", name="power2"),
                    row("MN", name="nmos", sd="up"),
                    tap("vss", name="ground"),
                )
                result = _place(tech, rows)
                self.assertEqual(
                    len([s for s in result.shapes if s.layer == "nwell"]), 2
                )
                reaches = {(r.lower, r.upper) for r in result.reaches}
                self.assertIn(("pmos", "power"), reaches)
                self.assertIn(("power2", "pmos2"), reaches)
                # A tap beyond the resistors doesn't reach the second PMOS
                # row: with its own tap out of the latch-up distance, it
                # can't be placed, though the first well's tap is nearer.
                limit = tech.tap_distance("core", lambda _: math.inf)
                with self.assertRaisesRegex(
                    RowsError, r'Add a `tap\("vdd"\)` row nearer'
                ):
                    _place(tech, rows, gaps=(0, 0, 0, limit + 1000, 0, 0))

    def test_an_error_numbers_and_lists_the_rows_as_place_rows_takes_them(
        self,
    ) -> None:
        # The tap below the resistors is rows[4], the fifth row that
        # place_rows takes, though the fourth of the transistors' and taps',
        # and the listing has the resistors' row too.
        tech = testing.tech("gf180mcuD")
        rows: tuple[native.Native, ...] = (
            row("MN", name="nmos", sd="up"),
            tap("vss", name="ground"),
            row("MP", name="pmos", sd="down"),
            native.resistors("R1 R2", name="middle", tap="down"),
            tap("vdd", name="power"),
        )
        with self.assertRaises(DeclarationError) as raised:
            _place(tech, rows)
        self.assertEqual([p.path for p in raised.exception.problems], ["rows[4]"])
        problem, listing = str(raised.exception).split("\n\n", 1)
        self.assertIn('tap("vdd", name="power"): vdd is the bulk', problem)
        self.assertEqual(
            listing,
            "Rows:\n"
            '    row("MN", sd="up", name="nmos"),  # rows[0]\n'
            '    tap("vss", name="ground"),  # rows[1]\n'
            '    row("MP", sd="down", name="pmos"),  # rows[2]\n'
            "    resistors('R1 R2', name='middle', tap='down'),  # rows[3]\n"
            '    tap("vdd", name="power"),  # rows[4]',
        )

    def test_resistors_alone(self) -> None:
        # A chain needs no transistors: no tap rows, implants or wells but
        # its drawing's own, and no latch-up distances.
        for pdk in testing.PDKS:
            with self.subTest(pdk=pdk):
                tech = testing.tech(pdk)
                chain = native.resistors(
                    "R1 R2 R3 R4", name="chain", tap="down", flipped=("R2", "R4")
                )
                result = _place(tech, (chain,))
                self.assertEqual(result.reaches, ())
                self.assertEqual(result.fingers, {})
                self.assertEqual(set(result.owners), set(result.shapes))
                placed = result.row(chain)
                # R1 upright, its a at the top; R2 turned over.
                r1a, r1b = placed.terminal("R1", "a"), placed.terminal("R1", "b")
                r2a, r2b = placed.terminal("R2", "a"), placed.terminal("R2", "b")
                assert r1a and r1b and r2a and r2b
                self.assertGreater(r1a.shape.rect.cy, r1b.shape.rect.cy)
                self.assertLess(r2a.shape.rect.cy, r2b.shape.rect.cy)
                self.assertEqual(r1b.shape.rect.cy, r2a.shape.rect.cy)

    def test_tap_up_places_tap_above_and_keeps_terminals(self) -> None:
        for pdk in testing.PDKS:
            with self.subTest(pdk=pdk):
                tech = testing.tech(pdk)
                up = native.resistors(
                    "R1 | R2", name="loads", tap="up", flipped=("R1", "R2")
                )
                result = _place(tech, (up,))
                placed = result.row(up)
                assert placed.rail is not None
                r1a, r1b = placed.terminal("R1", "a"), placed.terminal("R1", "b")
                assert r1a and r1b
                # Flipped puts b above a, and tap='up' puts the tap rail above both.
                self.assertLess(r1a.shape.rect.cy, r1b.shape.rect.cy)
                self.assertGreater(placed.rail.shape.rect.y0, r1b.shape.rect.y1)

    def test_resistors_turned_a_quarter_lie_across(self) -> None:
        """A resistor turned a quarter lies across, its strips along x and
        its ends at its left and its right: turned 90, terminal a at its
        left, as its top turns counterclockwise; turned 270, at its right.
        The row is as high as a unit is wide, and its units stand a unit's
        length apart and the strips' space."""
        for pdk in testing.PDKS:
            with self.subTest(pdk=pdk):
                tech = testing.tech(pdk)
                upright = _place(
                    tech, (native.resistors("R1 R2", name="up", tap="down"),)
                )
                across = native.resistors(
                    "R1 R2", name="across", tap="down", turned={"R1": 90, "R2": 270}
                )
                result = _place(tech, (across,))
                placed = result.row(across)
                body = tech.rules.resistors[0].body
                strips = [
                    s.rect
                    for s, r in result.owners.items()
                    if r == "across" and s.layer == body
                ]
                self.assertEqual(len(strips), 2)
                for strip in strips:
                    self.assertGreater(strip.width, strip.height)
                r1a, r1b = placed.terminal("R1", "a"), placed.terminal("R1", "b")
                r2a, r2b = placed.terminal("R2", "a"), placed.terminal("R2", "b")
                assert r1a and r1b and r2a and r2b
                self.assertLess(r1a.shape.rect.cx, r1b.shape.rect.cx)
                self.assertGreater(r2a.shape.rect.cx, r2b.shape.rect.cx)
                self.assertEqual(r1a.shape.rect.cy, r1b.shape.rect.cy)
                for c in placed.contacts:
                    self.assertGreaterEqual(
                        min(c.shape.rect.width, c.shape.rect.height), _pad(tech)
                    )
                # Across, the row is lower than upright and wider.
                (up,) = upright.rows
                self.assertLess(placed.envelope.height, up.envelope.height)
                self.assertGreater(placed.envelope.width, up.envelope.width)
                self.assertEqual(set(result.owners), set(result.shapes))

    def test_a_mirrored_pair_turned_a_quarter(self) -> None:
        """A mirrored row's pair turned a quarter the other way round each
        are mirror images, their strips and their terminals."""
        for pdk in testing.PDKS:
            with self.subTest(pdk=pdk):
                tech = testing.tech(pdk)
                loads = native.resistors(
                    "R1 | R2", name="loads", tap="down", turned={"R1": 90, "R2": 270}
                )
                result = _place(tech, (loads,))
                placed = result.row(loads)
                for t in "ab":
                    one, two = placed.terminal("R1", t), placed.terminal("R2", t)
                    assert one is not None and two is not None
                    self.assertEqual(_mirrored(one.shape.rect), two.shape.rect)
                body = tech.rules.resistors[0].body
                strips = {
                    s.rect
                    for s, r in result.owners.items()
                    if r == "loads" and s.layer == body
                }
                self.assertEqual({_mirrored(r) for r in strips}, strips)

    def test_strips_are_drawn_per_multiplier(self) -> None:
        tech = testing.tech("gf180mcuD")
        loads = native.resistors("R1 | R2", name="loads", tap="down")
        result = _place(tech, (loads,), multipliers=(2, 2, 1, 1))
        self.assertEqual(result.strips, {"R1": 2, "R2": 2})
        body = tech.rules.resistors[0].body
        self.assertEqual(len([s for s in result.shapes if s.layer == body]), 4)

    def test_rows_that_cant_be_placed(self) -> None:
        tech = testing.tech("gf180mcuD")
        loads = native.resistors("R1 | R2", name="loads", tap="down")
        cases: tuple[tuple[tuple[native.Native, ...], tuple[int, ...], str], ...] = (
            (
                (native.resistors("R1 R9", name="x", tap="down"),),
                (1, 1, 1, 1),
                "R9 is no resistor of the schematic",
            ),
            (
                (loads,),
                (2, 1, 1, 1),
                "R1 and R2 are mirror images, but R1 has 2 strips and R2 1",
            ),
            (
                (loads, native.resistors("R2 R3", name="more", tap="down")),
                (1, 1, 1, 1),
                "draws R2 in two passive rows",
            ),
        )
        for rows, multipliers, message in cases:
            with self.subTest(message=message):
                with self.assertRaisesRegex(RowsError, message):
                    _place(tech, rows, multipliers)
        # A tap row beside resistors alone is a substrate tie on a ground
        # port of the module alone, and the module here has none; tap rows
        # alone are no rows to tie (decisions/rows.md, "Taps are rows.").
        with self.assertRaisesRegex(
            DeclarationError, "vss is the bulk of no transistor in the rows"
        ):
            _place(tech, (loads, tap("vss", name="ground")))
        with self.assertRaisesRegex(DeclarationError, "no row has transistors"):
            _place(tech, (tap("vss", name="ground"),))

    def test_a_rows_refusals_stand_after_its_line(self) -> None:
        """A row of resistors records the line that wrote it, as a row of
        transistors does, and its refusals stand after that line: its
        declaration's, at its call, and the placement's, a row of resistors
        of two sizes."""
        tech = testing.tech("gf180mcuD")
        chain, line = native.resistors("R1 R2", name="chain", tap="down"), _line()
        self.assertEqual(chain.source, f"resistor_rows_test.py:{line}")
        mosfets, resistors = _block(tech.pdk)
        longer = circuit_pb2.PdkResistor()
        longer.CopyFrom(resistors["R2"])
        longer.length_nm *= 2
        with self.assertRaises(RowsError) as raised:
            testing.place(
                tech, (chain,), mosfets, resistors={**resistors, "R2": longer}
            )
        self.assertEqual(
            str(raised.exception),
            f"resistor_rows_test.py:{line}: resistors('R1 R2', name='chain', tap='down'): R2 "
            "and R1 differ in size; resistors in a row must be of one size",
        )
        with self.assertRaises(RowsError) as raised:
            line = _line() + 1
            native.resistors("R1 | R2 R3", name="x", tap="down")
        self.assertTrue(
            str(raised.exception).startswith(
                f"resistor_rows_test.py:{line}: resistors('R1 | R2 R3', name='x', tap='down'): "
                "it names 1 left of the axis and 2 right of it"
            ),
            str(raised.exception),
        )
        with self.assertRaises(RowsError) as raised:
            line = _line() + 1
            native.resistors("R1 R2", name="x", tap="down", flipped="R1")
        self.assertEqual(
            str(raised.exception),
            f"resistor_rows_test.py:{line}: resistors('R1 R2', name='x', tap='down'): flipped "
            "is 'R1'; it names resistors, as flipped=('R1',)",
        )


if __name__ == "__main__":
    unittest.main()
