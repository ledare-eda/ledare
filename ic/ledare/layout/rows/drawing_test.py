"""Tests what `draw` does between the stages (`drawing`): the ports' check,
the ways of turning the rows it tries, the tap rows across the cell, the
channels between the rows, the pins and the columns of ports' twins, and
the description."""

from __future__ import annotations

import unittest

from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout import mos, rows
from ic.ledare.layout.cell import Shape
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.rows import RowsError, drawing, planning, stacking, testing
from ic.ledare.layout.rows.building import shifted
from ic.ledare.layout.rows.channels import Channel, Track
from ic.ledare.layout.rows.crossing import Twist
from ic.ledare.layout.rows.dimensions import dimensions
from ic.ledare.layout.rows.routing import Routes
from ic.ledare.layout.tech import Tech, TechError
from ic.ledare.pdk import pdk as pdk_lib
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


def _first(picture: testing.Picture, ways: list[tuple[bool, ...]]) -> Routes:
    """`picture`'s rows routed by `_first_routed`, trying `ways`."""
    return drawing._first_routed(
        picture.tech,
        picture.rows,
        picture.upright,
        ways,
        picture.image,
        picture.ports,
        picture.lost,
        picture.twins,
        dimensions(picture.tech),
    )


def _on_sub(pdk: pdk_lib.Pdk) -> dict[str, circuit_pb2.Mosfet]:
    """An NMOS transistor whose bulk, sub, is none of its other nets."""
    core = pdk.device_class("core")
    netlist = Netlist()
    mosfet = core.nmos(w=1000, l=core.min_length_nm)
    netlist.add("MN", mosfet, d="y", g="a", s="vss", b="sub")
    return testing.devices(netlist)


class PortsTest(unittest.TestCase):
    def test_ports_on_any_transistor_or_tap_are_in_the_rows(self) -> None:
        """The pair's sources, drains and gates, on either side of the
        axis (M2's only on the right), and its tap's net; and a bulk net
        that is on no transistor's other terminals, with its tap row."""
        tech = testing.tech("sky130A")
        planned, _ = testing.planned(testing.PAIR, testing.pair(tech.pdk))
        drawing._check_ports(planned, ["i1", "i2", "o1", "o2", "t", "bias", "vss"])
        planned, _ = testing.planned("MN\ntap sub", _on_sub(tech.pdk))
        drawing._check_ports(planned, ["sub"])

    def test_a_port_on_no_transistor_or_tap_is_an_error(self) -> None:
        """Nor is a net that is only a bulk without its tap row."""
        tech = testing.tech("sky130A")
        planned, _ = testing.planned("MN", _on_sub(tech.pdk))
        for port in ("q", "sub"):
            with self.subTest(port):
                with self.assertRaisesRegex(
                    RowsError,
                    f"^port {port} is not on any transistor or tap in the rows$",
                ):
                    drawing._check_ports(planned, ["a", port])

    def test_a_missing_tap_is_named_before_a_port_on_its_bulk(self) -> None:
        """A port that is only the bulk of transistors without their tap
        row is in no row either: the error names the tap that is missing.
        (`draw` decides which check comes first, so this draws.)"""
        tech = testing.tech("sky130A")
        with self.assertRaisesRegex(
            RowsError, "line 1: no `tap sub` row reaches these NMOS transistors' bulk"
        ):
            rows.draw(tech, "MN", _on_sub(tech.pdk), ["sub"])


class WaysTest(unittest.TestCase):
    def test_the_rows_are_turned_the_first_way_that_routes(self) -> None:
        """Of the ways it is given, in their order: not the first, whose
        straps cross, and not the cheapest of the others."""
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                ports = ["a", "b", "d", "f", "vdd", "vss"]
                picture = testing.Picture(
                    tech, testing.TURNED, testing.turned(tech.pdk), ports
                )
                cheapest = picture.ways[0]
                self.assertIn("cross each other's tracks", picture.error(cheapest))
                routes = _first(picture, [cheapest, (False, False), (True, True)])
                mos_rows = [r for r in picture.rows if isinstance(r, planning.MosRow)]
                self.assertEqual([r.up for r in mos_rows], [False, False])
                # The transistor rows' sources and drains down, turned over.
                for i, row in enumerate(picture.rows):
                    if isinstance(row, planning.MosRow):
                        self.assertEqual(
                            routes.built[i].top, -picture.upright[i].bottom
                        )

    def test_rows_that_route_no_way_are_an_error_naming_the_first_ways(
        self,
    ) -> None:
        """Every way of turning the rows is tried: the error is the first
        way's, whichever that is."""
        tech = testing.tech("sky130A")
        picture = testing.Picture(tech, testing.STUCK, testing.stuck(tech.pdk))
        for order in (picture.ways, picture.ways[::-1]):
            with self.subTest(first=order[0]):
                with self.assertRaises(RowsError) as raised:
                    _first(picture, order)
                self.assertEqual(
                    str(raised.exception),
                    f"{picture.error(order[0])}, however the rows are turned; try "
                    "another order of rows or of the transistors in them",
                )

    def test_only_the_cheapest_ways_are_tried(self) -> None:
        """Of more than 256 ways, cheapest first, only the first 256 are
        tried: one past them that would route isn't, and the error says
        how many were. Of 256, all are."""
        tech = testing.tech("sky130A")
        ports = ["a", "b", "d", "f", "vdd", "vss"]
        picture = testing.Picture(tech, testing.TURNED, testing.turned(tech.pdk), ports)
        cheapest = picture.ways[0]
        with self.assertRaises(RowsError) as raised:
            _first(picture, [cheapest] * drawing._TRIES + [(True, True)])
        self.assertEqual(
            str(raised.exception),
            f"{picture.error(cheapest)}, in the {drawing._TRIES} ways of turning the "
            "rows that join nets in the fewest places; try another order of rows or "
            "of the transistors in them",
        )
        with self.assertRaises(RowsError) as raised:
            _first(picture, [cheapest] * drawing._TRIES)
        self.assertIn(", however the rows are turned;", str(raised.exception))

    def test_every_way_of_turning_eight_rows_is_tried(self) -> None:
        """Enough ways are tried for any picture of up to eight rows of
        transistors: of 2 ** 8, the last routes if all the others fail."""
        tech = testing.tech("sky130A")
        picture = testing.Picture(tech, testing.TURNED, testing.turned(tech.pdk))
        cheapest = picture.ways[0]
        _first(picture, [cheapest] * (2**8 - 1) + [(False, False)])
        mos_rows = [r for r in picture.rows if isinstance(r, planning.MosRow)]
        self.assertEqual([r.up for r in mos_rows], [False, False])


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
            rows.draw(lacking, testing.INVERTER, testing.inverter(lacking.pdk), ["a"])
        self.assertIsInstance(raised.exception.__cause__, TechError)

    def test_a_transistor_that_cant_be_drawn_is_a_rows_error(self) -> None:
        """Fingers too narrow for contacts on gf180mcuD: `mos` raises a
        MosError, which `draw` turns into a RowsError."""
        tech = testing.tech("gf180mcuD")
        core = tech.pdk.device_class("core")
        netlist = Netlist()
        netlist.add("MN", core.nmos(w=300, l=280), d="d", g="g", s="vss", b="vss")
        with self.assertRaisesRegex(
            RowsError, "^fingers 300 nm wide are too narrow for contacts on gf180mcuD"
        ) as raised:
            rows.draw(tech, "MN\ntap vss", testing.devices(netlist), [])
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
                    rf"^line \d: the nearest `tap vss` row is [\d.]+ um away; {name} "
                    r"allows [\d.]+ um\. Add a tap row nearer\.$",
                ):
                    rows.draw(
                        tech,
                        "M0\nM1\nM2\nM3\nM4\ntap vss",
                        testing.devices(netlist),
                        [],
                    )

    def test_a_devices_fingers_are_counted_in_every_row(self) -> None:
        tech = testing.tech("sky130A")
        devices = testing.nmos(tech.pdk, ("M1", "d", "g", "vss", 2))
        drawn = rows.draw(tech, "M1\nM1\ntap vss", devices, [])
        self.assertEqual(drawn.fingers, {"M1": 2})


class TapRowsTest(unittest.TestCase):
    def test_tap_rows_reach_across_the_rows_and_the_columns(self) -> None:
        """Once the rows are placed, each tap row is drawn again as far as
        the transistors' diffusion and the columns reach."""
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                ports = ["i1", "i2", "o1", "o2", "bias", "vss"]
                drawn = rows.draw(tech, testing.PAIR, testing.pair(tech.pdk), ports)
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
                    stacking.stack(tech, planned, wide, routes.channels, routing),
                    stacking.stack(
                        tech, planned, routes.built, routes.channels, routing
                    ),
                )

    def _widened(
        self, tech: Tech, columns: dict[tuple[str, str], list[int]]
    ) -> tuple[list[mos.Row], list[mos.Row], list[int]]:
        """The inverter's rows placed, as drawn upright and with their tap
        rows drawn again for `columns`, and their offsets."""
        planned, _ = testing.planned(testing.INVERTER, testing.inverter(tech.pdk))
        upright = testing.upright(tech, planned)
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
                columns = {("a", ""): [-3000], ("y", ""): [2500, 0]}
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
                before, placed, _ = self._widened(tech, {("a", ""): [0]})
                left = min(before[i].active.x0 for i in (1, 2))
                for i in (0, 3):
                    self.assertEqual(
                        (placed[i].active.x0, placed[i].active.x1), (left, 1000)
                    )


class ChannelsTest(unittest.TestCase):
    def test_a_channel_between_rows_is_centred_in_their_gap(self) -> None:
        """A gap wider than the tracks need: they are in its middle, to
        the grid."""
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                routing = dimensions(tech)
                placed = [_extent("nmos", -500, 1000), _extent("nmos", 4005, 5000)]
                channel = Channel(count=2)
                drawing._place_channels(tech, {1: channel}, placed, routing)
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
                below, above = Channel(count=3), Channel(count=2)
                drawing._place_channels(tech, {0: below, 2: above}, placed, routing)
                self.assertEqual(below.y0 + 2 * routing.pitch, -500 - routing.margin)
                self.assertEqual(above.y0, 5000 + routing.margin)


class PinsTest(unittest.TestCase):
    def test_pins_reach_from_the_bottom_of_the_cell_to_its_top(self) -> None:
        """Of all that is drawn, the implants and wells too."""
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                ports = ["a", "y", "vdd", "vss"]
                drawn = rows.draw(
                    tech, testing.INVERTER, testing.inverter(tech.pdk), ports
                )
                bbox = Rect.bounding(s.rect for s in drawn.shapes)
                self.assertEqual(drawn.bbox, bbox)
                for pin in drawn.pins:
                    self.assertEqual((pin.rect.y0, pin.rect.y1), (bbox.y0, bbox.y1))

    def test_full_height_shapes_are_on_each_of_a_segments_columns(
        self,
    ) -> None:
        """q is split, with a column each side, and b has two: each of the
        segments asked for has a shape on "m3", as wide as a column, from
        the bottom of the cell to its top, which `draw` makes a port's
        pin. a has a column but isn't asked for."""
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                routing = dimensions(tech)
                columns = {
                    ("a", ""): [100],
                    ("b", ""): [-500, 500],
                    ("q", "L"): [-2000],
                    ("q", "R"): [2000],
                }
                bbox = Rect(-3000, -1000, 3000, 9000)
                segments = [("q", "L"), ("q", "R"), ("b", "")]
                pins = drawing._full_height(segments, columns, bbox, routing)

                def pin(net: str, x: int) -> Shape:
                    left = x - routing.column // 2
                    return Shape(
                        "m3", Rect(left, -1000, left + routing.column, 9000), net
                    )

                self.assertCountEqual(
                    pins,
                    [pin("q", -2000), pin("q", 2000), pin("b", -500), pin("b", 500)],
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
                drawn = rows.draw(tech, picture, devices, ["q", "qb", "vdd", "vss"])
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

    def test_a_ports_twin_has_a_column_over_the_whole_height_too(self) -> None:
        """out is a port, and x its twin: x's column is the mirror image of
        out's pin, over the whole height of the cell too, though x isn't a
        port and has no pin. If out isn't a port, neither column is."""
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                devices = testing.mirror_load(tech.pdk)
                ports = ["inp", "inn", "out", "bias", "vdd", "vss"]
                drawn = rows.draw(tech, testing.MIRROR_LOAD, devices, ports)
                self.assertEqual({pin.net for pin in drawn.pins}, set(ports))
                (out,) = [pin.rect for pin in drawn.pins if pin.net == "out"]
                self.assertEqual((out.y0, out.y1), (drawn.bbox.y0, drawn.bbox.y1))
                x = Rect(-out.x1, out.y0, -out.x0, out.y1)
                self.assertIn(Shape("m3", x, "x"), drawn.shapes)
                ports.remove("out")
                drawn = rows.draw(tech, testing.MIRROR_LOAD, devices, ports)
                self.assertEqual(
                    [
                        s
                        for s in drawn.shapes
                        if s.net in ("x", "out") and s.rect.height == drawn.bbox.height
                    ],
                    [],
                )


class DescriptionTest(unittest.TestCase):
    def test_the_rows_are_described_from_the_top(self) -> None:
        """The rows from the top, with the nets of each channel's tracks
        between them from its top track down, those on one track in
        alphabetical order, and both nets of a crossing on each of its four
        tracks; no line for a channel without tracks. Then the columns, in
        order, with their x in um, and the nets that aren't mirrored, with
        the twins among them."""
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
            0: Channel([Track(("bias", ""), 0, 100, 0)], count=1),
            1: Channel(),
            2: Channel(
                [
                    Track(("t", ""), 0, 100, 0),
                    Track(("i2", "R"), 500, 600, 1),
                    Track(("i1", "L"), -600, -500, 1),
                ],
                count=2,
            ),
            3: Channel(
                [Track(("bias", ""), 0, 100, 0)],
                count=5,
                twists=[Twist("o1", "o2", 1, 3)],
            ),
        }
        columns = {
            ("vss", ""): [-1500, 1500],
            ("o1", "R"): [2250],
            ("bias", ""): [0],
            ("o1", "L"): [-2250],
        }
        description = drawing._describe(
            planned, placed, channels, columns, {"y", "x"}, {}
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
                "column bias at x = 0 um",
                "column o1(L) at x = -2.25 um",
                "column o1(R) at x = 2.25 um",
                "column vss at x = -1.5, 1.5 um",
                "not mirrored: x, y",
            ],
        )
        description = drawing._describe(
            planned, placed, channels, columns, {"x", "y", "z"}, {"x": "z", "z": "x"}
        )
        self.assertEqual(
            description.splitlines()[-1], "not mirrored: x, y, z; twins: x and z"
        )
        description = drawing._describe(planned, placed, channels, columns, set(), {})
        self.assertEqual(description.splitlines()[-1], "column vss at x = -1.5, 1.5 um")

    def test_a_row_is_described_by_its_groups_from_the_left(self) -> None:
        """The current mirror's row: M1's finger, then M2's two."""
        tech = testing.tech("sky130A")
        planned, _ = testing.planned(testing.MIRROR, testing.mirror(tech.pdk))
        placed = [_extent("ptap", 0, 300), _extent("nmos", 1000, 2000)]
        self.assertEqual(
            drawing._describe(planned, placed, {}, {}, set(), {}).splitlines(),
            ["nmos M1x1 M2x2 (sources and drains up)", "ptap vss"],
        )


if __name__ == "__main__":
    unittest.main()
