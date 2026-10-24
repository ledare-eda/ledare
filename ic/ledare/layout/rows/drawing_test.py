"""Tests what `draw` does between the stages (`drawing`): the rows stacked
for their channels' tracks (`stack`), the tap rows across the cell, the
channels between the rows, the pins and the columns of ports' twins, the
description, and what it says it drew (`DrawnRows`)."""

from __future__ import annotations

import dataclasses
import unittest
from collections.abc import Mapping, Sequence

from ic.ledare.layout import mos
from ic.ledare.layout.cell import Shape
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.rows import (
    RowsError,
    building,
    drawing,
    generating,
    planning,
    stacking,
    testing,
)
from ic.ledare.layout.rows.building import shifted
from ic.ledare.layout.rows.channels import PackedChannel, Track
from ic.ledare.layout.rows.crossing import Twist
from ic.ledare.layout.rows.dimensions import dimensions
from ic.ledare.layout.rows.plan import Edge, Plan, Reach, Seg, Transistors
from ic.ledare.layout.tech import Tech, TechError
from ic.ledare.pdk import pdk_pb2
from ic.ledare.schematic.schematic import Netlist


def _extent(kind: str, bottom: int, top: int) -> mos.Row:
    """A row of `kind` from `bottom` to `top`, with nothing in it: as much
    of a row as placing the channels and describing the rows look at."""
    return mos.Row(
        shapes=[],
        terminals=[],
        bottom=bottom,
        top=top,
        active=Rect(-500, bottom, 500, top),
        kind=kind,
    )


def _stack(
    tech: Tech, built: Sequence[mos.Row], counts: Mapping[int, int]
) -> list[int]:
    """The offsets that `stack` gives `built`, with `counts[i]` tracks in
    channel i (below row i), and none where it doesn't say."""
    channels = {c: PackedChannel(count=counts.get(c, 0)) for c in range(len(built) + 1)}
    # `stack` needs the planned rows only to count them.
    planned = [planning.TapRow(f"line {i + 1}", "x", "ptap") for i in range(len(built))]
    return drawing.stack(tech, planned, built, channels, dimensions(tech))


class DrawTest(unittest.TestCase):
    def test_a_rule_the_pdk_lacks_is_a_rows_error(self) -> None:
        """Without the well's enclosure of diffusion, the inverter's rows
        can't be stacked: `draw` raises a RowsError that names the rule.
        (The stages raise a TechError, which only `draw` turns into a
        RowsError, so this draws.)"""

        def lacking_rule(rules: pdk_pb2.LayoutRules) -> None:
            kept = [r for r in rules.rules if (r.layer, r.other) != ("nwell", "diff")]
            del rules.rules[:]
            rules.rules.extend(kept)

        lacking = testing.varied("sky130A", change=lacking_rule)
        with self.assertRaisesRegex(
            RowsError, "^sky130A's layout rules don't give the enclosure of diff by "
        ) as raised:
            testing.draw(
                lacking, testing.INVERTER, testing.inverter(lacking.pdk), ["a"]
            )
        self.assertIsInstance(raised.exception.__cause__, TechError)

    def test_a_transistor_that_cant_be_drawn_is_a_rows_error(self) -> None:
        """Fingers too narrow for contacts on gf180mcuD: `mos` raises a
        MosError, which the generator, which draws the rows first, turns
        into a RowsError, as `draw` does."""
        tech = testing.tech("gf180mcuD")
        core = tech.pdk.device_class("core")
        netlist = Netlist()
        netlist.add("MN", core.nmos(w=300, l=280), d="d", g="g", s="vss", b="vss")
        with self.assertRaisesRegex(
            RowsError, "^fingers 300 nm wide are too narrow for contacts on gf180mcuD"
        ) as raised:
            testing.draw(tech, "MN\ntap vss", testing.devices(netlist), [])
        self.assertIsInstance(raised.exception.__cause__, mos.MosError)

    def test_taps_are_checked_again_once_the_rows_are_placed(self) -> None:
        """Each of five tall NMOS rows has the tap below them, so they are
        routed and placed; but then the upper rows are further from it than
        the PDK allows."""
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                core = tech.pdk.device_class("core")
                netlist = Netlist()
                for i in range(5):
                    mosfet = core.nmos(w=5000, l=core.min_length_nm)
                    netlist.add(f"M{i}", mosfet, d=f"d{i}", g="g", s="vss", b="vss")
                with self.assertRaisesRegex(
                    RowsError,
                    rf'^line \d: the nearest `tap\("vss"\)` row is [\d.]+ um away; {name} '
                    r"allows [\d.]+ um\. Add a tap row nearer\.$",
                ):
                    testing.draw(
                        tech,
                        "M0\nM1\nM2\nM3\nM4\ntap vss",
                        testing.devices(netlist),
                        [],
                    )

    def test_a_devices_fingers_are_counted_in_every_row(self) -> None:
        tech = testing.tech("sky130A")
        devices = testing.nmos(tech.pdk, ("M1", "d", "g", "vss", 2))
        drawn = testing.draw(tech, "M1\nM1\ntap vss", devices, [])
        self.assertEqual(drawn.fingers, {"M1": 2})


class TapRowsTest(unittest.TestCase):
    def test_tap_rows_reach_across_the_rows_and_the_columns(self) -> None:
        """Once the rows are placed, each tap row is drawn again as far as
        the transistors' diffusion and the columns reach."""
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                ports = ["i1", "i2", "o1", "o2", "bias", "vss"]
                drawn = testing.draw(tech, testing.PAIR, testing.pair(tech.pdk), ports)
                reach = [s.rect for s in drawn.shapes if s.layer in ("diff", "m3")]
                left, right = min(r.x0 for r in reach), max(r.x1 for r in reach)
                (tap,) = [s.rect for s in drawn.shapes if s.layer == "tap"]
                self.assertLessEqual(tap.x0, left)
                self.assertGreaterEqual(tap.x1, right)

    def test_tap_rows_are_placed_as_they_would_be_however_wide(self) -> None:
        """The rows are stacked with tap rows 1 um wide from x = 0, and
        the taps drawn again across the cell where they were placed: had
        they been drawn across it to begin with, the rows would be placed
        alike."""
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                ports = ["a", "y", "vdd", "vss"]
                planned, routes = testing.routes(
                    tech, testing.INVERTER, testing.inverter(tech.pdk), ports
                )
                wide = [
                    mos.tap_row(tech, row.kind, row.net, -5000, 7000)
                    if isinstance(row, planning.TapRow)
                    else r
                    for row, r in zip(planned, routes.built)
                ]
                routing = dimensions(tech)
                self.assertEqual(
                    drawing.stack(tech, planned, wide, routes.channels, routing),
                    drawing.stack(
                        tech, planned, routes.built, routes.channels, routing
                    ),
                )

    def _widened(
        self, tech: Tech, columns: dict[Seg, list[int]]
    ) -> tuple[list[mos.Row], list[mos.Row], list[int]]:
        """The inverter's rows placed, as drawn upright and with their tap
        rows drawn again for `columns`, and their offsets."""
        planned, _ = testing.planned(testing.INVERTER, testing.inverter(tech.pdk))
        upright = building.upright(tech, planned)
        # Any offsets do: the taps are drawn again across, not up.
        offsets = [0, 2000, 5000, 8000]
        placed = [shifted(r, 0, dy) for r, dy in zip(upright, offsets)]
        before = list(placed)
        drawing._widen_taps(tech, planned, placed, offsets, columns, dimensions(tech))
        return before, placed, offsets

    def test_tap_rows_are_drawn_again_as_far_as_the_columns_reach(self) -> None:
        """Columns further out than the diffusion: each tap row reaches
        the far edges of the outermost columns, where it was, and its rail
        too; the transistor rows are as they were."""
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                half = dimensions(tech).column // 2
                columns = {Seg("a"): [-3000], Seg("y"): [2500, 0]}
                before, placed, offsets = self._widened(tech, columns)
                for i in (0, 3):
                    tap = placed[i]
                    self.assertEqual(
                        (tap.kind, tap.net), (before[i].kind, before[i].net)
                    )
                    self.assertEqual(
                        tap.active,
                        Rect(
                            -3000 - half, offsets[i], 2500 + half, before[i].active.y1
                        ),
                    )
                    assert tap.rail is not None
                    self.assertLessEqual(tap.rail.x0, tap.active.x0)
                    self.assertGreaterEqual(tap.rail.x1, tap.active.x1)
                    self.assertEqual(
                        (tap.bottom, tap.top), (before[i].bottom, before[i].top)
                    )
                for i in (1, 2):
                    self.assertIs(placed[i], before[i])

    def test_a_narrow_cell_is_widened_to_the_taps_first_drawn(self) -> None:
        """The inverter's transistors and its column on the axis end less
        than 1 um right of it: the taps reach from the transistors' left
        edge to x = 1 um, as far as they were first drawn."""
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                before, placed, _ = self._widened(tech, {Seg("a"): [0]})
                left = min(before[i].active.x0 for i in (1, 2))
                for i in (0, 3):
                    self.assertEqual(
                        (placed[i].active.x0, placed[i].active.x1), (left, 1000)
                    )


class StackTest(unittest.TestCase):
    def test_the_gap_between_rows_holds_their_channel(self) -> None:
        """The bottom row stays where it is, and each row above is on the
        grid, far enough above the one below for the channel's tracks
        between them, with a margin to each row."""
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                ports = ["a", "y", "vdd", "vss"]
                rows, routes = testing.routes(
                    tech, testing.INVERTER, testing.inverter(tech.pdk), ports
                )
                routing = dimensions(tech)
                offsets = drawing.stack(
                    tech, rows, routes.built, routes.channels, routing
                )
                self.assertEqual(offsets[0], 0)
                for i in range(1, len(rows)):
                    below, above = routes.built[i - 1], routes.built[i]
                    gap = offsets[i] + above.bottom - offsets[i - 1] - below.top
                    count = routes.channels[i].count
                    need = 2 * routing.margin + (count - 1) * routing.pitch
                    self.assertEqual(offsets[i] % tech.grid, 0)
                    self.assertGreaterEqual(gap, need if count else 0)

    def test_a_channel_is_as_tall_as_its_tracks_need(self) -> None:
        """With nothing else between them, two rows are as far apart as the
        tracks of the channel between them need, with a margin from each
        row to the track nearest it, whatever their own coordinates; with
        no tracks, they meet."""
        for name in testing.PDKS:
            tech = testing.tech(name)
            routing = dimensions(tech)
            active = Rect(-500, 0, 500, 1000)
            below = mos.Row([], [], bottom=-300, top=1200, active=active, kind="nmos")
            above = mos.Row([], [], bottom=-400, top=1100, active=active, kind="nmos")
            for count in range(4):
                with self.subTest(name, count=count):
                    offsets = _stack(tech, [below, above], {1: count})
                    self.assertEqual(offsets[0], 0)
                    need = 2 * routing.margin + (count - 1) * routing.pitch
                    self.assertEqual(
                        offsets[1] + above.bottom - below.top,
                        tech.snap_up(need) if count else 0,
                    )

    def test_stacked_rows_keep_the_rules_of_their_implants_and_wells(self) -> None:
        """Real rows, routed and stacked, two wells apart and NMOS rows
        between them: each row's diffusion is in its implant, past it by
        the enclosure, and the implants meet without overlapping from the
        bottom to the top; the other implant keeps off the gates' poly as
        far as the rule (on GF180MCU); and the wells enclose the diffusion
        in them, keep their space from that outside them, and from each
        other."""
        picture = "tap vdd\nMP\nMN\ntap vss\nMP2\ntap vdd"
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                devices = testing.inverter(tech.pdk)
                devices["MP2"] = devices["MP"]
                rows, routes = testing.routes(tech, picture, devices, [])
                offsets = drawing.stack(
                    tech, rows, routes.built, routes.channels, dimensions(tech)
                )
                placed = [shifted(r, 0, dy) for r, dy in zip(routes.built, offsets)]
                shapes = stacking.implants_and_wells(tech, placed)
                implants = sorted(
                    (s for s in shapes if s.layer != "nwell"), key=lambda s: s.rect.y0
                )
                for below, above in zip(implants, implants[1:]):
                    self.assertNotEqual(below.layer, above.layer)
                    self.assertEqual(below.rect.y1, above.rect.y0)
                wells = [s.rect for s in shapes if s.layer == "nwell"]
                self.assertEqual(len(wells), 2)
                self.assertGreaterEqual(wells[1].y0 - wells[0].y1, tech.space("nwell"))
                rule = tech.rules.mos.implant_gate_poly_nm
                for r in placed:
                    layer = "tap" if r.kind.endswith("tap") else "diff"
                    implant = "nplus" if r.kind in ("nmos", "ntap") else "pplus"
                    enclosed = r.active.grown(tech.enclosure(implant, layer).sides)
                    self.assertTrue(
                        any(
                            s.layer == implant and s.rect.contains(enclosed)
                            for s in shapes
                        )
                    )
                    if planning.in_well(r.kind):
                        enclosed = r.active.grown(tech.enclosure("nwell", layer).sides)
                        self.assertTrue(any(w.contains(enclosed) for w in wells))
                    else:
                        space = tech.space("nwell", layer)
                        for w in wells:
                            self.assertGreaterEqual(
                                max(w.y0 - r.active.y1, r.active.y0 - w.y1), space
                            )
                    if not rule:
                        continue
                    others = [s.rect for s in implants if s.layer != implant]
                    for poly in [s.rect for s in r.shapes if s.layer == "poly"]:
                        # Up to the rule from the diffusion, or to the
                        # poly's end, edges included, if it ends nearer.
                        top = min(poly.y1 + tech.grid, r.active.y1 + rule)
                        bottom = max(poly.y0 - tech.grid, r.active.y0 - rule)
                        for other in others:
                            self.assertTrue(other.y0 >= top or other.y1 <= bottom)


class ChannelsTest(unittest.TestCase):
    def test_a_channel_between_rows_is_centred_in_their_gap(self) -> None:
        """A gap wider than the tracks need: they are in its middle, to
        the grid."""
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                routing = dimensions(tech)
                placed = [_extent("nmos", -500, 1000), _extent("nmos", 4005, 5000)]
                channel = PackedChannel(count=2)
                drawing.place_channels(tech, {1: channel}, placed, routing)
                lowest, highest = channel.y0, channel.y0 + routing.pitch
                self.assertEqual(channel.y0 % tech.grid, 0)
                self.assertLess(abs((lowest - 1000) - (4005 - highest)), 2 * tech.grid)

    def test_channels_below_and_above_the_rows_keep_a_margin_from_them(
        self,
    ) -> None:
        """The track nearest the bottom row, below it, and the one nearest
        the top row, above it, are a margin from it."""
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                routing = dimensions(tech)
                placed = [_extent("nmos", -500, 1000), _extent("nmos", 4000, 5000)]
                below, above = PackedChannel(count=3), PackedChannel(count=2)
                drawing.place_channels(tech, {0: below, 2: above}, placed, routing)
                self.assertEqual(below.y0 + 2 * routing.pitch, -500 - routing.margin)
                self.assertEqual(above.y0, 5000 + routing.margin)


class PinsTest(unittest.TestCase):
    def test_pins_reach_from_the_bottom_of_the_cell_to_its_top(self) -> None:
        """Of all that is drawn, the implants and wells too."""
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                ports = ["a", "y", "vdd", "vss"]
                drawn = testing.draw(
                    tech, testing.INVERTER, testing.inverter(tech.pdk), ports
                )
                bbox = Rect.bounding(s.rect for s in drawn.shapes)
                self.assertEqual(drawn.bbox, bbox)
                for pin in drawn.pins:
                    self.assertEqual((pin.rect.y0, pin.rect.y1), (bbox.y0, bbox.y1))

    def test_shapes_reach_as_their_segments_say_on_each_column(self) -> None:
        """q is split, with a column each side, and b has two: each of the
        segments asked for has a shape on "m3", as wide as a column, which
        `draw` makes a port's pin: b's from the bottom of the cell to its
        top ("full"), q's left one from its column's lowest "m3" as wired
        (a via's pad, below the column's own end) to the top ("top"), and
        its right one from the bottom to its column's highest "m3"
        ("bottom"). a has a column but isn't asked for."""
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                routing = dimensions(tech)
                columns = {
                    Seg("a"): [100],
                    Seg("b"): [-500, 500],
                    Seg("q", "L"): [-2000],
                    Seg("q", "R"): [2000],
                }
                bbox = Rect(-3000, -1000, 3000, 9000)
                wired = [
                    Shape("m3", Rect.centered(-2000, 3500, routing.column, 3000), "q"),
                    Shape("m3", Rect.centered(-2000, 2000, 400, 400), "q"),
                    Shape("m3", Rect.centered(2000, 4500, routing.column, 3000), "q"),
                    # Another net's, across q's right column.
                    Shape("m3", Rect.centered(2000, 7000, 600, 600), "a"),
                ]
                segments: dict[Seg, Reach] = {
                    Seg("q", "L"): "top",
                    Seg("q", "R"): "bottom",
                    Seg("b"): "full",
                }
                pins = drawing._reaching(segments, columns, wired, bbox, routing)

                def pin(net: str, x: int, y0: int, y1: int) -> Shape:
                    left = x - routing.column // 2
                    return Shape("m3", Rect(left, y0, left + routing.column, y1), net)

                self.assertCountEqual(
                    pins,
                    [
                        pin("q", -2000, 1800, 9000),
                        pin("q", 2000, -1000, 6000),
                        pin("b", -500, -1000, 9000),
                        pin("b", 500, -1000, 9000),
                    ],
                )

    def test_a_port_that_crosses_its_image_has_one_pin(self) -> None:
        """q and qb, a latch's outputs, cross the axis: each has one pin,
        q's on its left column and qb's on its right, mirror images, over
        the whole height of the cell. Their other columns reach only from
        the channel between the rows to the crossing above them."""
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                core = tech.pdk.device_class("core")
                n = core.nmos(w=1000, l=core.min_length_nm)
                p = core.pmos(w=2000, l=core.min_length_nm)
                netlist = Netlist()
                netlist.add("M1", n, d="q", g="qb", s="vss", b="vss")
                netlist.add("M2", n, d="qb", g="q", s="vss", b="vss")
                netlist.add("M3", p, d="q", g="qb", s="vdd", b="vdd")
                netlist.add("M4", p, d="qb", g="q", s="vdd", b="vdd")
                devices = testing.devices(netlist)
                picture = "tap vdd\nM3 | M4\nM1 | M2\ntap vss"
                drawn = testing.draw(tech, picture, devices, ["q", "qb", "vdd", "vss"])
                bbox = drawn.bbox
                (q,) = [pin.rect for pin in drawn.pins if pin.net == "q"]
                (qb,) = [pin.rect for pin in drawn.pins if pin.net == "qb"]
                self.assertLess(q.x1, 0)
                self.assertEqual((q.y0, q.y1), (bbox.y0, bbox.y1))
                self.assertEqual(qb, Rect(-q.x1, q.y0, -q.x0, q.y1))
                for net, sign in (("q", 1), ("qb", -1)):
                    # The column on the other side: its tallest "m3".
                    other = max(
                        (
                            s.rect
                            for s in drawn.shapes
                            if s.net == net and s.layer == "m3" and sign * s.rect.x0 > 0
                        ),
                        key=lambda r: r.height,
                    )
                    self.assertGreater(other.y0, bbox.y0)
                    self.assertLess(other.y1, bbox.y1)

    def test_a_port_that_crosses_its_image_has_two_pins_under_both(
        self,
    ) -> None:
        """The latch's q and qb with pins="both": each has a pin on both its
        columns, mirror images of qb's, each over the whole height of the
        cell; or, reaching the top, each from its column's lowest end."""
        for name in testing.PDKS:
            for reach in ("full", "top"):
                with self.subTest(name, reach=reach):
                    tech = testing.tech(name)
                    core = tech.pdk.device_class("core")
                    n = core.nmos(w=1000, l=core.min_length_nm)
                    p = core.pmos(w=2000, l=core.min_length_nm)
                    netlist = Netlist()
                    netlist.add("M1", n, d="q", g="qb", s="vss", b="vss")
                    netlist.add("M2", n, d="qb", g="q", s="vss", b="vss")
                    netlist.add("M3", p, d="q", g="qb", s="vdd", b="vdd")
                    netlist.add("M4", p, d="qb", g="q", s="vdd", b="vdd")
                    devices = testing.devices(netlist)
                    ports = ["q", "qb", "vdd", "vss"]
                    picture = "tap vdd\nM3 | M4\nM1 | M2\ntap vss"
                    plan = generating.generate(tech, picture, devices, ports)
                    plan = plan.crossing("q", pins="both")
                    plan = plan.port("q", reach=reach).port("qb", reach=reach)
                    edges: dict[str, Edge] = (
                        {"q": "top", "qb": "top"} if reach == "top" else {}
                    )
                    drawn = drawing.draw(
                        tech, Plan(placement=plan), devices, ports, edges
                    )
                    bbox = drawn.bbox
                    q = sorted(
                        (p.rect for p in drawn.pins if p.net == "q"), key=lambda r: r.x0
                    )
                    qb = sorted(
                        (p.rect for p in drawn.pins if p.net == "qb"),
                        key=lambda r: r.x0,
                    )
                    self.assertEqual(len(q), 2)
                    self.assertEqual(
                        sorted(Rect(-r.x1, r.y0, -r.x0, r.y1) for r in q),
                        sorted(qb),
                    )
                    for r in q + qb:
                        self.assertEqual(r.y1, bbox.y1)
                        self.assertEqual(r.y0 == bbox.y0, reach == "full")

    def test_a_ports_twin_reaches_as_its_pin(self) -> None:
        """out's pin reaches the top, and x, its twin, has a column that is
        its mirror image, though x has no pin."""
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                devices = testing.mirror_load(tech.pdk)
                ports = ["inp", "inn", "out", "bias", "vdd", "vss"]
                plan = generating.generate(tech, testing.MIRROR_LOAD, devices, ports)
                plan = plan.port("out", reach="top")
                drawn = drawing.draw(
                    tech, Plan(placement=plan), devices, ports, {"out": "top"}
                )
                (out,) = [pin.rect for pin in drawn.pins if pin.net == "out"]
                self.assertEqual(out.y1, drawn.bbox.y1)
                self.assertGreater(out.y0, drawn.bbox.y0)
                x = Rect(-out.x1, out.y0, -out.x0, out.y1)
                self.assertIn(Shape("m3", x, "x"), drawn.shapes)
                self.assertEqual(drawn.reach[Seg("x")], "top")
                self.assertNotIn(Seg("x"), drawn.full)

    def test_a_ports_twin_has_a_column_over_the_whole_height_too(self) -> None:
        """out is a port, and x its twin: x's column is the mirror image of
        out's pin, over the whole height of the cell too, though x isn't a
        port and has no pin. If out isn't a port, neither column is."""
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                devices = testing.mirror_load(tech.pdk)
                ports = ["inp", "inn", "out", "bias", "vdd", "vss"]
                drawn = testing.draw(tech, testing.MIRROR_LOAD, devices, ports)
                self.assertEqual({pin.net for pin in drawn.pins}, set(ports))
                (out,) = [pin.rect for pin in drawn.pins if pin.net == "out"]
                self.assertEqual((out.y0, out.y1), (drawn.bbox.y0, drawn.bbox.y1))
                x = Rect(-out.x1, out.y0, -out.x0, out.y1)
                self.assertIn(Shape("m3", x, "x"), drawn.shapes)
                ports.remove("out")
                drawn = testing.draw(tech, testing.MIRROR_LOAD, devices, ports)
                self.assertEqual(
                    [
                        s
                        for s in drawn.shapes
                        if s.net in ("x", "out") and s.rect.height == drawn.bbox.height
                    ],
                    [],
                )


class DrawnRowsTest(unittest.TestCase):
    """What `draw` says it drew, where."""

    def test_the_plan_and_the_bbox_are_what_was_drawn(self) -> None:
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                picture, devices, ports = testing.pictures(tech.pdk)["quad"]
                plan = generating.generate(tech, picture, devices, ports)
                drawn = drawing.draw(tech, Plan(placement=plan), devices, ports)
                self.assertIs(drawn.plan.placement, plan)
                self.assertEqual(
                    drawn.bbox, Rect.bounding(s.rect for s in drawn.shapes)
                )

    def test_full_columns_of_ports_are_their_pins(self) -> None:
        """The segments in `full` that are ports' have pins at their
        columns' x, of a port that crosses its image the pinned side's
        only; the others in `full` are ports' twins, over the whole height
        too."""
        for name in testing.PDKS:
            for picture in ("quad", "mirror_load", "pair"):
                with self.subTest(name, picture=picture):
                    tech = testing.tech(name)
                    text, devices, ports = testing.pictures(tech.pdk)[picture]
                    drawn = testing.draw(tech, text, devices, ports)
                    pins = sorted((pin.net, pin.rect.cx) for pin in drawn.pins)
                    full = sorted(
                        (s.net, x)
                        for s in drawn.full
                        if s.net in ports
                        for x in drawn.columns[s]
                    )
                    self.assertEqual(pins, full)
                    for s in drawn.full:
                        for x in drawn.columns[s]:
                            half = dimensions(tech).column // 2
                            rect = Rect(
                                x - half, drawn.bbox.y0, x + half, drawn.bbox.y1
                            )
                            self.assertIn(Shape("m3", rect, s.net), drawn.shapes)
                    if picture == "quad":
                        self.assertNotIn(Seg("o1", "R"), drawn.full)
                        self.assertIn(Seg("o1", "L"), drawn.full)
                    if picture == "mirror_load":
                        self.assertIn(Seg("x"), drawn.full)

    def test_tracks_are_the_centres_of_the_plans_segments_tracks(self) -> None:
        """Each track's y, by channel from the top and segment, is the
        centre of an "m2" shape of its net, on one of its channel's
        indices; the crossings' tracks are in their channel's indices, but
        not in `tracks`."""
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                routing = dimensions(tech)
                picture, devices, ports = testing.pictures(tech.pdk)["quad"]
                drawn = testing.draw(tech, picture, devices, ports)
                m2 = {(s.net, s.rect.cy) for s in drawn.shapes if s.layer == "m2"}
                listed = {
                    (k, s)
                    for k, channel in enumerate(drawn.plan.placement.channels)
                    for band in channel.bands
                    for s in band
                }
                self.assertEqual(set(drawn.tracks), listed)
                for (k, s), y in drawn.tracks.items():
                    self.assertIn((s.net, y), m2)
                    self.assertIn(y, drawn.channels[k])
                self.assertEqual(
                    len(drawn.channels), len(drawn.plan.placement.channels)
                )
                # Two crossings of four tracks each above channel 0's other
                # tracks, a pitch apart.
                ys = drawn.channels[0]
                self.assertEqual(len(ys), 8)
                self.assertEqual(
                    [b - a for a, b in zip(ys, ys[1:])], [routing.pitch] * 7
                )
                self.assertEqual(
                    [y for (k, _), y in drawn.tracks.items() if k == 0], []
                )

    def test_a_segments_columns_are_named_by_its_net_and_part(self) -> None:
        tech = testing.tech("sky130A")
        picture, devices, ports = testing.pictures(tech.pdk)["quad"]
        drawn = testing.draw(tech, picture, devices, ports)
        self.assertEqual(drawn.column("o1", "L"), drawn.columns[Seg("o1", "L")])
        self.assertEqual(drawn.column("vdd"), drawn.columns[Seg("vdd")])
        with self.assertRaisesRegex(KeyError, r"name o1\(L\) or o1\(R\)"):
            drawn.column("o1")
        with self.assertRaisesRegex(KeyError, "nothing has no column"):
            drawn.column("nothing")


class DescriptionTest(unittest.TestCase):
    def test_the_rows_are_described_from_the_top(self) -> None:
        """The rows from the top, with the nets of each channel's tracks
        between them from its top track down, those on one track in
        alphabetical order, and both nets of a crossing on each of its four
        tracks; no line for a channel without tracks. Then the columns, in
        order, with their x in um and the edge that each reaches if it
        reaches only one, and the nets that aren't mirrored, with the twins
        among them."""
        tech = testing.tech("sky130A")
        planned, _ = testing.planned(testing.PAIR, testing.pair(tech.pdk))
        tail = planned[1]
        assert isinstance(tail, planning.MosRow)
        tail.up = False
        placed = [
            _extent("ptap", 0, 300),
            _extent("nmos", 1000, 2000),
            _extent("nmos", 3000, 4000),
        ]
        channels = {
            0: PackedChannel([Track(Seg("bias"), 0, 100, 0)], count=1),
            1: PackedChannel(),
            2: PackedChannel(
                [
                    Track(Seg("t"), 0, 100, 0),
                    Track(Seg("i2", "R"), 500, 600, 1),
                    Track(Seg("i1", "L"), -600, -500, 1),
                ],
                count=2,
            ),
            3: PackedChannel(
                [Track(Seg("bias"), 0, 100, 0)],
                count=5,
                twists=[Twist("o1", "o2", 1, 3)],
            ),
        }
        columns = {
            Seg("vss"): [-1500, 1500],
            Seg("o1", "R"): [2250],
            Seg("bias"): [0],
            Seg("o1", "L"): [-2250],
        }
        reach: dict[Seg, Reach] = {
            Seg("vss"): "full",
            Seg("o1", "L"): "top",
            Seg("bias"): "bottom",
        }
        description = drawing._describe(
            planned, placed, channels, columns, reach, {"y", "x"}, {}
        )
        crossing = " | ".join(["o1(X) o2(X)"] * 4)
        self.assertEqual(
            description.splitlines(),
            [
                f"    tracks: {crossing} | bias",
                "nmos M1x2 | mirrored (sources and drains up)",
                "    tracks: i1(L) i2(R) | t",
                "nmos M0x1 | mirrored (sources and drains down)",
                "ptap vss",
                "    tracks: bias",
                "column bias at x = 0 um, reaching the bottom edge",
                "column o1(L) at x = -2.25 um, reaching the top edge",
                "column o1(R) at x = 2.25 um",
                "column vss at x = -1.5, 1.5 um",
                "not mirrored: x, y",
            ],
        )
        description = drawing._describe(
            planned,
            placed,
            channels,
            columns,
            reach,
            {"x", "y", "z"},
            {"x": "z", "z": "x"},
        )
        self.assertEqual(
            description.splitlines()[-1], "not mirrored: x, y, z; twins: x and z"
        )
        description = drawing._describe(
            planned, placed, channels, columns, reach, set(), {}
        )
        self.assertEqual(description.splitlines()[-1], "column vss at x = -1.5, 1.5 um")

    def test_a_row_is_described_by_its_groups_from_the_left(self) -> None:
        """The current mirror's row: M1's finger, then M2's two."""
        tech = testing.tech("sky130A")
        planned, _ = testing.planned(testing.MIRROR, testing.mirror(tech.pdk))
        placed = [_extent("ptap", 0, 300), _extent("nmos", 1000, 2000)]
        self.assertEqual(
            drawing._describe(planned, placed, {}, {}, {}, set(), {}).splitlines(),
            ["nmos M1x1 M2x2 (sources and drains up)", "ptap vss"],
        )

    def test_a_rows_dummies_are_described_after_its_groups(self) -> None:
        """At each end of a row that isn't mirrored, as at each end of a
        mirrored one; one dummy or more."""
        tech = testing.tech("sky130A")
        planned, _ = testing.planned(testing.MIRROR, testing.mirror(tech.pdk))
        placed = [_extent("ptap", 0, 300), _extent("nmos", 1000, 2000)]
        row = planned[1]
        assert isinstance(row, planning.MosRow)
        lines = []
        for count in (1, 2):
            row.dummies = count
            lines.append(
                drawing._describe(planned, placed, {}, {}, {}, set(), {}).splitlines()[
                    0
                ]
            )
        self.assertEqual(
            lines,
            [
                "nmos M1x1 M2x2, a dummy at each end (sources and drains up)",
                "nmos M1x1 M2x2, 2 dummies at each end (sources and drains up)",
            ],
        )
        pair, _ = testing.planned(testing.PAIR, testing.pair(tech.pdk))
        row = pair[2]
        assert isinstance(row, planning.MosRow)
        row.dummies = 1
        placed = [
            _extent("ptap", 0, 300),
            _extent("nmos", 1000, 2000),
            _extent("nmos", 3000, 4000),
        ]
        self.assertEqual(
            drawing._describe(pair, placed, {}, {}, {}, set(), {}).splitlines()[0],
            "nmos M1x2 | mirrored, a dummy at each end (sources and drains up)",
        )


class DummiesTest(unittest.TestCase):
    """The dummies that rows draw, as `DrawnRows` reports them."""

    def test_dummies_of_one_size_on_one_set_of_nets_are_one(self) -> None:
        """The quad's rows with a dummy at each end: the tail's row ends on
        vss, its bulk, at both ends, which its dummies' terminals are all
        on, two fingers of one MOSFET; the pair's rows on t, the two rows'
        four dummies' gates on vss; and the loads' row on their drains, o1
        and o2, as each load puts vdd, its source and bulk, at the axis,
        whose diffusion they share there, rather than at the row's end.
        Each of its row's size."""
        tech = testing.tech("gf180mcuD")
        picture, devices, ports = testing.pictures(tech.pdk)["quad"]
        rows = [
            dataclasses.replace(r, dummies=1) if isinstance(r, Transistors) else r
            for r in testing.rows_of(picture)
        ]
        drawn = drawing.draw(
            tech,
            Plan(placement=generating._complete_rows(tech, rows, devices, ports)),
            devices,
            ports,
        )
        found = {
            (m.d, m.g, m.s, m.b, m.finger_width_nm, m.length_nm): m.fingers
            for m in drawn.dummies
        }
        l = devices["M0"].length_nm
        self.assertEqual(
            found,
            {
                ("o1", "vdd", "o1", "vdd", 1000, l): 1,
                ("o2", "vdd", "o2", "vdd", 1000, l): 1,
                ("t", "vss", "t", "vss", 1000, 2 * l): 4,
                ("vss", "vss", "vss", "vss", 1000, l): 2,
            },
        )
        self.assertEqual(
            drawn.fingers,
            drawing.draw(
                tech,
                Plan(placement=generating.generate(tech, picture, devices, ports)),
                devices,
                ports,
            ).fingers,
        )
        self.assertEqual(len(drawing.gathered([*drawn.dummies, *drawn.dummies])), 4)
        self.assertEqual(
            [m.fingers for m in drawing.gathered([*drawn.dummies, *drawn.dummies])],
            [2 * m.fingers for m in drawn.dummies],
        )

    def test_how_far_the_dummies_are_from_the_end_fingers(self) -> None:
        """A dummy shares the end finger's outer region as a neighbouring
        group on another gate would: at the row's pitch where their heads
        allow it, and as far apart as two such groups are where a head
        reaches past its gates. On gf180mcuD a head never does, nor on
        sky130A over the pair's 300 nm gates; at sky130A's 150 nm, a head
        reaches 90 nm past one gate, so the inverter's one-finger rows have
        their dummies 390 nm from the end finger with one at each end and
        300 nm with two, whose head spans both, against the 280 nm between
        a group's own gates; and the mirror's are 390 nm from M1's one
        finger and 300 nm from M2's two."""
        cases = {
            ("gf180mcuD", "inverter", 1): [[520, 520], [520, 520]],
            ("gf180mcuD", "mirror", 1): [[520, 520, 520, 520]],
            ("sky130A", "pair", 1): [[280] * 5, [280] * 3],
            ("sky130A", "inverter", 1): [[390, 390], [390, 390]],
            ("sky130A", "inverter", 2): [[280, 300, 300, 280]] * 2,
            ("sky130A", "mirror", 1): [[390, 280, 280, 300]],
        }
        for (name, picture_name, count), gaps in cases.items():
            with self.subTest(name, picture=picture_name, dummies=count):
                tech = testing.tech(name)
                picture, devices, ports = testing.pictures(tech.pdk)[picture_name]
                rows = [
                    dataclasses.replace(r, dummies=count)
                    if isinstance(r, Transistors)
                    else r
                    for r in testing.rows_of(picture)
                ]
                plan = generating._complete_rows(tech, rows, devices, ports)
                drawn = drawing.draw(tech, Plan(placement=plan), devices, ports)
                self.assertEqual(_gaps(drawn.shapes), gaps)


def _gaps(shapes: Sequence[Shape]) -> list[list[int]]:
    """The space between each two neighbouring gates of each row, from the
    top down, in nm: between their channels, which in each of these rows
    are of one width."""
    rows: dict[tuple[int, int], list[Rect]] = {}
    for s in shapes:
        if s.layer == "diff" and not s.net:
            rows.setdefault((s.rect.y0, s.rect.y1), []).append(s.rect)
    gaps: list[list[int]] = []
    for key in sorted(rows, reverse=True):
        channels = sorted(rows[key], key=lambda r: r.x0)
        gaps.append([b.x0 - a.x1 for a, b in zip(channels, channels[1:])])
    return gaps


if __name__ == "__main__":
    unittest.main()
