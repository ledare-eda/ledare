"""Tests the checks of native rows' techniques from the drawn cell
(`techniques`): the dummies at the rows' ends, on rows placed with them
and without, against their declarations and against others that state
other dummies, and on shapes changed to break it; that `Layout.finish`
runs that check; what a shield's check reads as a column; and that a
schematic's dummy switches stand beside their switches, in rows that put
them there and in rows that don't, on shapes changed to break it, and
that `Layout.finish` runs that check."""

from __future__ import annotations

import dataclasses
import functools
import unittest

from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout import fingers, techniques
from ic.ledare.layout.cell import Shape
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.layout import (
    Layout,
    LayoutError,
    NativeRows,
    frame,
    resistors,
    row,
    tap,
)
from ic.ledare.layout.routing.pictures import dummy_switch_cases
from ic.ledare.layout.rows import testing
from ic.ledare.layout.rows.declarations import CellRow, Taps, Transistors
from ic.ledare.layout.signoff.tap_distance_testing import fixture_pdk
from ic.ledare.layout.tech import Tech
from ic.ledare.pdk.pdk import Pdk
from ic.ledare.schematic.intents import ParasiticSymmetry, Symmetric
from ic.ledare.schematic.parts import Part
from ic.ledare.schematic.schematic import Netlist, ground, inout, supply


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
            dataclasses.replace(s, rect=s.rect.moved(-2000, 0))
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
        rows = [
            dataclasses.replace(r, sd="up", dummies=1)
            if isinstance(r, Transistors)
            else r
            for r in testing.rows_of(testing.pictures(pdk)["quad"][0])
        ]
        layout = Layout(block, pdk)
        layout.place_rows(*rows)
        self.assertEqual(sum(m.fingers for m in layout.dummies), 8)
        self.assertEqual(len(layout.dummies), 4)
        with self.assertRaisesRegex(LayoutError, "port .* has no pin") as raised:
            layout.finish()
        self.assertNotRegex(str(raised.exception), "at its (left|right) end")
        layout = Layout(block, pdk)
        native = layout.place_rows(*rows)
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
        first = (
            resistors("R0", name="resistor0"),
            row("M0", name="device0", sd="up"),
            tap("vss", name="ground0"),
        )
        second = (
            resistors("R1", name="resistor1"),
            tap("vss", name="ground1"),
            row("M1", name="device1", sd="up"),
        )
        for framed in (False, True):
            layout = Layout(block, pdk)
            if framed:
                native = layout.place_frames(
                    frame("first", *first), frame("second", *second), align="top"
                )
            else:
                native = layout.place_rows(*first, *second)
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
    its node (`stray_dummy_switches`), on dummy_switch_cases.py's switch:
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
                layout = Layout(dummy_switch_cases.switch(pdk), pdk)
                dummy_switch_cases.place(layout)
                self.assertEqual(self.stray(layout), [])

    def test_a_dummy_switch_of_two_fingers_beside_its_switch(self) -> None:
        """MD1's two fingers, one beside M1's and the other beside that,
        across y: one group, beside the switch."""
        for name in testing.PDKS:
            with self.subTest(pdk=name):
                pdk = _tech(name).pdk
                layout = Layout(dummy_switch_cases.switch(pdk, fingers=4), pdk)
                dummy_switch_cases.place(layout)
                self.assertEqual(self.stray(layout), [])

    def test_a_dummy_switch_in_a_row_of_its_own(self) -> None:
        """MD1 in a row of its own, M1 in another: finish refuses it, the
        rows unrouted, for that as for the pins."""
        pdk = _tech("sky130A").pdk
        layout = Layout(dummy_switch_cases.switch(pdk), pdk)
        layout.place_rows(
            row("MD1", name="dummy", sd="down"),
            tap("vss", name="vss"),
            row("M1", name="switch", sd="up"),
        )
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
        block = dummy_switch_cases.switch(pdk, fingers=4)
        layout = Layout(block, pdk)
        layout.place_rows(
            row("MD1 M1", name="upper", sd="down"),
            tap("vss", name="vss"),
            row("MD1 M1", name="lower", sd="up"),
        )
        self.assertEqual(self.stray(layout), [])
        layout = Layout(block, pdk)
        layout.place_rows(
            row("MD1 M1", name="upper", sd="down"),
            tap("vss", name="vss"),
            row("MD1", name="lower", sd="up"),
        )
        (problem,) = self.stray(layout)
        self.assertIn("its finger at (", problem)

    def test_shapes_changed_to_break_it(self) -> None:
        """With a gap across the diffusion that MD1 shares with M1, MD1's
        finger is beside none of M1's; without its finger, MD1 has none in
        the cell."""
        pdk = _tech("gf180mcuD").pdk
        layout = Layout(dummy_switch_cases.switch(pdk), pdk)
        dummy_switch_cases.place(layout)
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
        layout = Layout(dummy_switch_cases.switch(pdk), pdk)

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


class ColumnsTest(unittest.TestCase):
    """What a shield's check reads as a column: a vertical strip of a net's
    metal, taller than a via's pad sized to the layer's minimum area, or
    joining two vias however short."""

    def test_a_wire_between_two_vias_is_a_column_however_short(self) -> None:
        # On sky130A an m3 wire between two vias' pads, as short as m3's
        # minimum area lets it be with them, is shorter than one via3 pad
        # sized to that area alone (on gf180mcuD two cuts and their spacing
        # are taller than that).
        tech = testing.tech("sky130A")
        tallest = techniques._pad_height(tech, "m3")
        cut, width = tech.cut("via2").size_nm, tech.width("m3")
        margin = tech.enclosure("m3", "via2").sides
        top = tallest - tech.grid
        cuts = [
            Shape("via2", Rect(0, y, cut, y + cut), "a")
            for y in (margin, top - margin - cut)
        ]
        self.assertGreater(cuts[1].rect.y0, cuts[0].rect.y1)
        strip = Shape("m3", Rect(0, 0, width, top), "a")
        self.assertEqual(
            techniques._columns(tech, [strip, *cuts], "m3"), [("a", [strip.rect])]
        )
        # One via's: a pad, not a column.
        self.assertEqual(techniques._columns(tech, [strip, cuts[0]], "m3"), [])
        # Two cuts at one height, as of a stack, aren't one above the other,
        # though one reaches higher than the other.
        low = cuts[0].rect
        stacked = Shape("via3", Rect(low.x0, low.y0, low.x1 + 20, low.y1 + 20), "a")
        self.assertEqual(techniques._columns(tech, [strip, cuts[0], stacked], "m3"), [])
        # Another net's cuts don't make it one.
        other = [dataclasses.replace(c, net="b") for c in cuts]
        self.assertEqual(techniques._columns(tech, [strip, *other], "m3"), [])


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
        self.assertTrue(techniques._array_pad(tech, "m2", box.grown(120), cuts))
        self.assertFalse(techniques._array_pad(tech, "m2", box.grown(130), cuts))


if __name__ == "__main__":
    unittest.main()
