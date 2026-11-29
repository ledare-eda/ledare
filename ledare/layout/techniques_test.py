"""Tests what stays of techniques.py, `drawn_gates`, which
//ledare/tests/script_layout_test:subcells_test reads its gates with, and
the rows' techniques as placed (`rows/testing`): butted taps, shields and
guard rings.

The rows' checks of the drawn cell, which `finish` runs, are tested in
Rust: their seeded cases in //ledare/layout/finish:techniques_rust_test and
statements_rust_test, and on placed rows in
//ledare/layout/draw:check_placed_rows_test and draw_techniques_test, with
the `Layout.finish` dummy tests, `DummySwitchesTest` and `MarksTest`."""

from __future__ import annotations

import dataclasses
import functools
import re
import unittest
from typing import Any, cast

from ledare.circuit import circuit_pb2
from ledare.layout import statements, techniques
from ledare.layout.cell import Shape
from ledare.layout.errors import LayoutError
from ledare.layout.geometry import Rect
from ledare.layout.rows import testing
from ledare.layout.rows.declarations import Transistors, ring, row, tap
from ledare.layout.rows.native import NativeRows
from ledare.layout.rows.taps.tap_distance_testing import fixture_pdk
from ledare.layout.tech import Tech
from ledare.pdk.pdk import Pdk
from ledare.schematic.intents import ParasiticSymmetry, Symmetric
from ledare.schematic.schematic import Block, Netlist, ground, inout, supply


@functools.cache
def _tech(name: str) -> Tech:
    """The rules of PDK `name` as `_quad` draws on them: at `fixture_pdk`'s
    tap distance, as the quad with a dummy at each end is beyond sky130A's
    6 um, its pair's upper row 6.29 um from the substrate's tap below the
    tail, and the dummies are the subject here, not the tap distance
    (decisions/rows.md, "A fixture of Ledare's whose subject isn't the tap
    distance ...")."""
    return Tech(fixture_pdk(name))


def _quad(tech: Tech, count: int) -> NativeRows:
    """`testing.QUAD` placed with `count` dummies at each end of each of
    its rows of transistors: the loads' row ends on their drains, o1 and
    o2 (each load's source, vdd, is at the axis), the pair's rows on t and
    the tail's on vss, its bulk."""
    picture, devices = testing.pictures(tech.pdk)["quad"]
    return testing.placed(tech, picture, devices, dummies=count)


def _butted_block(pdk: Pdk) -> Block:
    """NMOS devices of two fingers 1 um wide: MS, from y to vss, its
    sources on its body, and MD, from vss to z with its source on s, which
    no tap may butt; and a mirrored pair, MA and MB, of one finger each,
    their sources on vss."""
    core = pdk.device_class("core")
    netlist = Netlist()
    two = core.nmos(w=2000, l=core.min_length_nm, fingers=2)
    one = core.nmos(w=1000, l=core.min_length_nm)
    netlist.add("MS", two, d="y", g="g", s="vss", b="vss")
    netlist.add("MD", two, d="z", g="h", s="s", b="vss")
    netlist.add("MA", one, d="a", g="ga", s="vss", b="vss")
    netlist.add("MB", one, d="b", g="gb", s="vss", b="vss")
    netlist.add_intents(Symmetric(("MA", "MB")), ParasiticSymmetry())
    nets = ("y", "g", "z", "h", "s", "a", "ga", "b", "gb")
    return netlist.build("butted", [*(inout(n) for n in nets), ground("vss")])


def _butted_devices(pdk: Pdk) -> dict[str, circuit_pb2.Mosfet]:
    return {
        d.name: d.mosfet
        for d in _butted_block(pdk).module.netlist.devices
        if d.WhichOneof("kind") == "mosfet"
    }


class ButtedTest(unittest.TestCase):
    """A butted row's outer ends, its sources on its bulk, butt taps of the
    other implant, turned up or down and mirrored; and a row that doesn't
    state it draws none, as before. The check that finds a stated end left
    unbutted, on these rows, is check_placed_rows_test's."""

    @staticmethod
    def _placed(pdk: str, butted: bool, up: bool = True) -> NativeRows:
        tech = testing.tech(pdk)
        rows = (
            tap("vss", name="top"),
            row("MS", name="single", sd="up" if up else "down", butted=butted),
            tap("vss", name="middle"),
            row("MA | MB", name="pair", sd="down" if up else "up", butted=butted),
            tap("vss", name="bottom"),
        )
        devices = _butted_devices(tech.pdk)
        return testing.place(tech, rows, devices)

    def test_each_outer_end_is_butted_on_the_bulk(self) -> None:
        for name in testing.PDKS:
            for up in (True, False):
                with self.subTest(name, up=up):
                    placed = self._placed(name, True, up)
                    taps = [
                        s
                        for s in placed.shapes
                        if s.layer == "tap"
                        and s.rect.height < 2000
                        and not any(
                            r.rail is not None and r.active.contains(s.rect)
                            for r in placed.rows
                        )
                    ]
                    # Two butted taps a row, at its outer ends, on vss, each
                    # as tall as the row's diffusion and abutting it.
                    self.assertEqual(len(taps), 4)
                    self.assertEqual({t.net for t in taps}, {"vss"})
                    for r in placed.rows:
                        if isinstance(r.declaration, Transistors):
                            mine = [t.rect for t in taps if r.active.y0 == t.rect.y0]
                            self.assertEqual(len(mine), 2)
                            self.assertEqual(
                                sorted((m.x1, m.x0) for m in mine)[0][0], r.active.x0
                            )
                            self.assertEqual(max(m.x0 for m in mine), r.active.x1)
                            for m in mine:
                                self.assertEqual(
                                    (m.y0, m.y1), (r.active.y0, r.active.y1)
                                )
                    # The mirrored row's taps are mirror images.
                    pair = placed.rows[3]
                    xs = sorted(
                        (t.rect.x0, t.rect.x1)
                        for t in taps
                        if t.rect.y0 == pair.active.y0
                    )
                    self.assertEqual(xs[0], (-xs[1][1], -xs[1][0]))

    def test_the_default_draws_no_butted_tap(self) -> None:
        """butted=False draws what rows drew before it, no tap but the tap
        rows'; and the same rows stated butted draw more."""
        for name in testing.PDKS:
            with self.subTest(name):
                plain = self._placed(name, False)
                rails = [r.active for r in plain.rows if r.rail is not None]
                for s in plain.shapes:
                    if s.layer == "tap":
                        self.assertTrue(any(a.contains(s.rect) for a in rails), s)
                self.assertNotEqual(plain.shapes, self._placed(name, True).shapes)

    def test_a_source_off_its_body_is_refused(self) -> None:
        """MD's end regions are on s and z, not its bulk vss: refused."""
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                devices = _butted_devices(tech.pdk)
                with self.assertRaisesRegex(
                    Exception, "a butted tap butts a source on its body's net, vss, at"
                ):
                    testing.place(
                        tech,
                        (
                            row("MD", name="off", sd="up", butted=True),
                            tap("vss", name="ground"),
                        ),
                        devices,
                    )

    def test_a_neighbour_of_its_implant_is_refused(self) -> None:
        tech = testing.tech("gf180mcuD")
        devices = _butted_devices(tech.pdk)
        with self.assertRaisesRegex(Exception, "a butted row's neighbours are rows"):
            testing.place(
                tech,
                (
                    row("MS", name="a", sd="up", butted=True),
                    row("MA | MB", name="b", sd="down"),
                    tap("vss", name="ground"),
                ),
                devices,
            )

    def test_two_butted_rows_side_by_side_are_refused(self) -> None:
        """An NMOS and a PMOS row, of implants of their own, each butted:
        each one's taps' implant would meet the other's beside them."""
        tech = testing.tech("sky130A")
        core = tech.pdk.device_class("core")
        netlist = Netlist()
        netlist.add(
            "MP",
            core.pmos(w=1000, l=core.min_length_nm),
            d="y",
            g="a",
            s="vdd",
            b="vdd",
        )
        netlist.add(
            "MN",
            core.nmos(w=1000, l=core.min_length_nm),
            d="y",
            g="a",
            s="vss",
            b="vss",
        )
        block = netlist.build(
            "pair", [inout("a"), inout("y"), supply("vdd"), ground("vss")]
        )
        devices = {d.name: d.mosfet for d in block.module.netlist.devices}
        rows = (
            tap("vdd", name="vdd"),
            row("MP", name="pmos", sd="up", butted=True),
            row("MN", name="nmos", sd="down", butted=True),
            tap("vss", name="vss"),
        )
        with self.assertRaisesRegex(Exception, "and so is rows"):
            testing.place(tech, rows, devices)
        testing.place(
            tech,
            (*rows[:2], dataclasses.replace(rows[2], butted=False), rows[3]),
            devices,
        )


def _on_rail(*extra: Shape) -> list[Shape]:
    """a's m3 column on sky130A, 0.3 um wide and 3 um tall, with vss's m3
    0.3 um from it on each side, landed on vss's tap rail through m2, via1
    and via2, and ``extra`` (statements_tests.rs's `on_rail`)."""
    w = 300
    shapes = [
        Shape("m3", Rect(0, 0, w, 3000), "a"),
        Shape("tap", Rect(-3000, -2000, 3000, -1800), "vss"),
        Shape("m1", Rect(-3000, -2000, 3000, -1800), "vss"),
    ]
    for x in (-300 - w, w + 300):
        shapes += [
            Shape("m3", Rect(x, -100, x + w, 3100), "vss"),
            Shape("m2", Rect(x, -2000, x + w, 3000), "vss"),
            Shape("via1", Rect(x + 10, -1990, x + 160, -1840), "vss"),
            Shape("via2", Rect(x + 10, 2800, x + 210, 3000), "vss"),
        ]
    return [*shapes, *extra]


class ShieldsTest(unittest.TestCase):
    """The shields' check of another net's column between a shielded column
    and its shield: worded as for any net, and refused where the net's name
    holds a space, which the check's words can't tell apart, where it
    raised a bare ValueError before; its answers are those that
    statements_tests.rs holds the crate `statements` to."""

    def test_a_column_between_named_with_a_space_is_refused(self) -> None:
        tech = testing.tech("sky130A")
        stated = [statements.Shielded("a", "vss")]
        column = 'shield("a", by="vss"): a\'s m3 column at x = 0.15 um'
        between = Rect(350, 1000, 550, 2500)
        for net, said in (
            ("bc", "bc"),
            ("", "no net"),
            # A tab isn't the space that the words were split by.
            ("b\tc", "b\tc"),
        ):
            with self.subTest(net=net):
                self.assertEqual(
                    statements.unshielded_columns(
                        tech, _on_rail(Shape("m4", between, net)), [], stated
                    ),
                    [
                        f"{column} has {said}'s m4 column between it and vss's m3 "
                        "on its right, from y = 1 to 2.5 um"
                    ],
                )
        for net in ("b c", " "):
            with self.subTest(net=net):
                with self.assertRaises(LayoutError) as raised:
                    statements.unshielded_columns(
                        tech, _on_rail(Shape("m4", between, net)), [], stated
                    )
                self.assertEqual(
                    str(raised.exception),
                    f"{column} has {net!r}'s 'm4' column between it and vss's m3 on "
                    "its right, from y = 1 to 2.5 um: a name with a space, which "
                    "the shields' check doesn't take",
                )
        # Of a name with a space on each side, the left's, which the check
        # reads first.
        left = Shape("m4", Rect(-250, 0, -50, 3000), "x y")
        with self.assertRaisesRegex(
            LayoutError,
            "^"
            + re.escape(
                f"{column} has 'x y''s 'm4' column between it and vss's m3 on its "
                "left, from y = 0 to 3 um: a name"
            ),
        ):
            statements.unshielded_columns(
                tech, _on_rail(left, Shape("m4", between, "b c")), [], stated
            )


def _ringed_devices(pdk: Pdk) -> dict[str, circuit_pb2.Mosfet]:
    """An NMOS, MN, from y to vss, and a PMOS, MP, from y to vdd, each of
    two fingers 1 um wide, gated by a."""
    core = pdk.device_class("core")
    netlist = Netlist()
    netlist.add(
        "MN",
        core.nmos(w=2000, l=core.min_length_nm, fingers=2),
        d="y",
        g="a",
        s="vss",
        b="vss",
    )
    netlist.add(
        "MP",
        core.pmos(w=2000, l=core.min_length_nm, fingers=2),
        d="y",
        g="a",
        s="vdd",
        b="vdd",
    )
    block = netlist.build(
        "ringed", [inout("y"), inout("a"), supply("vdd"), ground("vss")]
    )
    return {
        d.name: d.mosfet
        for d in block.module.netlist.devices
        if d.WhichOneof("kind") == "mosfet"
    }


class RingsTest(unittest.TestCase):
    """A guard ring's tap is closed around the rows that it surrounds, of
    their region's type: a ring of the substrate's p+ taps around an NMOS
    row and one of a well's n+ taps around a PMOS row, turned up or down,
    on both PDKs. Rows that state no ring draw none. The check that finds a
    ring opened, its metal broken or of the wrong type, on these rows, is
    check_placed_rows_test's."""

    @staticmethod
    def _placed(pdk: str, up: bool = True) -> NativeRows:
        tech = testing.tech(pdk)
        rows = (
            *ring(
                tap("vdd", name="top"),
                row("MP", name="p", sd="up" if up else "down"),
                tap("vdd", name="well"),
                name="pring",
            ),
            *ring(
                tap("vss", name="substrate"),
                row("MN", name="n", sd="down" if up else "up"),
                tap("vss", name="bottom"),
                name="nring",
            ),
        )
        return testing.place(tech, rows, _ringed_devices(tech.pdk))

    def test_each_ring_is_closed_around_its_rows(self) -> None:
        for name in testing.PDKS:
            for up in (True, False):
                with self.subTest(name, up=up):
                    placed = self._placed(name, up)
                    self.assertEqual(
                        [(r.name, r.net, r.kind, r.taps, r.rows) for r in placed.rings],
                        [
                            ("pring", "vdd", "ntap", ("top", "well"), ("p",)),
                            ("nring", "vss", "ptap", ("substrate", "bottom"), ("n",)),
                        ],
                    )
                    for ring_placed in placed.rings:
                        by_name = {r.declaration.name: r for r in placed.rows}
                        left, right = ring_placed.columns
                        for name_ in ring_placed.rows:
                            active = by_name[name_].active
                            self.assertLess(left.x1, active.x0)
                            self.assertLess(active.x1, right.x0)
                        top, bottom = (by_name[n].active for n in ring_placed.taps)
                        self.assertEqual((left.y0, left.y1), (bottom.y0, top.y1))
                        self.assertEqual((top.x0, top.x1), (bottom.x0, bottom.x1))
                        self.assertLessEqual(top.x0, left.x0)
                        self.assertLessEqual(right.x1, top.x1)

    def test_rows_without_a_ring_draw_none(self) -> None:
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                rows = (
                    tap("vss", name="substrate"),
                    row("MN", name="n", sd="down"),
                    tap("vss", name="bottom"),
                )
                placed = testing.place(tech, rows, _ringed_devices(tech.pdk))
                self.assertEqual(placed.rings, ())
                self.assertEqual(len([s for s in placed.shapes if s.layer == "tap"]), 2)


class DrawnGatesTest(unittest.TestCase):
    """`drawn_gates` takes a statement of exactly `SameMetal`, gives back
    the very `Rect`s of its drawings' shapes, and takes a member's name as
    any str, read as text where a drawing is read (the crate `techniques`'
    `matched_gates`)."""

    def setUp(self) -> None:
        tech = _tech("sky130A")
        self.devices = testing.pictures(tech.pdk)["quad"][1]
        self.shapes = list(_quad(tech, 0).shapes)
        self.none = statements.SameMetal(("M1", "M2"), "none")

    def test_a_statement_that_isnt_a_same_metal_is_refused(self) -> None:
        with self.assertRaisesRegex(
            TypeError, "statement must be a SameMetal, not Unprintable"
        ):
            techniques.drawn_gates(
                [self.shapes], cast(Any, Unprintable()), self.devices
            )

    def test_the_very_rects_given_are_given_back(self) -> None:
        found = techniques.drawn_gates([self.shapes], self.none, self.devices)
        rects = {id(s.rect) for s in self.shapes}
        self.assertTrue(found["M1"])
        self.assertTrue(all(id(r) in rects for gates in found.values() for r in gates))

    def test_a_name_compared_alone_is_any_str(self) -> None:
        """A member's name, valid Unicode or not, is given back where no
        drawing is read, and a device's name read as text where one is."""
        odd = "M\ud800"
        self.assertEqual(
            techniques.drawn_gates(
                [], statements.SameMetal((odd,), "none"), self.devices
            ),
            {odd: []},
        )
        stated = statements.SameMetal((odd,), "none")
        devices = {odd: circuit_pb2.Mosfet()}
        self.assertEqual(techniques.drawn_gates([], stated, devices), {odd: []})
        plain = statements.SameMetal(("M1",), "none")
        devices = {"M1": circuit_pb2.Mosfet(), odd: circuit_pb2.Mosfet()}
        with self.assertRaises(UnicodeEncodeError):
            techniques.drawn_gates([[]], plain, devices)


class Unprintable:
    """A value whose repr raises, as a refusal must not call it."""

    def __repr__(self) -> str:
        raise RuntimeError("no repr")


if __name__ == "__main__":
    unittest.main()
