"""Tests the checks of native rows' techniques from the drawn cell
(`techniques`): the dummies at the rows' ends, on rows placed with them
and without, against their declarations and against others that state
other dummies, and on shapes changed to break it; that `Layout.finish`
runs that check; what a shield's check reads as a column; and that a
schematic's dummy switches stand beside their switches, in rows that put
them there and in rows that don't, on shapes changed to break it, and
that `Layout.finish` runs that check.

Where a test places rows itself, they are stick diagrams of rows alone
(testdata/techniques_*.stk, or a picture of rows written as one,
`case_drawing.picture`), placed as the drawing step places them
(`case_drawing.rows`)."""

from __future__ import annotations

import dataclasses
import functools
import re
import sys
import threading
import unittest
from collections.abc import Callable
from typing import Any, cast
from unittest import mock

from ledare.circuit import circuit_pb2
from ledare.layout import fingers, statements, switch_case, techniques
from ledare.layout.cell import Cell, Shape
from ledare.layout.devices import mos
from ledare.layout.geometry import Rect
from ledare.layout.layout import (
    Layout,
    LayoutError,
    NativeRows,
    resistors,
    ring,
    row,
    tap,
)
from ledare.layout.rows import testing
from ledare.layout.rows.declarations import CellRow, Taps, Transistors
from ledare.layout.rows.native import NativeRing, NativeRow
from ledare.layout.rows.taps.tap_distance_testing import fixture_pdk
from ledare.layout.stick.cases import case_drawing, fixture_goldens
from ledare.layout.stick.cases.cases_pb2 import CaseParameters
from ledare.layout.tech import Tech
from ledare.pdk import pdk as pdk_lib
from ledare.pdk.pdk import Pdk
from ledare.schematic.intents import ParasiticSymmetry, Symmetric
from ledare.schematic.parts import Part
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


def _cells(native: NativeRows) -> list[CellRow]:
    """The declarations of `native`'s rows of transistors and taps, from
    the top down, as `Layout.finish` checks them."""
    return [
        r.declaration
        for r in native.rows
        if isinstance(r.declaration, (Transistors, Taps))
    ]


def _marked_block(pdk: Pdk) -> Block:
    """NMOS devices for two rows with marks: P1, 500 nm wide, and P2, 1 um,
    sharing n; and a mirrored row's halves, M1, 500 nm, beside M2, 1 um,
    sharing n1, and M3, 1 um, beside M2 on t1, which a "/" keeps apart, M3
    on q at the axis, and their images M6, M5 and M4."""
    core = pdk.device_class("core")
    netlist = Netlist()

    def nmos(name: str, width: int, d: str, g: str, s: str) -> None:
        netlist.add(
            name, core.nmos(w=width, l=core.min_length_nm), d=d, g=g, s=s, b="vss"
        )

    nmos("P1", 500, "a", "ga", "n")
    nmos("P2", 1000, "n", "gb", "c")
    for (first, second), (left, right) in zip(
        (("M1", "M6"), ("M2", "M5"), ("M3", "M4")),
        (
            (("p", "g1", "n1"), ("r", "h1", "n2")),
            (("n1", "g2", "t1"), ("n2", "h2", "t2")),
            (("t1", "g3", "q"), ("t2", "h3", "q")),
        ),
        strict=True,
    ):
        nmos(first, 500 if first == "M1" else 1000, *left)
        nmos(second, 500 if second == "M6" else 1000, *right)
        netlist.add_intents(Symmetric((first, second)))
    netlist.add_intents(ParasiticSymmetry())
    nets = ("a", "ga", "n", "gb", "c", "p", "r", "n1", "n2", "t1", "t2", "q")
    nets += ("g1", "h1", "g2", "h2", "g3", "h3")
    return netlist.build("marked", [*(inout(n) for n in nets), ground("vss")])


class DummiesTest(unittest.TestCase):
    """Each row has the dummies that its declaration states at its ends."""

    def test_rows_have_their_declarations_dummies(self) -> None:
        for name in testing.PDKS:
            tech = _tech(name)
            devices = testing.pictures(tech.pdk)["quad"][1]
            for count in (1, 2):
                with self.subTest(name, dummies=count):
                    placed = _quad(tech, count)
                    self.assertEqual(
                        techniques.undummied(
                            placed.shapes, placed.bbox, _cells(placed), devices
                        ),
                        [],
                    )

    def test_rows_without_the_dummies_that_their_declarations_state(self) -> None:
        """Rows placed without dummies, and with one at each end, against
        their declarations with two: the outermost finger is the pair's,
        whose gate isn't the bulk, or the dummy's next one in, which is the
        end finger, whose sources and drains aren't on one net; and a dummy
        whose diffusion a gap parts from the end finger's."""
        tech = _tech("sky130A")
        devices = testing.pictures(tech.pdk)["quad"][1]
        plain = _quad(tech, 0)
        two = _quad(tech, 2)
        found = techniques.undummied(plain.shapes, plain.bbox, _cells(two), devices)
        self.assertEqual(len(found), 8)
        self.assertRegex(
            found[2],
            r'^rows\[2\], row\("M1 M2 \| M1 M2", sd="up", dummies=2, '
            r'name="line4"\): at its left end, the finger at x = -?[\d.]+ um has '
            r"its gate on i1, not the bulk, vss$",
        )
        one = _quad(tech, 1)
        found = techniques.undummied(one.shapes, one.bbox, _cells(two), devices)
        self.assertEqual(len(found), 8)
        self.assertRegex(
            found[2],
            r"at its left end, the finger at x = -?[\d.]+ um has its gate on i1, "
            "not the bulk, vss$",
        )
        # The left dummy of the pair's upper row a gap apart from its end
        # finger: its diffusion, and the region it shared, moved left.
        band = techniques.bands(two.shapes, two.bbox)[2]
        channels = sorted(
            s.rect.x0
            for s in two.shapes
            if s.layer == "diff" and not s.net and band[0] <= s.rect.y0 < band[1]
        )
        cut = channels[2] - 1
        moved = [
            s.replace(rect=s.rect.moved(-2000, 0))
            if s.layer in ("diff", "poly")
            and s.rect.x1 <= cut
            and s.rect.y0 < band[1]
            and s.rect.y1 > band[0]
            else s
            for s in two.shapes
        ]
        # The rows' extent is the moved shapes': the rows' own reach no
        # further than their diffusion and wells.
        extent = Rect.bounding(s.rect for s in moved)
        self.assertIn(
            "shares no diffusion with the end finger",
            " ".join(techniques.undummied(moved, extent, _cells(two), devices)),
        )

    def test_rows_with_more_dummies_than_their_declarations_state(self) -> None:
        """Rows placed with two dummies at each end against their
        declarations with one, and with one against their declarations
        without any: the finger next in from the stated dummies, or the
        outer finger, is a dummy, whose gate is the bulk, not the end
        device's."""
        tech = _tech("sky130A")
        devices = testing.pictures(tech.pdk)["quad"][1]
        two = _quad(tech, 2)
        one = _quad(tech, 1)
        found = techniques.undummied(two.shapes, two.bbox, _cells(one), devices)
        self.assertEqual(len(found), 8)
        self.assertRegex(
            found[2],
            r"^rows\[2\], .*dummies=1, .*\): at its left end, the finger next in "
            r"from its 1 dummy, at x = -?[\d.]+ um, has its gate on vss and "
            r"diffusion of t beside it, so it isn't the end finger, M1's, with its "
            r"gate on i1 and diffusion of o1 and t beside it: the row has other "
            r"than 1 dummy at that end$",
        )
        plain = _quad(tech, 0)
        found = techniques.undummied(one.shapes, one.bbox, _cells(plain), devices)
        self.assertEqual(len(found), 8)
        self.assertRegex(
            found[3],
            r'^rows\[2\], row\("M1 M2 \| M1 M2", sd="up", name="line4"\): at its '
            r"right end, its outer finger, at x = -?[\d.]+ um, has its gate on vss "
            r"and diffusion of t beside it, so it isn't the end finger, M2's, with "
            r"its gate on i2 and diffusion of o2 and t beside it: the row has "
            r"other than 0 dummies at that end$",
        )
        # Without dummies, placed and stated: each row's outer fingers are
        # its end devices'.
        self.assertEqual(
            techniques.undummied(plain.shapes, plain.bbox, _cells(plain), devices),
            [],
        )

    def test_finish_checks_the_dummies(self) -> None:
        """`testing.QUAD`'s block with a dummy at each end of each of its
        rows, which the rows draw, as `Layout.dummies` gives them; and the
        same rows declared with two at each end of the pair's upper row,
        which `finish` refuses. Nothing is routed, so `finish` refuses both,
        but only the second for its dummies."""
        pdk = testing.tech("gf180mcuD").pdk
        devices = testing.pictures(pdk)["quad"][1]
        netlist = Netlist()
        for name, m in devices.items():
            netlist.add(name, _part(pdk, m), d=m.d, g=m.g, s=m.s, b=m.b)
        netlist.add_intents(Symmetric(("M1", "M2")), ParasiticSymmetry())
        netlist.add_intents(Symmetric(("M3", "M4")), ParasiticSymmetry())
        nets = ("i1", "i2", "o1", "o2", "b", "bias")
        block = netlist.build(
            "quad_dummies", [*(inout(n) for n in nets), supply("vdd"), ground("vss")]
        )
        picture = testing.pictures(pdk)["quad"][0]
        lines = [line for line in picture.splitlines() if line.strip()]
        rows = case_drawing.picture(
            picture,
            dummies={
                k: 1 for k, line in enumerate(lines) if not line.startswith("tap")
            },
        )
        layout = Layout(block, pdk)
        case_drawing.rows(layout, "quad_dummies.stk", text=rows)
        self.assertEqual(sum(m.fingers for m in layout.dummies), 8)
        self.assertEqual(len(layout.dummies), 4)
        with self.assertRaisesRegex(LayoutError, "port .* has no pin") as raised:
            layout.finish()
        self.assertNotRegex(str(raised.exception), "at its (left|right) end")
        layout = Layout(block, pdk)
        native = case_drawing.rows(layout, "quad_dummies.stk", text=rows)
        twice = list(native.rows)
        pair = twice[2].declaration
        assert isinstance(pair, Transistors)
        twice[2] = dataclasses.replace(
            twice[2], declaration=dataclasses.replace(pair, dummies=2)
        )
        layout._native_rows = dataclasses.replace(native, rows=tuple(twice))
        with self.assertRaisesRegex(
            LayoutError,
            r'rows\[2\], row\("M1 M2 \| M1 M2", sd="up", dummies=2, '
            r'name="line4"\): at its left end, the finger',
        ):
            layout.finish()

    def test_finish_numbers_dummies_before_filtering_passives_and_frames(self) -> None:
        pdk = testing.tech("gf180mcuD").pdk
        netlist = Netlist()
        for k in range(2):
            netlist.add(
                f"M{k}",
                pdk.device_class("core").nmos(w=1000, l=600),
                d=f"y{k}",
                g=f"a{k}",
                s="vss",
                b="vss",
            )
            netlist.add(
                f"R{k}",
                pdk.resistor_class("poly_high").resistor(l=2000),
                a=f"a{k}",
                b=f"y{k}",
                body="vss",
            )
        block = netlist.build(
            "indexed_dummies",
            [*(inout(n) for n in ("a0", "y0", "a1", "y1")), ground("vss")],
        )
        for framed in (False, True):
            layout = Layout(block, pdk)
            native = case_drawing.rows(
                layout,
                "techniques_indexed_frames.stk" if framed else "techniques_indexed.stk",
            )
            # Neither passive taps nor the next frame's diffusion may be
            # mistaken for a transistor band's dummies.
            with self.assertRaises(LayoutError) as raised:
                layout.finish()
            self.assertNotIn("dummies can't be found", str(raised.exception))
            self.assertNotRegex(str(raised.exception), "at its (left|right) end")
            for name, index, frame_index in (("device0", 1, 0), ("device1", 2, 1)):
                with self.subTest(framed=framed, row=name):
                    changed = []
                    for placed in native.rows:
                        declaration = placed.declaration
                        if declaration.name == name:
                            assert isinstance(declaration, Transistors)
                            placed = dataclasses.replace(
                                placed,
                                declaration=dataclasses.replace(declaration, dummies=1),
                            )
                        changed.append(placed)
                    layout._native_rows = dataclasses.replace(
                        native, rows=tuple(changed)
                    )
                    location = (
                        f"frames[{frame_index}].rows[{index}]"
                        if framed
                        else f"rows[{index + 3 * frame_index}]"
                    )
                    with self.assertRaises(LayoutError) as raised:
                        layout.finish()
                    dummy_errors = [
                        line.strip()
                        for line in str(raised.exception).splitlines()
                        if "at its left end" in line or "at its right end" in line
                    ]
                    self.assertEqual(len(dummy_errors), 2)
                    self.assertTrue(
                        all(line.startswith(location + ",") for line in dummy_errors)
                    )
                    self.assertNotIn("dummies can't be found", str(raised.exception))


def _part(pdk: Pdk, m: circuit_pb2.Mosfet) -> Part:
    """A part of `m`'s size."""
    make = pdk.device_class("core").nmos
    if m.polarity == circuit_pb2.PMOS:
        make = pdk.device_class("core").pmos
    return make(
        w=m.finger_width_nm * m.fingers,
        l=m.length_nm,
        fingers=m.fingers,
        multiplier=m.multiplier,
    )


class DummySwitchesTest(unittest.TestCase):
    """A dummy switch stands beside its switch, sharing the diffusion of
    its node (`stray_dummy_switches`), on switch_case.py's switch:
    M1 from a to y, and MD1, its dummy switch on y."""

    def statements(self, layout: Layout) -> list[circuit_pb2.DummySwitch]:
        return [
            i.dummy_switch
            for i in layout.schematic.module.netlist.intents
            if i.HasField("dummy_switch")
        ]

    def stray(self, layout: Layout, shapes: list[Shape] | None = None) -> list[str]:
        return techniques.stray_dummy_switches(
            layout.cell.shapes if shapes is None else shapes,
            self.statements(layout),
            layout._mosfets(),
        )

    def test_a_dummy_switch_beside_its_switch(self) -> None:
        for name in testing.PDKS:
            with self.subTest(pdk=name):
                pdk = _tech(name).pdk
                layout = Layout(switch_case.switch(pdk), pdk)
                switch_case.place(layout)
                self.assertEqual(self.stray(layout), [])

    def test_a_dummy_switch_of_two_fingers_beside_its_switch(self) -> None:
        """MD1's two fingers, one beside M1's and the other beside that,
        across y: one group, beside the switch."""
        for name in testing.PDKS:
            with self.subTest(pdk=name):
                pdk = _tech(name).pdk
                layout = Layout(switch_case.switch(pdk, fingers=4), pdk)
                switch_case.place(layout)
                self.assertEqual(self.stray(layout), [])

    def test_a_dummy_switch_in_a_row_of_its_own(self) -> None:
        """MD1 in a row of its own, M1 in another: finish refuses it, the
        rows unrouted, for that as for the pins."""
        pdk = _tech("sky130A").pdk
        layout = Layout(switch_case.switch(pdk), pdk)
        case_drawing.rows(layout, "techniques_switch_apart.stk")
        (problem,) = self.stray(layout)
        self.assertRegex(
            problem,
            r"^MD1, the dummy switch of M1 on y: its finger at \(-?[0-9.]+, "
            r"-?[0-9.]+\) um is beside no finger of M1 with diffusion of y between "
            r"them$",
        )
        with self.assertRaisesRegex(LayoutError, "MD1, the dummy switch of M1 on y"):
            layout.finish()

    def test_each_group_of_a_dummy_switchs_fingers(self) -> None:
        """MD1 of two fingers, one in each of two rows: beside M1 in both,
        or in one, where the other finger stands apart."""
        pdk = _tech("gf180mcuD").pdk
        block = switch_case.switch(pdk, fingers=4)
        layout = Layout(block, pdk)
        case_drawing.rows(
            layout, "techniques_groups.stk", CaseParameters(pattern="MD1 M1")
        )
        self.assertEqual(self.stray(layout), [])
        layout = Layout(block, pdk)
        case_drawing.rows(
            layout, "techniques_groups.stk", CaseParameters(pattern="MD1")
        )
        (problem,) = self.stray(layout)
        self.assertIn("its finger at (", problem)

    def test_shapes_changed_to_break_it(self) -> None:
        """With a gap across the diffusion that MD1 shares with M1, MD1's
        finger is beside none of M1's; without its finger, MD1 has none in
        the cell."""
        pdk = _tech("gf180mcuD").pdk
        layout = Layout(switch_case.switch(pdk), pdk)
        switch_case.place(layout)
        found = fingers.channels(layout.cell.shapes, layout._mosfets())
        (dummy,) = [c for d, c in found if d == "MD1"]
        switch = [c for d, c in found if d == "M1"]
        shared = [
            s
            for s in layout.cell.shapes
            if s.layer == "diff"
            and s.net == "y"
            and s.rect.touches(dummy)
            and any(s.rect.touches(c) for c in switch)
        ]
        self.assertTrue(shared)
        # The shared region cut in two, a gap between its halves: each
        # finger still has y beside it, but none joins them.
        cut = []
        for s in shared:
            middle = (s.rect.x0 + s.rect.x1) // 2
            cut += [
                Shape("diff", Rect(s.rect.x0, s.rect.y0, middle - 5, s.rect.y1), "y"),
                Shape("diff", Rect(middle + 5, s.rect.y0, s.rect.x1, s.rect.y1), "y"),
            ]
        apart = [s for s in layout.cell.shapes if s not in shared] + cut
        self.assertRegex(self.stray(layout, apart)[0], "beside no finger of M1")
        without = [s for s in layout.cell.shapes if s.rect != dummy]
        self.assertEqual(
            self.stray(layout, without),
            [
                "MD1, the dummy switch of M1 on y: MD1 has no fingers in the cell, "
                "so the dummy stands beside no finger of its switch"
            ],
        )

    def test_fingers_one_above_the_other(self) -> None:
        """Gates along x, as a block may draw them: MD1's finger below M1's,
        the region on y between them, or apart, with none."""
        pdk = _tech("gf180mcuD").pdk
        layout = Layout(switch_case.switch(pdk), pdk)

        def finger(y: int, gate: str, below: str, above: str) -> list[Shape]:
            return [
                Shape("diff", Rect(0, y, 1000, y + 280)),
                Shape("poly", Rect(-200, y, 1200, y + 280), gate),
                Shape("diff", Rect(0, y - 500, 1000, y), below),
                Shape("diff", Rect(0, y + 280, 1000, y + 780), above),
            ]

        beside = finger(0, "clkb", "y", "y") + finger(780, "clk", "y", "a")
        self.assertEqual(self.stray(layout, beside), [])
        apart = finger(0, "clkb", "y", "y") + finger(2000, "clk", "y", "a")
        self.assertRegex(self.stray(layout, apart)[0], "beside no finger of M1")


class MarksTest(unittest.TestCase):
    """The diffusion between a row's neighbours is as the marks between
    them state (`unmarked_sharing`): on switch_case.py's rows, its
    switch M1 and dummy MD1 placed with one mark and checked against
    another, and on shapes changed to break the step's distances."""

    def check(
        self,
        pdk_name: str,
        fingers: int,
        placed: str,
        declared: str,
        change: Callable[[list[Shape]], list[Shape]] | None = None,
    ) -> list[str]:
        """The problems of the switch of `fingers` fingers and its dummy,
        placed as the row `placed` and checked as the row `declared`, its
        shapes changed by `change`."""
        pdk = _tech(pdk_name).pdk
        layout = Layout(switch_case.switch(pdk, fingers=fingers), pdk)
        native = switch_case.place(layout, placed)
        cells = [
            dataclasses.replace(c, marks=row(declared, sd="down").marks)
            if isinstance(c, Transistors)
            else c
            for c in _cells(native)
        ]
        shapes = list(layout.cell.shapes)
        return techniques.unmarked_sharing(
            Tech(pdk),
            change(shapes) if change else shapes,
            native.bbox,
            cells,
            layout._mosfets(),
        )

    def test_rows_as_their_marks_state(self) -> None:
        for name in testing.PDKS:
            with self.subTest(pdk=name):
                self.assertEqual(self.check(name, 1, "MD1 ~ M1", "MD1 ~ M1"), [])
                self.assertEqual(self.check(name, 2, "MD1 M1", "MD1 M1"), [])
                self.assertEqual(self.check(name, 2, "MD1 / M1", "MD1 / M1"), [])
                self.assertEqual(self.check(name, 2, "MD1 ~ M1", "MD1 ~ M1"), [])

    def test_a_step_where_no_mark_is(self) -> None:
        (problem,) = self.check("sky130A", 1, "MD1 ~ M1", "MD1 M1")
        self.assertEqual(
            problem,
            'rows[0], row("MD1 M1", sd="down", name="row"): between MD1 and M1, '
            'where no "~" marks it, their diffusion steps between their widths, '
            "0.5 and 1 um",
        )

    def test_a_break_where_they_share(self) -> None:
        (problem,) = self.check("gf180mcuD", 2, "MD1 M1", "MD1 / M1")
        self.assertTrue(
            problem.endswith(
                'between MD1 and M1, marked "/" not to, they share their diffusion'
            ),
            problem,
        )

    def test_a_share_where_they_dont(self) -> None:
        (problem,) = self.check("gf180mcuD", 2, "MD1 / M1", "MD1 ~ M1")
        self.assertTrue(
            problem.endswith(
                'between MD1 and M1, marked "~" to share their diffusion, they don\'t'
            ),
            problem,
        )

    def test_a_step_nearer_than_its_distances(self) -> None:
        """M1's region on y, the wider, which the rows draw at the drawn
        figure (tech.rs's `relaxed_step_end`, GF180MCU's DFM.11), cut short
        of a diffusion end's least length from its gate, or reaching nearer
        MD1's than poly's least space to diffusion."""
        # How far the drawn end region reaches past the least, by the PDK,
        # at the least gate: gf180mcuD's 440 nm end at DFM.11's 110 %, 485
        # nm on its 5 nm grid; sky130A's, which has no such figure, none.
        past = {"gf180mcuD": (440, 45), "sky130A": (265, 0)}
        for name in testing.PDKS:
            tech = Tech(_tech(name).pdk)
            end = mos.dimensions(tech, tech.width("poly")).end
            space = tech.space("poly", "diff")
            least, relaxed = past[name]
            self.assertEqual(end, least, name)

            def moved(by: int) -> Callable[[list[Shape]], list[Shape]]:
                def change(shapes: list[Shape]) -> list[Shape]:
                    # The wider part of the region between MD1 and M1: on
                    # y, as tall as M1's finger, and no taller one.
                    channels = sorted(
                        (s.rect for s in shapes if s.layer == "diff" and not s.net),
                        key=lambda r: r.height,
                    )
                    tall = channels[-1]
                    (wide,) = [
                        s
                        for s in shapes
                        if s.layer == "diff"
                        and s.net == "y"
                        and s.rect.height == tall.height
                        and s.rect.x1 == tall.x0
                    ]
                    r = wide.rect
                    grown = Shape("diff", Rect(r.x0 + by, r.y0, r.x1, r.y1), "y")
                    return [grown if s is wide else s for s in shapes]

                return change

            with self.subTest(pdk=name, change="short"):
                (problem,) = self.check(
                    name, 1, "MD1 ~ M1", "MD1 ~ M1", moved(relaxed + 10)
                )
                self.assertIn(
                    f"um past its gate where the narrower's doesn't, less than a "
                    f"diffusion end's {end / 1000:g} um",
                    problem,
                )
            with self.subTest(pdk=name, change="near"):
                problems = self.check(name, 1, "MD1 ~ M1", "MD1 ~ M1", moved(-60))
                self.assertEqual(len(problems), 1, problems)
                self.assertIn(
                    f"from the narrower finger's gate, less than poly's space to "
                    f"diffusion, {space / 1000:g} um",
                    problems[0],
                )

    def marked(
        self,
        pdk_name: str,
        dummies: int,
        placed: tuple[str, str],
        declared: tuple[str, str],
    ) -> list[str]:
        """The problems of `_marked_block`'s two rows, placed as the rows
        `placed` with `dummies` at each end and checked as `declared`."""
        pdk = _tech(pdk_name).pdk
        layout = Layout(_marked_block(pdk), pdk)
        native = case_drawing.rows(
            layout,
            "techniques_marked.stk",
            CaseParameters(pattern=placed[0], lower_pattern=placed[1], dummies=dummies),
        )
        marks = {
            "plain": row(declared[0], sd="up").marks,
            "mirrored": row(declared[1], sd="down").marks,
        }
        cells = [
            dataclasses.replace(c, marks=marks[c.name])
            if isinstance(c, Transistors)
            else c
            for c in _cells(native)
        ]
        return techniques.unmarked_sharing(
            Tech(pdk), list(layout.cell.shapes), native.bbox, cells, layout._mosfets()
        )

    def test_rows_with_dummies_and_a_mirrored_rows_marks(self) -> None:
        """With dummies at the rows' ends and without, a plain row and a
        mirrored one with two different marks, as marked, without marks,
        and with the other marks in their places: each problem names its
        neighbours, the mirrored row's right half's at its images."""
        placed = ("P1 ~ P2", "M1 ~ M2 / M3 | M4 / M5 ~ M6")
        steps = 'where no "~" marks it, their diffusion steps between their widths'
        for name in testing.PDKS:
            for dummies in (0, 1):
                with self.subTest(pdk=name, dummies=dummies):
                    self.assertEqual(self.marked(name, dummies, placed, placed), [])
                    unmarked = self.marked(
                        name, dummies, placed, ("P1 P2", "M1 M2 M3 | M4 M5 M6")
                    )
                    self.assertEqual(
                        [p.split(": ", 1)[1].split(", ", 1)[0] for p in unmarked],
                        ["between P1 and P2", "between M1 and M2", "between M5 and M6"],
                    )
                    for problem in unmarked:
                        self.assertIn(steps, problem)
                    other = self.marked(
                        name,
                        dummies,
                        placed,
                        ("P1 ~ P2", "M1 / M2 ~ M3 | M4 ~ M5 / M6"),
                    )
                    self.assertEqual(
                        [p.split(": ", 1)[1] for p in other],
                        [
                            'between M1 and M2, marked "/" not to, they share '
                            "their diffusion",
                            'between M2 and M3, marked "~" to share their '
                            "diffusion, they don't",
                            'between M4 and M5, marked "~" to share their '
                            "diffusion, they don't",
                            'between M5 and M6, marked "/" not to, they share '
                            "their diffusion",
                        ],
                    )

    def test_a_band_of_other_fingers_than_its_places(self) -> None:
        """Checked as a row of other dummies than it has, a row's band
        within the dummies stated has other fingers than its places, and
        its marks can't be checked: that is the problem, not silence."""
        pdk = _tech("sky130A").pdk
        layout = Layout(_marked_block(pdk), pdk)
        native = case_drawing.rows(layout, "techniques_band.stk")
        cells = [
            dataclasses.replace(c, dummies=0) if isinstance(c, Transistors) else c
            for c in _cells(native)
        ]
        (problem,) = techniques.unmarked_sharing(
            Tech(pdk), list(layout.cell.shapes), native.bbox, cells, layout._mosfets()
        )
        self.assertEqual(
            problem,
            'rows[1], row("P1 ~ P2", sd="up", name="plain"): its band has 4 '
            "fingers within its dummies, where its devices' places have 2, so "
            "the diffusion between them can't be checked against its marks",
        )

    def test_finish_checks_the_marks(self) -> None:
        """Placed with "~" and stated without it, `finish` refuses the step,
        though the rows are routed nowhere."""
        pdk = _tech("sky130A").pdk
        layout = Layout(switch_case.switch(pdk, fingers=1), pdk)
        native = switch_case.place(layout, "MD1 ~ M1")
        rows = list(native.rows)
        declaration = rows[0].declaration
        assert isinstance(declaration, Transistors)
        rows[0] = dataclasses.replace(
            rows[0], declaration=dataclasses.replace(declaration, marks=())
        )
        layout._native_rows = dataclasses.replace(native, rows=tuple(rows))
        with self.assertRaisesRegex(
            LayoutError, 'between MD1 and M1, where no "~" marks it'
        ):
            layout.finish()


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


def _inside_rect(inner: Rect, outer: Rect) -> bool:
    return (
        outer.x0 <= inner.x0
        and inner.x1 <= outer.x1
        and outer.y0 <= inner.y0
        and inner.y1 <= outer.y1
    )


class ButtedTest(unittest.TestCase):
    """A butted row's outer ends, its sources on its bulk, butt taps of the
    other implant, turned up or down and mirrored; a row that doesn't state
    it draws none, as before; and the check finds a stated end left
    unbutted and a tap butting a region on another net."""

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
                    devices = _butted_devices(testing.tech(name).pdk)
                    cells = _cells(placed)
                    self.assertEqual(
                        techniques.unbutted(placed.shapes, placed.bbox, cells, devices),
                        [],
                    )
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

    def test_the_check_finds_a_stated_end_unbutted(self) -> None:
        """The butted rows' shapes without their butted taps, against their
        declarations; and the rows' declarations without `butted`, against
        the shapes with them; and a butted tap moved to another net."""
        name = "gf180mcuD"
        placed = self._placed(name, True)
        devices = _butted_devices(testing.tech(name).pdk)
        cells = _cells(placed)
        rails = [r.active for r in placed.rows if r.rail is not None]
        butted = [
            s
            for s in placed.shapes
            if s.layer == "tap" and not any(a.contains(s.rect) for a in rails)
        ]
        without = [s for s in placed.shapes if s not in butted]
        found = techniques.unbutted(without, placed.bbox, cells, devices)
        self.assertEqual(len(found), 4, found)
        self.assertTrue(all("no tap butts its source" in f for f in found), found)
        unstated = [
            dataclasses.replace(c, butted=False) if isinstance(c, Transistors) else c
            for c in cells
        ]
        found = techniques.unbutted(placed.shapes, placed.bbox, unstated, devices)
        self.assertEqual(len(found), 2, found)
        self.assertTrue(all("doesn't state butted" in f for f in found), found)
        # A butted tap moved from outside the left end region's outer edge to
        # its inner edge, the outer one left without one.
        row_ = next(r for r in placed.rows if isinstance(r.declaration, Transistors))
        left = min(
            (
                s
                for s in placed.shapes
                if s.layer == "diff" and s.net and _inside_rect(s.rect, row_.active)
            ),
            key=lambda s: s.rect.x0,
        )
        tap_ = next(
            t for t in butted if t.rect.x1 == left.rect.x0 and t.rect.y0 == left.rect.y0
        )
        inward = [
            Shape(
                "tap",
                Rect(
                    left.rect.x1,
                    tap_.rect.y0,
                    left.rect.x1 + tap_.rect.width,
                    tap_.rect.y1,
                ),
                tap_.net,
            )
            if s is tap_
            else s
            for s in placed.shapes
        ]
        found = techniques.unbutted(inward, placed.bbox, cells, devices)
        self.assertTrue(any("at its left end, no tap butts" in f for f in found), found)
        self.assertTrue(any("where the rows butt none" in f for f in found), found)
        moved = [
            Shape(s.layer, s.rect, "s") if s is butted[0] else s for s in placed.shapes
        ]
        found = techniques.unbutted(moved, placed.bbox, cells, devices)
        self.assertTrue(any("a tap on s butts" in f for f in found), found)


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


class ArrayPadTest(unittest.TestCase):
    def test_a_pad_at_the_matched_figure_is_a_pad(self) -> None:
        """A width's check counts metal no bigger than an array's cuts and
        the PDK's figure for a matched device's cuts, 0.12 um, as their
        pad, not a wire; metal past it is a wire."""
        tech = testing.tech("gf180mcuD")
        cuts = [
            Shape("via1", Rect(0, 0, 260, 260), "n"),
            Shape("via1", Rect(520, 0, 780, 260), "n"),
        ]
        box = Rect(0, 0, 780, 260)
        stated = statements.widened("n", 1000, ["m2"])
        # At the figure, the pad of its cuts, so that the net has no wire on
        # m2 for the width to size.
        self.assertEqual(
            techniques.narrow_wires(
                tech, [*cuts, Shape("m2", box.grown(120), "n")], [stated]
            ),
            [f"{stated}: n has no wire on m2 to size"],
        )
        # Past it, a wire, 0.52 um wide.
        self.assertEqual(
            techniques.narrow_wires(
                tech, [*cuts, Shape("m2", box.grown(130), "n")], [stated]
            ),
            [
                f"{stated}: n's m2 at (-0.13, -0.13)-(0.91, 0.39) um is 0.52 um "
                "wide, less than 1 um"
            ],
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
    on both PDKs; and the check finds a ring opened, at a column or at a
    corner, and one drawn over with the other implant or a well. Rows that
    state no ring draw none."""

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

    @staticmethod
    def _column(placed: NativeRows, name: str) -> Shape:
        """The left column's tap of ring `name`."""
        (found,) = [r for r in placed.rings if r.name == name]
        left = found.columns[0]
        (tap_shape,) = [s for s in found.shapes if s.layer == "tap" and s.rect == left]
        return tap_shape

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
                    self.assertEqual(techniques.unringed(placed.shapes, placed), [])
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

    def test_a_ring_opened_falls_short(self) -> None:
        """A column taken out, or stopped short of a tap row, a corner's
        gap, opens the ring around its row."""
        for name in testing.PDKS:
            with self.subTest(name):
                placed = self._placed(name)
                column = self._column(placed, "nring")
                taken = [s for s in placed.shapes if s != column]
                problems = techniques.unringed(taken, placed)
                self.assertEqual(len(problems), 1, problems)
                self.assertIn("guard ring 'nring' on vss", problems[0])
                self.assertIn("isn't closed around row 'n'", problems[0])
                top = next(
                    r.active for r in placed.rows if r.declaration.name == "substrate"
                )
                short = column.replace(
                    rect=Rect(
                        column.rect.x0, column.rect.y0, column.rect.x1, top.y0 - 5
                    ),
                )
                cornered = [short if s == column else s for s in placed.shapes]
                problems = techniques.unringed(cornered, placed)
                self.assertEqual(len(problems), 1, problems)
                self.assertIn("isn't closed around row 'n'", problems[0])

    def test_a_ring_whose_metal_is_broken_falls_short(self) -> None:
        """The left column's m1 beside the row taken out, or a gap cut in it
        below the ring's top tap, with the cuts under what is taken: its
        tap closed and its metal still connected around the rest of the
        ring, its m1 alone falls short."""
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                placed = self._placed(name)
                (nring,) = [r for r in placed.rings if r.name == "nring"]
                left = nring.columns[0]
                (beside,) = [
                    s
                    for s in nring.shapes
                    if s.layer == "m1"
                    and s.rect.x1 <= left.x1 + 1000
                    and placed.owners.get(s) == "n"
                ]
                below_top = next(
                    r.active for r in placed.rows if r.declaration.name == "substrate"
                ).y0
                gap = Rect(
                    beside.rect.x0, below_top - 300, beside.rect.x1, below_top - 100
                )
                for gone in (beside.rect, gap):
                    broken: list[Shape] = []
                    for shape in placed.shapes:
                        if shape.layer == "m1" and shape is beside:
                            r = shape.rect
                            if gone == r:
                                continue
                            broken += [
                                shape.replace(rect=Rect(r.x0, r.y0, r.x1, gone.y0)),
                                shape.replace(rect=Rect(r.x0, gone.y1, r.x1, r.y1)),
                            ]
                        elif tech.is_cut(shape.layer) and shape.rect.overlaps(gone):
                            continue
                        else:
                            broken.append(shape)
                    problems = techniques.unringed(broken, placed)
                    self.assertEqual(len(problems), 1, (gone, problems))
                    self.assertIn("its m1 isn't closed around row 'n'", problems[0])

    def test_a_ring_of_the_wrong_type_falls_short(self) -> None:
        """The other implant over a column, or an n-well over a substrate
        ring's column, makes its tap of another type, which leaves the
        ring open of the right one."""
        for name in testing.PDKS:
            with self.subTest(name):
                placed = self._placed(name)
                for ring_name, layer in (
                    ("nring", "nplus"),
                    ("pring", "pplus"),
                    ("nring", "nwell"),
                ):
                    column = self._column(placed, ring_name)
                    # Over the column alone, between the tap rows that it
                    # joins at its corners.
                    middle = column.rect.cy
                    strip = Rect(
                        column.rect.x0 - 100,
                        middle - 100,
                        column.rect.x1 + 100,
                        middle + 100,
                    )
                    over = [*placed.shapes, Shape(layer, strip)]
                    problems = techniques.unringed(over, placed)
                    self.assertEqual(len(problems), 2, (layer, problems))
                    self.assertIn("1 of its", problems[0])
                    self.assertIn("isn't closed around row", problems[1])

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
                self.assertEqual(techniques.unringed(placed.shapes, placed), [])
                self.assertEqual(len([s for s in placed.shapes if s.layer == "tap"]), 2)


class ClearedRowsTest(unittest.TestCase):
    """The rows that a statement keeps clear (`cleared_rows`, the crate
    `statements`'), which `uncleared_rows` reads of a cell's statements: its
    rows read as given, with no check of the statement's own, which
    `Layout.state` made before, as the Python's helper read them."""

    ROWS = (
        tap("vdd", name="top"),
        row("M1 | M2", name="pair", sd="down"),
        tap("vss", name="bottom"),
        resistors("R1", name="loads"),
    )

    def test_the_first_and_last_rows_that_it_names(self) -> None:
        cleared = statements.Cleared(("bottom", "pair"))
        self.assertEqual(techniques.cleared_rows(cleared, self.ROWS), (1, 2))

    def test_a_refusal_follows_the_statements_text(self) -> None:
        self.assertEqual(
            techniques.cleared_rows(statements.Cleared(("loads",)), self.ROWS),
            'clear("loads"): loads is a row of resistors; it keeps rows of '
            "transistors and taps clear",
        )

    def test_a_statement_is_read_as_given(self) -> None:
        # What the statement's own check would refuse, which the wrapper
        # doesn't make: a row named twice, a blank name, and no rows.
        self.assertEqual(
            techniques.cleared_rows(statements.Cleared(("pair", "pair")), self.ROWS),
            (1, 1),
        )
        self.assertEqual(
            techniques.cleared_rows(statements.Cleared(("", "pair")), self.ROWS),
            'clear("", "pair"): no row named ; the rows are top, pair, bottom, loads',
        )
        with self.assertRaises(IndexError) as raised:
            techniques.cleared_rows(statements.Cleared(()), self.ROWS)
        self.assertEqual(str(raised.exception), "list index out of range")


class Unprintable:
    """A value whose repr raises, as a refusal must not call it."""

    def __repr__(self) -> str:
        raise RuntimeError("no repr")


class RowsBoundaryTest(unittest.TestCase):
    """The rows' checks take exactly the types that they state, refusing
    any other with the error that names it, never read another way, nor
    printed, as its `__repr__` could raise in the TypeError's place."""

    def setUp(self) -> None:
        self.tech = Tech(pdk_lib.load("gf180mcuD"))
        self.row = row("M1 ~ M2", sd="up")
        self.cells: list[CellRow] = [self.row]
        one = circuit_pb2.Mosfet(fingers=1, multiplier=1)
        self.devices = {"M1": one, "M2": one}
        self.box = Rect(-10, -10, 500, 1010)
        self.shapes = [
            Shape("diff", Rect(0, 0, 150, 1000)),
            Shape("diff", Rect(100, 0, 250, 1000)),
        ]

    def test_each_refusal(self) -> None:
        shapes, box, cells, devices = self.shapes, self.box, self.cells, self.devices
        refused: list[tuple[type[Exception], str, Callable[[], object]]] = []
        for check in (techniques.undummied, techniques.unbutted):
            refused += [
                (
                    TypeError,
                    "shapes must be a list or a tuple of Shapes, not generator",
                    lambda check=check: check(
                        cast(Any, (s for s in shapes)), box, cells, devices
                    ),
                ),
                (
                    TypeError,
                    "shapes must be Shapes, not Unprintable",
                    lambda check=check: check(
                        cast(Any, [Unprintable()]), box, cells, devices
                    ),
                ),
                (
                    TypeError,
                    "rows must be a Rect, not Unprintable",
                    lambda check=check: check(
                        shapes, cast(Any, Unprintable()), cells, devices
                    ),
                ),
                (
                    TypeError,
                    "cells must be Transistors and Taps, not Unprintable",
                    lambda check=check: check(
                        shapes, box, cast(Any, [Unprintable()]), devices
                    ),
                ),
                (
                    TypeError,
                    "devices must be a dict of str to Mosfet, not Unprintable",
                    lambda check=check: check(
                        shapes, box, cells, cast(Any, Unprintable())
                    ),
                ),
                (
                    ValueError,
                    "devices['M1']'s bytes don't decode and encode back to themselves",
                    lambda check=check: check(
                        shapes,
                        box,
                        cells,
                        {
                            "M1": circuit_pb2.Mosfet.FromString(
                                bytes.fromhex("a0068100")
                            )
                        },
                    ),
                ),
                (
                    TypeError,
                    "indices must be None or a list or a tuple of ints, not Unprintable",
                    lambda check=check: check(
                        shapes, box, cells, devices, indices=cast(Any, Unprintable())
                    ),
                ),
                (
                    TypeError,
                    "frame must be an int, not bool",
                    lambda check=check: check(
                        shapes, box, cells, devices, frame=cast(Any, True)
                    ),
                ),
            ]
        refused.append(
            (
                TypeError,
                "tech must be a Tech, not Unprintable",
                lambda: techniques.unmarked_sharing(
                    cast(Any, Unprintable()), shapes, box, cells, devices
                ),
            )
        )
        for error, words, call in refused:
            with self.subTest(words=words):
                with self.assertRaises(error) as raised:
                    call()
                self.assertIn(words, str(raised.exception))

    def test_overlapping_neighbours_are_pythons_empty_rectangle(self) -> None:
        """M1's channel and M2's overlap, so the region between them is the
        rectangle that `Rect` refuses as empty, a ValueError in its words."""
        with self.assertRaisesRegex(
            ValueError, re.escape("empty rectangle (0.15, 0)-(0.1, 1) um")
        ):
            techniques.unmarked_sharing(
                self.tech, self.shapes, self.box, self.cells, self.devices
            )

    def test_a_name_that_no_check_reads_refuses_nothing(self) -> None:
        """A net on a layer that no check reads may hold what UTF-8 doesn't,
        as Python's str may: the checks answer as the Python did."""
        shapes = [*self.shapes[:1], Shape("m1", Rect(0, 0, 10, 10), "x\ud800")]
        self.assertEqual(
            techniques.unbutted(shapes, self.box, self.cells, self.devices), []
        )

    def test_indices_and_frames_past_64_bits_are_an_overflow(self) -> None:
        """The indices and the frame are ints of 64 bits, as the contract
        says: past them an OverflowError, never a wider int."""
        shapes, box, cells, devices = self.shapes, self.box, self.cells, self.devices
        for check in (techniques.undummied, techniques.unbutted):
            for words, given in (
                ("frame is 1208925819614629174706176", {"frame": 2**80}),
                ("an index is -1208925819614629174706176", {"indices": [-(2**80)]}),
            ):
                with self.subTest(check=check.__name__, words=words):
                    with self.assertRaisesRegex(OverflowError, re.escape(words)):
                        check(shapes, box, cells, devices, **cast(Any, given))


def _with_net(
    shapes: list[Shape] | tuple[Shape, ...], layer: str, net: str
) -> list[Shape]:
    """`shapes` with each of `layer`'s that has a net on `net` instead."""
    return [s.replace(net=net) if s.layer == layer and s.net else s for s in shapes]


class RowsReadingTest(unittest.TestCase):
    """What the rows' checks read of their arguments, and when: a row's
    words, its own `repr`, only where a problem names the row, and only of a
    row whose fields that `repr` reads are their types; and a shape's net
    only on the layers that a check reads (!1202's review)."""

    def setUp(self) -> None:
        self.tech = _tech("sky130A")
        self.devices = testing.pictures(self.tech.pdk)["quad"][1]
        self.plain = _quad(self.tech, 0)
        self.one = _quad(self.tech, 1)

    def _checks(
        self, shapes: list[Shape] | tuple[Shape, ...], cells: list[CellRow]
    ) -> dict[str, Callable[[], list[str]]]:
        box, devices = self.plain.bbox, self.devices
        return {
            "undummied": lambda: techniques.undummied(shapes, box, cells, devices),
            "unbutted": lambda: techniques.unbutted(shapes, box, cells, devices),
            "unmarked_sharing": lambda: techniques.unmarked_sharing(
                self.tech, shapes, box, cells, devices
            ),
        }

    def test_a_rows_repr_is_read_only_where_a_problem_names_it(self) -> None:
        """On clean rows no check reads a row's `repr`; where one names a
        row it reads it once for each problem, and what it raises is the
        check's error."""
        original = Transistors.__repr__
        asked: list[CellRow] = []

        def counted(row: Transistors) -> str:
            asked.append(row)
            return original(row)

        def unreadable(row: Transistors) -> str:
            raise RuntimeError("no words")

        plain = _cells(self.plain)
        with mock.patch.object(Transistors, "__repr__", unreadable):
            for name, check in self._checks(self.plain.shapes, plain).items():
                with self.subTest(name):
                    self.assertEqual(check(), [])
            with self.assertRaisesRegex(RuntimeError, "no words"):
                techniques.undummied(
                    self.one.shapes, self.one.bbox, plain, self.devices
                )
        with mock.patch.object(Transistors, "__repr__", counted):
            found = techniques.undummied(
                self.one.shapes, self.one.bbox, plain, self.devices
            )
        self.assertEqual(len(found), 8)
        self.assertEqual(len(asked), len(found))

    def test_a_row_that_holds_itself_is_refused_before_its_repr(self) -> None:
        """A row whose `sd` holds itself, which its `repr` would read
        without end: `repr` raises a RecursionError, where it once overflowed
        the stack and ended the process, and the checks refuse the row by
        its type before they could call it. So for a `name` that isn't a
        str."""
        cells = _cells(self.plain)
        k, held = next(
            (k, c) for k, c in enumerate(cells) if isinstance(c, Transistors)
        )
        sd: list[object] = []
        sd.append(sd)
        holding = dataclasses.replace(held)
        object.__setattr__(holding, "sd", sd)
        with self.assertRaises(RecursionError):
            repr(holding)
        unnamed = dataclasses.replace(held)
        object.__setattr__(unnamed, "name", Unprintable())
        for given_row, words in (
            (holding, "a row's sd must be a str or None, not list"),
            (unnamed, "a row's name must be a str, not Unprintable"),
        ):
            given = [*cells[:k], given_row, *cells[k + 1 :]]
            for name, check in self._checks(self.plain.shapes, given).items():
                with self.subTest(name, words=words):
                    with self.assertRaisesRegex(TypeError, re.escape(words)):
                        check()

    def test_each_check_reads_the_nets_of_its_layers_alone(self) -> None:
        """A net that holds what UTF-8 doesn't, as Python's str may, on a
        layer whose nets a check doesn't read, or reads only as none or
        some, refuses nothing; on one that it reads, it is a
        UnicodeEncodeError."""
        shapes, cells = self.plain.shapes, _cells(self.plain)
        surrogate = "x\ud800"
        bands = techniques.bands(shapes, self.plain.bbox)
        for layer in ("diff", "poly", "tap"):
            with self.subTest("bands", layer=layer):
                self.assertEqual(
                    techniques.bands(
                        _with_net(shapes, layer, surrogate), self.plain.bbox
                    ),
                    bands,
                )
        read = {
            "undummied": ("diff", "poly"),
            "unbutted": ("diff", "tap"),
            "unmarked_sharing": (),
        }
        for layer in ("diff", "poly", "tap"):
            given = _with_net(shapes, layer, surrogate)
            for name, check in self._checks(given, cells).items():
                with self.subTest(name, layer=layer):
                    if layer in read[name]:
                        with self.assertRaises(UnicodeEncodeError):
                            check()
                    else:
                        self.assertEqual(check(), [])


class StatedMetalBoundaryTest(unittest.TestCase):
    """The stated metal's checks take exactly the types that they state,
    refusing any other with the error that names it, never read another
    way; ask a statement's words only where a problem names it; and read a
    shape's net only on the layers whose nets they read (the crate
    `techniques`' `stated_metal`)."""

    def setUp(self) -> None:
        self.tech = testing.tech("gf180mcuD")
        self.near = [
            Shape("m2", Rect(0, 0, 2000, 400), "a"),
            Shape("m2", Rect(0, 500, 2000, 900), "b"),
        ]
        self.apart = [self.near[0], Shape("m2", Rect(0, 5000, 2000, 5400), "b")]
        self.spaced = statements.spaced("a", "b", 2)
        self.widened = statements.widened("a", 400)
        self.cells: list[CellRow] = [row("M1", sd="up", name="r0")]
        self.devices = {"M1": circuit_pb2.Mosfet(d="d", g="g", s="s", b="vss")}
        self.rows = [Shape("diff", Rect(0, 0, 1000, 1000))]
        self.box = Rect(-100, -100, 2000, 1100)
        self.cleared = statements.Cleared(("r0",))

    def _uncleared(self, metal: list[Shape]) -> list[str]:
        return techniques.uncleared_rows(
            self.rows,
            self.box,
            self.cells,
            [self.cleared],
            self.devices,
            ("m1",),
            metal,
        )

    def test_each_refusal(self) -> None:
        tech, near = self.tech, self.near
        rows, box, cells, devices = self.rows, self.box, self.cells, self.devices
        anything = cast(Any, Unprintable())
        refused: list[tuple[type[Exception], str, Callable[[], object]]] = [
            (
                TypeError,
                "tech must be a Tech, not Unprintable",
                lambda: techniques.unspaced_nets(anything, near, [self.spaced]),
            ),
            (
                TypeError,
                "shapes must be a list or a tuple of Shapes, not generator",
                lambda: techniques.unspaced_nets(
                    tech, cast(Any, (s for s in near)), [self.spaced]
                ),
            ),
            (
                TypeError,
                "shapes must be Shapes, not Unprintable",
                lambda: techniques.narrow_wires(tech, [anything], [self.widened]),
            ),
            (
                TypeError,
                "statements must be Spaceds, not Widened",
                lambda: techniques.unspaced_nets(tech, near, [cast(Any, self.widened)]),
            ),
            (
                TypeError,
                "statements must be Wideneds, not Unprintable",
                lambda: techniques.narrow_wires(tech, near, [anything]),
            ),
            (
                TypeError,
                "a spacing's a must be a tuple of strs, not list",
                lambda: techniques.unspaced_nets(
                    tech, near, [statements.Spaced(cast(Any, ["a"]), ("b",), 2)]
                ),
            ),
            (
                TypeError,
                "a width's nm must be an int, not float",
                lambda: techniques.narrow_wires(
                    tech, near, [statements.Widened(("a",), cast(Any, 400.0), ())]
                ),
            ),
            (
                OverflowError,
                "a spacing's times is 1208925819614629174706176",
                lambda: techniques.unspaced_nets(
                    tech, near, [statements.Spaced(("a",), ("b",), 2**80)]
                ),
            ),
            (
                OverflowError,
                "a width's nm is 1208925819614629174706176",
                lambda: techniques.narrow_wires(
                    tech, near, [statements.Widened(("a",), 2**80, ())]
                ),
            ),
            (
                TypeError,
                "cells must be Transistors and Taps, not Unprintable",
                lambda: techniques.uncleared_rows(
                    rows, box, [anything], [self.cleared], devices, ("m1",)
                ),
            ),
            (
                TypeError,
                "a clearance's rows must be a tuple of strs, not Unprintable",
                lambda: techniques.uncleared_rows(
                    rows, box, cells, [statements.Cleared(anything)], devices, ("m1",)
                ),
            ),
            (
                TypeError,
                "layers must be a list or a tuple, not Unprintable",
                lambda: techniques.uncleared_rows(
                    rows, box, cells, [self.cleared], devices, anything
                ),
            ),
            (
                TypeError,
                "metal must be a list or a tuple of Shapes, not Unprintable",
                lambda: techniques.uncleared_rows(
                    rows, box, cells, [self.cleared], devices, ("m1",), anything
                ),
            ),
            (
                TypeError,
                "row must be a native row's declaration, not Unprintable",
                lambda: techniques.row_kind(anything),
            ),
        ]
        for error, words, call in refused:
            with self.subTest(words=words):
                with self.assertRaises(error) as raised:
                    call()
                self.assertIn(words, str(raised.exception))

    def test_a_statements_str_is_read_only_where_a_problem_names_it(self) -> None:
        """On metal that keeps a spacing or a width no check reads its
        `str`; where one names it, it reads it once for each problem, and
        what it raises is the check's error. A clearance's `str` is read
        once its rows are found, before its span is, as the Python's call
        of `_crossed` read it, problem or none (!1205's re-check)."""

        def unreadable(statement: object) -> str:
            raise RuntimeError("no words")

        crossing = [Shape("m1", Rect(100, 100, 200, 900), "x")]
        own = [Shape("m1", Rect(100, 100, 200, 900), "d")]
        wide = [Shape("m2", Rect(0, 0, 2000, 400), "a")]
        narrow = [Shape("m2", Rect(0, 0, 2000, 300), "a")]
        for kind, clean, problem in (
            (
                statements.Spaced,
                lambda: techniques.unspaced_nets(self.tech, self.apart, [self.spaced]),
                lambda: techniques.unspaced_nets(self.tech, self.near, [self.spaced]),
            ),
            (
                statements.Widened,
                lambda: techniques.narrow_wires(self.tech, wide, [self.widened]),
                lambda: techniques.narrow_wires(self.tech, narrow, [self.widened]),
            ),
            (
                statements.Cleared,
                lambda: self._uncleared(own),
                lambda: self._uncleared(crossing),
            ),
        ):
            with self.subTest(kind.__name__):
                with mock.patch.object(kind, "__str__", unreadable):
                    if kind is statements.Cleared:
                        with self.assertRaisesRegex(RuntimeError, "no words"):
                            clean()
                    else:
                        self.assertEqual(clean(), [])
                    with self.assertRaisesRegex(RuntimeError, "no words"):
                        problem()
                asked: list[object] = []
                original = kind.__str__

                def counted(statement: object, original: Any = original) -> str:
                    asked.append(statement)
                    return original(statement)

                with mock.patch.object(kind, "__str__", counted):
                    found = problem()
                self.assertEqual(len(found), 1)
                self.assertEqual(len(asked), 1)

    def test_a_name_that_isnt_unicode_is_refused_only_where_python_read_it(
        self,
    ) -> None:
        """A layer's or a net's name that holds what UTF-8 doesn't, as
        Python's str may, refuses nothing where the Python only compared it,
        which it equals none of the names a check reads; where the Python
        read it as text, a stated net's shape's layer, which `Tech.is_cut`
        read, it is a UnicodeEncodeError (!1205's review); and a net
        crossing a clearance is written in its words as Python held it."""
        surrogate = "x\ud800"
        off = Shape("m1", Rect(0, 0, 100, 100), surrogate)
        on = Shape("m3", Rect(0, 0, 100, 100), surrogate)
        near = Shape("m2", Rect(0, 450, 2000, 480), surrogate)
        self.assertEqual(
            techniques.unspaced_nets(
                self.tech, [*self.apart, off, on, near], [self.spaced]
            ),
            [],
        )
        wide = [Shape("m2", Rect(0, 0, 2000, 400), "a")]
        narrow = Shape("m2", Rect(0, 1000, 2000, 1100), surrogate)
        cut = Shape("via2", Rect(0, 0, 260, 260), surrogate)
        self.assertEqual(
            techniques.narrow_wires(
                self.tech, [*wide, on, off, narrow, cut], [self.widened]
            ),
            [],
        )
        # A's shape on a layer whose name isn't valid Unicode, whose name the
        # Python's `Tech.is_cut` read: its error, as the Python raised it.
        with self.assertRaises(UnicodeEncodeError):
            techniques.narrow_wires(
                self.tech,
                [*wide, Shape("bad\ud800", Rect(0, 0, 10, 10), "a")],
                [self.widened],
            )
        # Another net's there, which the Python never asked of, refuses
        # nothing.
        self.assertEqual(
            techniques.narrow_wires(
                self.tech,
                [*wide, Shape("bad\ud800", Rect(0, 0, 10, 10), "b")],
                [self.widened],
            ),
            [],
        )
        # A width that its own check refuses raises that, before any name
        # that isn't valid Unicode, which nothing reads as text.
        zero = statements.Widened(("a",), 0, ())
        with self.assertRaisesRegex(ValueError, "a width is a whole number of nm"):
            techniques.narrow_wires(self.tech, [*wide, narrow], [zero])
        own = Shape("m1", Rect(100, 100, 200, 900), "d")
        self.assertEqual(
            self._uncleared([own, on, Shape("m1", Rect(5000, 0, 5010, 10), surrogate)]),
            [],
        )
        # A net crossing a clearance is written in its words as Python held
        # it, sorted among the others by its code points, as the Python's
        # `_crossed` wrote it (!1205's re-check).
        found = self._uncleared(
            [
                own,
                Shape("m1", Rect(0, 0, 10, 10), surrogate),
                Shape("m1", Rect(0, 0, 9, 9), "b"),
            ]
        )
        self.assertEqual(
            found,
            [
                f'clear("r0"): m1 of b and {surrogate} crosses its span, its rows\' '
                "diffusion from x = 0 to 1 um and its rows from y = 0 to 1 um, where "
                "only its own nets' metal may"
            ],
        )

    def test_a_clearances_words_are_read_as_the_python_read_them(self) -> None:
        """Where a clearance's rows are found, its words are its `str`, as
        the Python's call of `_crossed` read them, so that its `__format__`
        is never asked; where they can't be named, as an f-string formats
        them, as the Python's `cleared_rows` wrote them (!1205's re-check)."""

        def unformattable(statement: object, spec: str) -> str:
            raise RuntimeError("no format")

        own = [Shape("m1", Rect(100, 100, 200, 900), "d")]
        with mock.patch.object(statements.Cleared, "__format__", unformattable):
            self.assertEqual(self._uncleared(own), [])
            with self.assertRaisesRegex(RuntimeError, "no format"):
                techniques.uncleared_rows(
                    self.rows,
                    self.box,
                    self.cells,
                    [statements.Cleared(("r9",))],
                    self.devices,
                    ("m1",),
                    own,
                )

    def test_no_clearance_reads_nothing(self) -> None:
        """With no clearance the check reads nothing of its other arguments,
        as the Python returned at once (!1205's review)."""
        anything = cast(Any, Unprintable())
        self.assertEqual(
            techniques.uncleared_rows(
                anything, anything, anything, [], anything, anything, anything
            ),
            [],
        )

    def test_a_deep_input_is_refused_on_a_small_stack(self) -> None:
        """A statement's field, a row's or a list of shapes nested 100,000
        deep, in a thread of a 128 KiB stack: each is refused by its type at
        its first level, as no reader walks a value's depth, where a walk
        once per level would end the process."""
        deep: object = ()
        for _ in range(100_000):
            deep = (deep,)
        anything = cast(Any, deep)
        calls: list[tuple[str, Callable[[], object]]] = [
            (
                "a spacing's a must be a str, not tuple",
                lambda: techniques.unspaced_nets(
                    self.tech, self.near, [statements.Spaced(anything, ("b",), 2)]
                ),
            ),
            (
                "a width's layers must be a str, not tuple",
                lambda: techniques.narrow_wires(
                    self.tech, self.near, [statements.Widened(("a",), 400, anything)]
                ),
            ),
            (
                "a clearance's rows must be a str, not tuple",
                lambda: techniques.uncleared_rows(
                    self.rows,
                    self.box,
                    self.cells,
                    [statements.Cleared(anything)],
                    self.devices,
                    ("m1",),
                ),
            ),
            (
                "shapes must be Shapes, not tuple",
                lambda: techniques.narrow_wires(self.tech, anything, [self.widened]),
            ),
        ]
        outcomes: list[str] = []

        def run() -> None:
            for _, call in calls:
                try:
                    call()
                    outcomes.append("no error")
                except TypeError as error:
                    outcomes.append(str(error))

        size = threading.stack_size(128 * 1024)
        try:
            worker = threading.Thread(target=run)
            worker.start()
            worker.join()
        finally:
            threading.stack_size(size)
        self.assertEqual(len(outcomes), len(calls))
        for (words, _), found in zip(calls, outcomes, strict=True):
            self.assertIn(words, found)

    def test_a_cells_shapes_are_read_as_they_stand(self) -> None:
        """`finish` passes a cell's own `Shapes` (`Cell.shapes`), which each
        check reads as the list of the shapes that it holds; a cell's other
        list, its `Pins`, is no list of shapes."""
        cell = Cell("metal")
        for s in (
            *self.near,
            Shape("m2", Rect(0, 2000, 2000, 2300), "a"),
            Shape("m1", Rect(100, 100, 200, 900), "x"),
            *self.rows,
        ):
            cell.add(s.layer, s.rect, s.net)
        listed = list(cell.shapes)
        checks: list[tuple[str, Callable[[Any], list[Any]]]] = [
            (
                "unspaced_nets",
                lambda shapes: techniques.unspaced_nets(
                    self.tech, shapes, [self.spaced]
                ),
            ),
            (
                "narrow_wires",
                lambda shapes: techniques.narrow_wires(
                    self.tech, shapes, [self.widened]
                ),
            ),
            (
                "uncleared_rows",
                lambda shapes: techniques.uncleared_rows(
                    shapes, self.box, self.cells, [self.cleared], self.devices, ("m1",)
                ),
            ),
            ("bands", lambda shapes: techniques.bands(shapes, self.box)),
            (
                "undummied",
                lambda shapes: techniques.undummied(
                    shapes, self.box, self.cells, self.devices
                ),
            ),
        ]
        for name, check in checks:
            with self.subTest(name):
                found = check(cell.shapes)
                self.assertEqual(found, check(listed))
                if name != "undummied":
                    self.assertTrue(found, "the cell's shapes are read")
        with self.assertRaisesRegex(
            TypeError, "^shapes must be a list or a tuple of Shapes, not Pins$"
        ):
            techniques.narrow_wires(self.tech, cast(Any, cell.pins), [self.widened])

    def test_a_rows_kind_is_its_classes(self) -> None:
        """Each declaration's kind as the statements' checks read it; the
        crate's test holds every class's."""
        for declared, kind in (
            (row("M1", sd="up"), "transistors"),
            (tap("vss"), "taps"),
            (resistors("R1", name="r"), "resistors"),
        ):
            with self.subTest(kind):
                self.assertEqual(techniques.row_kind(declared), kind)


def _ringed() -> tuple[list[Shape], NativeRows]:
    """A row of transistors and a row of taps, rows r0 and r1, and a guard
    ring of vss around them whose bottom tap is in place and whose right
    column of tap lacks its p+ implant."""
    rows = (
        NativeRow(
            row("M1", sd="up", name="r0"),
            Rect(0, 0, 3000, 1000),
            Rect(0, 0, 3000, 1000),
            (),
            None,
        ),
        NativeRow(
            tap("vss", name="r1"),
            Rect(0, 2000, 3000, 2500),
            Rect(0, 2000, 3000, 2500),
            (),
            None,
        ),
    )
    left, right = Rect(-1500, -1500, -1000, 3000), Rect(4000, -1500, 4500, 3000)
    columns = (Shape("tap", left, "vss"), Shape("tap", right, "vss"))
    ring = NativeRing("g", "vss", "ptap", ("r0", "r1"), ("r0",), (left, right), columns)
    shapes = [
        *columns,
        Shape("pplus", left.grown(50)),
        Shape("tap", Rect(-1500, -1500, 4500, -1000), "vss"),
        Shape("pplus", Rect(-1550, -1550, 4550, -950)),
        Shape("m1", left, "vss"),
        Shape("diff", rows[0].active),
    ]
    native = NativeRows(rows, (), {}, (), {}, {}, "", {}, rings=(ring,))
    return shapes, native


class GatesBoundaryTest(unittest.TestCase):
    """The same metal's, the dummy switches' and the guard rings' checks
    take exactly the types that they state, refusing any other with the
    error that names it; ask a statement's words only where a problem names
    it; read a shape's names as text only where the Python did; and give
    back the very objects that they were given (the crate `techniques`'
    `matched_gates`, `dummy_switches` and `rings`)."""

    def setUp(self) -> None:
        tech = _tech("sky130A")
        self.quad = _quad(tech, 0)
        self.devices = testing.pictures(tech.pdk)["quad"][1]
        self.shapes = list(self.quad.shapes)
        self.none = statements.SameMetal(("M1", "M2"), "none")
        self.strap = [Shape("m1", Rect.bounding(s.rect for s in self.shapes), "x")]
        self.switch = circuit_pb2.DummySwitch(dummy="M1", switch="M2", node="t")

    def _covered(self, metal: Any, stated: Any = None) -> list[str]:
        return techniques.covered_gates(
            [self.shapes], metal, [stated or self.none], self.devices
        )

    def test_each_refusal(self) -> None:
        anything = cast(Any, Unprintable())
        shapes, devices = self.shapes, self.devices
        refused: list[tuple[type[Exception], str, Callable[[], object]]] = [
            (
                TypeError,
                "drawings must be a list or a tuple, not Unprintable",
                lambda: techniques.covered_gates(
                    anything, shapes, [self.none], devices
                ),
            ),
            (
                TypeError,
                "drawings' shapes must be Shapes, not Unprintable",
                lambda: techniques.covered_gates(
                    [[anything]], shapes, [self.none], devices
                ),
            ),
            (
                TypeError,
                "metal must be a list or a tuple of Shapes, not generator",
                lambda: self._covered(s for s in shapes),
            ),
            (
                TypeError,
                "statements must be SameMetals, not Unprintable",
                lambda: techniques.covered_gates([shapes], shapes, [anything], devices),
            ),
            (
                TypeError,
                "a same metal's members must be a tuple of strs, not list",
                lambda: self._covered(
                    shapes, statements.SameMetal(cast(Any, ["M1"]), "none")
                ),
            ),
            (
                TypeError,
                "a same metal's coverage must be a str, not Unprintable",
                lambda: self._covered(shapes, statements.SameMetal(("M1",), anything)),
            ),
            (
                TypeError,
                "placed must be None or a dict of str to a tuple of Rects and an int, not Unprintable",
                lambda: techniques.covered_gates(
                    [shapes], shapes, [self.none], devices, anything
                ),
            ),
            (
                OverflowError,
                "placed['X1/M1']'s fingers is 1208925819614629174706176",
                lambda: techniques.covered_gates(
                    [shapes], shapes, [self.none], devices, {"X1/M1": ((), 2**80)}
                ),
            ),
            (
                TypeError,
                "statement must be a SameMetal, not Unprintable",
                lambda: techniques.drawn_gates([shapes], anything, devices),
            ),
            (
                TypeError,
                "statements must be DummySwitches, not Unprintable",
                lambda: techniques.stray_dummy_switches(shapes, [anything], devices),
            ),
            (
                TypeError,
                "native must be a NativeRows, not Unprintable",
                lambda: techniques.unringed(shapes, anything),
            ),
            (
                TypeError,
                "native must be a NativeRows, not Unprintable",
                lambda: techniques.without_columns(shapes, anything),
            ),
            (
                TypeError,
                "shapes must be a list or a tuple of Shapes, not generator",
                lambda: techniques.without_columns(
                    cast(Any, (s for s in shapes)), _ringed()[1]
                ),
            ),
            (
                TypeError,
                "found must be a dict of str to Rects, not Unprintable",
                lambda: techniques.unequal_metal(self.none, anything, shapes),
            ),
        ]
        for error, words, call in refused:
            with self.subTest(words=words):
                with self.assertRaises(error) as raised:
                    call()
                self.assertIn(words, str(raised.exception))

    def test_a_member_that_the_devices_lack_is_pythons_key_error(self) -> None:
        with self.assertRaisesRegex(KeyError, "'MX'"):
            self._covered(self.shapes, statements.SameMetal(("M1", "MX"), "none"))

    def test_the_very_objects_given_are_given_back(self) -> None:
        """`drawn_gates` gives the very `Rect`s of the drawings' shapes, and
        `without_columns` the very shapes given, as the Python did."""
        found = techniques.drawn_gates([self.shapes], self.none, self.devices)
        rects = {id(s.rect) for s in self.shapes}
        self.assertTrue(found["M1"])
        self.assertTrue(all(id(r) in rects for gates in found.values() for r in gates))
        shapes, native = _ringed()
        kept = techniques.without_columns(shapes, native)
        self.assertEqual(len(kept), len(shapes) - 2)
        self.assertTrue(all(any(k is s for s in shapes) for k in kept))

    def test_a_cells_shapes_are_read_as_they_stand(self) -> None:
        """`finish` passes a cell's own `Shapes` (`Cell.shapes`), which each
        check reads as the list of the shapes that it holds."""
        cell = Cell("gates")
        for s in (*self.shapes, *self.strap):
            cell.add(s.layer, s.rect, s.net)
        listed = list(cell.shapes)
        ring_shapes, native = _ringed()
        ringed = Cell("ringed")
        for s in ring_shapes:
            ringed.add(s.layer, s.rect, s.net)
        checks: list[tuple[str, Callable[[Any], object], Any, Any]] = [
            ("covered_gates", lambda s: self._covered(s), cell.shapes, listed),
            (
                "stray_dummy_switches",
                lambda s: techniques.stray_dummy_switches(
                    s, [self.switch], self.devices
                ),
                cell.shapes,
                listed,
            ),
            (
                "unringed",
                lambda s: techniques.unringed(s, native),
                ringed.shapes,
                list(ringed.shapes),
            ),
            (
                "without_columns",
                lambda s: len(techniques.without_columns(s, native)),
                ringed.shapes,
                list(ringed.shapes),
            ),
        ]
        for name, check, view, as_list in checks:
            with self.subTest(name):
                found = check(view)
                self.assertEqual(found, check(as_list))
                self.assertTrue(found, "the cell's shapes are read")

    def test_a_statements_str_is_read_only_where_a_problem_names_it(self) -> None:
        def unreadable(statement: object) -> str:
            raise RuntimeError("no words")

        with mock.patch.object(statements.SameMetal, "__str__", unreadable):
            self.assertEqual(self._covered([]), [])
            with self.assertRaisesRegex(RuntimeError, "no words"):
                self._covered(self.strap)

    def test_a_statements_own_check_is_asked_for_each_drawing(self) -> None:
        """A coverage that the statement's own check refuses raised where
        the Python's `gates` read the statement, once a drawing was read:
        with no drawing, no gates and no refusal."""
        bad = statements.SameMetal(("M1",), "most")
        found = techniques.covered_gates([], [], [bad], self.devices)
        self.assertIn("M1 has 0 of its", found[0])
        with self.assertRaises(ValueError):
            techniques.covered_gates([self.shapes], [], [bad], self.devices)

    def test_a_name_that_isnt_unicode_is_refused_only_where_python_read_it(
        self,
    ) -> None:
        surrogate = "x\ud800"
        odd = Shape("m1", Rect(0, 0, 10, 10), surrogate)
        # A drawing's shapes, which the Python's `gates` read as text.
        with self.assertRaises(UnicodeEncodeError):
            techniques.covered_gates(
                [[*self.shapes, odd]], [], [self.none], self.devices
            )
        # The metal's, read as text where a statement first reads which of
        # it covers gates: not where a statement stops before.
        short = statements.SameMetal(("M1", "M2", "M0"), "none")
        found = techniques.covered_gates([[]], [odd], [short], self.devices)
        self.assertIn("in the cell", found[0])
        with self.assertRaises(UnicodeEncodeError):
            self._covered([odd])
        # Every shape of the dummy switches', which the fingers' recognition
        # read as text.
        with self.assertRaises(UnicodeEncodeError):
            techniques.stray_dummy_switches(
                [*self.shapes, odd], [self.switch], self.devices
            )
        # The rings', compared alone.
        shapes, native = _ringed()
        self.assertEqual(
            techniques.unringed(
                [*shapes, Shape("tap", Rect(0, 0, 1, 1), surrogate)], native
            ),
            techniques.unringed(shapes, native),
        )

    def test_a_name_compared_alone_is_any_str(self) -> None:
        """A statement's member, a placed member's path, and a ring's and a
        row's names and a ring's net, which the Python compared and wrote
        as strs alone, are any str, valid Unicode or not: given back, and
        written, compared and sorted as the Python did; and a name that the
        native rows lack is the KeyError of the very str."""
        odd = "M\ud800"
        self.assertEqual(
            techniques.drawn_gates(
                [], statements.SameMetal((odd,), "none"), self.devices
            ),
            {odd: []},
        )
        with self.assertRaises(KeyError) as raised:
            techniques.covered_gates(
                [], [], [statements.SameMetal(("M1", odd), "none")], self.devices
            )
        self.assertEqual(raised.exception.args, (odd,))
        # A device's name too, compared by the Python's dict alone where no
        # drawing is read, and read as text by `gates` where one is.
        stated = statements.SameMetal((odd,), "none")
        devices = {odd: circuit_pb2.Mosfet()}
        self.assertEqual(techniques.covered_gates([], [], [stated], devices), [])
        self.assertEqual(techniques.drawn_gates([], stated, devices), {odd: []})
        # With a drawing, the statement's own check first, as `gates` read
        # it before the devices, and then the devices' names.
        with self.assertRaisesRegex(ValueError, "name each member"):
            techniques.covered_gates([[]], [], [stated], devices)
        plain = statements.SameMetal(("M1",), "none")
        devices = {"M1": circuit_pb2.Mosfet(), odd: circuit_pb2.Mosfet()}
        self.assertEqual(techniques.covered_gates([], [], [plain], devices), [])
        with self.assertRaises(UnicodeEncodeError):
            techniques.covered_gates([[]], [], [plain], devices)
        with self.assertRaises(UnicodeEncodeError):
            techniques.drawn_gates([[]], plain, devices)
        gate = Rect(0, 0, 10, 10)
        strap = [Shape("m1", Rect(0, 0, 10, 5), "a퟿")]
        for path in ("X1/M\ud800", "X1/M퟿", "X1/M퟿\x00"):
            with self.subTest(path=path):
                stated = statements.SameMetal((path,), "none")
                found = techniques.covered_gates(
                    [], strap, [stated], self.devices, {path: ((gate,), 1)}
                )
                self.assertEqual(
                    found,
                    [f"{stated}: m1 of a퟿ over 50 % of {path}'s gate area"],
                )
        # Equal shares sorted by name, by code point: a surrogate before
        # U+E000.
        stated = statements.SameMetal(("X", "", "\ud800"), "equal")
        found_gates = {
            "X": [Rect(0, 0, 10, 10)],
            "": [Rect(100, 0, 110, 10)],
            "\ud800": [Rect(200, 0, 210, 10)],
        }
        (line,) = techniques.unequal_metal(
            stated, found_gates, [Shape("m1", Rect(0, 0, 10, 10), "a")]
        )
        self.assertTrue(
            line.startswith(
                f"{stated}: m1 over 100 % of X's, 0 % of \ud800's, 0 % of 's"
            ),
            ascii(line),
        )
        shapes, native = _ringed()
        plain = techniques.unringed(shapes, native)
        (ring,) = native.rings
        renamed = dataclasses.replace(
            native, rings=(dataclasses.replace(ring, name=odd),)
        )
        self.assertEqual(
            techniques.unringed(shapes, renamed),
            [p.replace("'g'", repr(odd)) for p in plain],
        )
        net = "v\ud800"
        moved = dataclasses.replace(native, rings=(dataclasses.replace(ring, net=net),))
        on_net = [Shape(s.layer, s.rect, net) if s.net == "vss" else s for s in shapes]
        self.assertEqual(
            techniques.unringed(on_net, moved),
            [p.replace(" on vss:", f" on {net}:") for p in plain],
        )
        # The first ring's missing row before the second's name.
        missing = dataclasses.replace(ring, taps=("r0", "nope"))
        both = dataclasses.replace(
            native, rings=(missing, dataclasses.replace(ring, name=odd))
        )
        with self.assertRaises(KeyError) as raised:
            techniques.unringed(shapes, both)
        self.assertEqual(raised.exception.args, ("nope",))
        lacking = dataclasses.replace(ring, rows=(odd,))
        with self.assertRaises(KeyError) as raised:
            techniques.unringed(shapes, dataclasses.replace(native, rings=(lacking,)))
        self.assertEqual(raised.exception.args, (odd,))

    def test_a_gate_area_is_summed_exactly(self) -> None:
        """A placed gate over the whole range of coordinates, whose area
        passes 128 bits: no metal over it no problem, and a strap its share,
        as Python's ints divide."""
        low, high = -(2**63), 2**63 - 1
        gate = Rect(low, low, high, high)
        stated = statements.SameMetal(("X1/M1",), "none")
        placed = {"X1/M1": ((gate,), 1)}
        self.assertEqual(
            techniques.covered_gates([], [], [stated], self.devices, placed), []
        )
        strap = [Shape("m1", Rect(0, 0, 10, 10), "a")]
        share = 100 / ((high - low) ** 2) * 100
        self.assertEqual(
            techniques.covered_gates([], strap, [stated], self.devices, placed),
            [f"{stated}: m1 of a over {share:.3g} % of X1/M1's gate area"],
        )

    def test_no_rings_read_nothing(self) -> None:
        shapes, native = _ringed()
        bare = dataclasses.replace(native, rings=())
        self.assertEqual(techniques.unringed(cast(Any, Unprintable()), bare), [])

    def test_a_deep_input_is_refused_on_a_small_stack(self) -> None:
        deep: object = ()
        for _ in range(100_000):
            deep = (deep,)
        anything = cast(Any, deep)
        calls: list[tuple[str, Callable[[], object]]] = [
            (
                "a same metal's members must be a str, not tuple",
                lambda: self._covered([], statements.SameMetal(anything, "none")),
            ),
            (
                "drawings' shapes must be Shapes, not tuple",
                lambda: techniques.covered_gates(
                    anything, [], [self.none], self.devices
                ),
            ),
            (
                "shapes must be Shapes, not tuple",
                lambda: techniques.stray_dummy_switches(
                    anything, [self.switch], self.devices
                ),
            ),
        ]
        outcomes: list[str] = []

        def run() -> None:
            for _, call in calls:
                try:
                    call()
                    outcomes.append("no error")
                except TypeError as error:
                    outcomes.append(str(error))

        size = threading.stack_size(128 * 1024)
        try:
            worker = threading.Thread(target=run)
            worker.start()
            worker.join()
        finally:
            threading.stack_size(size)
        for (words, _), found in zip(calls, outcomes, strict=True):
            self.assertIn(words, found)


if __name__ == "__main__":
    rest = fixture_goldens.configured(sys.argv[1:])
    unittest.main(argv=[sys.argv[0], *rest])
