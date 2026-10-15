"""Tests `draw` end to end, without DRC or LVS: rows drawn from pictures on
the real PDKs connect as their nets say, symmetric pictures are drawn as
mirror images except where nets cross the axis, and pictures that can't be
laid out are errors that say why."""

from __future__ import annotations

import unittest
from collections.abc import Collection

from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout import connectivity, rows
from ic.ledare.layout.cell import Shape
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.rows import RowsError, testing
from ic.ledare.layout.rows.dimensions import dimensions
from ic.ledare.layout.tech import Tech
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.schematic.schematic import Netlist


def _tallest(shapes: Collection[Shape], net: str) -> Rect:
    """The tallest "m3" shape of `net`: its column."""
    return max(
        (s.rect for s in shapes if s.layer == "m3" and s.net == net),
        key=lambda r: r.height,
    )


class DrawTest(unittest.TestCase):
    """Rows drawn on the real PDKs connect as their nets say."""

    def _draw(
        self,
        tech: Tech,
        picture: str,
        devices: dict[str, circuit_pb2.Mosfet],
        ports: list[str],
    ) -> rows.Rows:
        drawn = rows.draw(tech, picture, devices, ports)
        self.assertEqual(connectivity.check(drawn.shapes, tech), [])
        self.assertEqual(
            drawn.fingers, {n: m.fingers * m.multiplier for n, m in devices.items()}
        )
        self.assertEqual(drawn.bbox, Rect.bounding(s.rect for s in drawn.shapes))
        # Pins on full height "m3" columns, of every port.
        self.assertEqual({pin.net for pin in drawn.pins}, set(ports))
        for pin in drawn.pins:
            self.assertEqual(pin.layer, "m3")
            self.assertEqual((pin.rect.y0, pin.rect.y1), (drawn.bbox.y0, drawn.bbox.y1))
            self.assertIn(Shape("m3", pin.rect, pin.net), drawn.shapes)
        return drawn

    def test_inverter(self) -> None:
        for name in testing.PDKS:
            with self.subTest(name):
                tech = Tech(pdk_lib.load(name))
                drawn = self._draw(
                    tech,
                    testing.INVERTER,
                    testing.inverter(tech.pdk),
                    ["a", "y", "vdd", "vss"],
                )
                lines = drawn.description.splitlines()
                self.assertEqual(
                    lines[:7],
                    [
                        "ntap vdd",
                        "    tracks: y",
                        "pmos MPx1 (sources and drains up)",
                        "    tracks: a",
                        "nmos MNx1 (sources and drains down)",
                        "    tracks: y",
                        "ptap vss",
                    ],
                )
                self.assertEqual(
                    [line.split(" at ")[0] for line in lines[7:]],
                    ["column a", "column vdd", "column vss", "column y"],
                )

    def test_pins_only_for_ports(self) -> None:
        tech = Tech(pdk_lib.load("sky130A"))
        drawn = self._draw(tech, testing.INVERTER, testing.inverter(tech.pdk), ["a"])
        self.assertEqual([pin.net for pin in drawn.pins], ["a"])

    def test_symmetric_pair_is_its_own_mirror_image(self) -> None:
        for name in testing.PDKS:
            with self.subTest(name):
                tech = Tech(pdk_lib.load(name))
                ports = ["i1", "i2", "o1", "o2", "bias", "vss"]
                drawn = self._draw(tech, testing.PAIR, testing.pair(tech.pdk), ports)
                shapes = set(drawn.shapes)
                mirrored = {
                    testing.mirrored(s, testing.PAIR_IMAGE) for s in drawn.shapes
                }
                self.assertEqual(shapes - mirrored, set())
                pins = {Shape(p.layer, p.rect, p.net) for p in drawn.pins}
                self.assertEqual(
                    {testing.mirrored(p, testing.PAIR_IMAGE) for p in pins}, pins
                )
                self.assertIn("nmos M1x2 | mirrored", drawn.description)
                self.assertIn("nmos M0x1 | mirrored", drawn.description)

    def test_a_mirrored_load_mirrors_shapes_not_nets(self) -> None:
        """A current-mirror load as mirror images: its gates are x on both
        sides, so x and out have no images, but the transistors are mirror
        images all the same. x and out are twins, so their columns are too,
        x's over the whole height of the cell as out's pin is, and with them
        every column: the inputs have the same beside them on both
        sides."""
        for name in testing.PDKS:
            with self.subTest(name):
                tech = Tech(pdk_lib.load(name))
                ports = ["inp", "inn", "out", "bias", "vdd", "vss"]
                devices = testing.mirror_load(tech.pdk)
                drawn = self._draw(tech, testing.MIRROR_LOAD, devices, ports)
                self.assertIn(
                    "not mirrored: out, x; twins: out and x", drawn.description
                )
                transistors = {
                    s.rect for s in drawn.shapes if s.layer in ("diff", "poly")
                }
                self.assertEqual(
                    {Rect(-r.x1, r.y0, -r.x0, r.y1) for r in transistors},
                    transistors,
                )
                columns = {s.rect for s in drawn.shapes if s.layer == "m3"}
                self.assertEqual(
                    {Rect(-r.x1, r.y0, -r.x0, r.y1) for r in columns}, columns
                )
                x = _tallest(drawn.shapes, "x")
                out = _tallest(drawn.shapes, "out")
                self.assertEqual(x, Rect(-out.x1, out.y0, -out.x0, out.y1))
                self.assertEqual((x.y0, x.y1), (drawn.bbox.y0, drawn.bbox.y1))

    def _symmetric_but_the_crossings(
        self,
        tech: Tech,
        drawn: rows.Rows,
        image: dict[str, str],
        pairs: list[tuple[str, str]],
    ) -> None:
        """`drawn`'s shapes are mirror images, with nets mapped by `image`,
        but near the axis, where each of the `pairs` of nets, mirror images
        on both sides of the axis, cross it above the rows, all on "m2".
        There, each pair's crossing turned half a turn about its middle,
        with its nets swapped, is its own image, and its lowest and highest
        tracks, next to what is below and above them, are mirror images."""
        routing = dimensions(tech)
        # A crossing's nets change tracks `routing.jog` from the axis, and
        # their tracks end clear of each other's steps; their columns are
        # at least `routing.twist` from it.
        near = routing.jog + routing.track // 2 + routing.track_space
        for line in drawn.description.splitlines():
            label, _, xs = line.removeprefix("column ").partition(" at x = ")
            if line.startswith("column ") and label.endswith(("(L)", "(R)")):
                for x in xs.removesuffix(" um").split(", "):
                    self.assertGreaterEqual(abs(float(x)), routing.twist / 1000)
        outside, inside = testing.split(drawn.shapes, near)
        self.assertEqual({testing.mirrored(s, image) for s in outside}, outside)
        odd = inside - {testing.mirrored(s, image) for s in inside}
        self.assertTrue(odd)
        nets = {net for pair in pairs for net in pair}
        for s in odd:
            self.assertIn(s.net, nets)
            self.assertEqual(s.layer, "m2")
        for pair in pairs:
            mine = {s for s in odd if s.net in pair}
            low = min(s.rect.y0 for s in mine)
            high = max(s.rect.y1 for s in mine)
            crossings = {
                s
                for s in inside
                if s.net in pair and s.rect.y1 > low and s.rect.y0 < high
            }
            self.assertEqual({s.layer for s in crossings}, {"m2"})
            swap = {pair[0]: pair[1], pair[1]: pair[0]}
            turned = {
                Shape(
                    s.layer,
                    Rect(
                        -s.rect.x1,
                        low + high - s.rect.y1,
                        -s.rect.x0,
                        low + high - s.rect.y0,
                    ),
                    swap[s.net],
                )
                for s in crossings
            }
            self.assertEqual(turned, crossings)
            for y in (low + routing.track // 2, high - routing.track // 2):
                along = testing.along(crossings, y)
                self.assertEqual(
                    {
                        swap[net]: [(-x1, -x0) for x0, x1 in reversed(spans)]
                        for net, spans in along.items()
                    },
                    along,
                )

    def test_a_latch_is_symmetric_but_where_its_outputs_cross(self) -> None:
        """q and qb are mirror images, each on both sides of the axis: each
        side of each is routed apart, to a column on that side, and the
        columns are joined across the axis in a channel above the rows,
        where q and qb cross on four tracks, the only place where the
        shapes aren't mirror images."""
        for name in testing.PDKS:
            with self.subTest(name):
                tech = Tech(pdk_lib.load(name))
                core = tech.pdk.device_class("core")
                l = core.min_length_nm
                netlist = Netlist()
                for device, d, g in (("M1", "q", "qb"), ("M2", "qb", "q")):
                    nmos = core.nmos(w=1000, l=l)
                    netlist.add(device, nmos, d=d, g=g, s="vss", b="vss")
                for device, d, g in (("M3", "q", "qb"), ("M4", "qb", "q")):
                    pmos = core.pmos(w=2000, l=l)
                    netlist.add(device, pmos, d=d, g=g, s="vdd", b="vdd")
                picture = "tap vdd\nM3 | M4\nM1 | M2\ntap vss"
                ports = ["q", "qb", "vdd", "vss"]
                drawn = self._draw(tech, picture, testing.devices(netlist), ports)
                self.assertEqual(
                    drawn.description.splitlines()[0],
                    "    tracks: " + " | ".join(["q(X) qb(X)"] * 4),
                )
                self._symmetric_but_the_crossings(
                    tech, drawn, {"q": "qb", "qb": "q"}, [("q", "qb")]
                )

    def test_a_strongarm_is_symmetric_but_where_its_outputs_cross(self) -> None:
        """ic/blocks/strongarm's picture, whose outputs are its latch's."""
        image = {"outp": "outn", "x": "y", "inp": "inn"}
        image |= {b: a for a, b in image.items()}
        for name in testing.PDKS:
            with self.subTest(name):
                tech = Tech(pdk_lib.load(name))
                core = tech.pdk.device_class("core")
                l = core.min_length_nm
                netlist = Netlist()
                n, p = core.nmos, core.pmos
                for device, mosfet, d, g, s in (
                    ("M0", n(w=4000, l=l, fingers=2), "tail", "clk", "vss"),
                    ("M1", n(w=2000, l=2 * l, multiplier=2), "x", "inp", "tail"),
                    ("M2", n(w=2000, l=2 * l, multiplier=2), "y", "inn", "tail"),
                    ("M3", n(w=1000, l=l), "outn", "outp", "x"),
                    ("M4", n(w=1000, l=l), "outp", "outn", "y"),
                    ("M5", p(w=1000, l=l), "outn", "outp", "vdd"),
                    ("M6", p(w=1000, l=l), "outp", "outn", "vdd"),
                    ("M7", p(w=1000, l=l), "outn", "clk", "vdd"),
                    ("M8", p(w=1000, l=l), "outp", "clk", "vdd"),
                    ("M9", p(w=1000, l=l), "x", "clk", "vdd"),
                    ("M10", p(w=1000, l=l), "y", "clk", "vdd"),
                ):
                    bulk = "vss" if mosfet.polarity == circuit_pb2.NMOS else "vdd"
                    netlist.add(device, mosfet, d=d, g=g, s=s, b=bulk)
                picture = (
                    "tap vdd\nM7 M5 | M6 M8\nM9 | M10\nM3 | M4\nM1 | M2\nM0 | M0\n"
                    "tap vss"
                )
                ports = ["clk", "inp", "inn", "outp", "outn", "vdd", "vss"]
                drawn = self._draw(tech, picture, testing.devices(netlist), ports)
                self._symmetric_but_the_crossings(
                    tech, drawn, image, [("outn", "outp")]
                )

    def test_a_side_of_a_crossing_net_only_in_the_crossing_channel(self) -> None:
        """A cross-coupled pair in one row, with its outputs' transistors:
        q and qb are on both sides of the axis, and on one side only in
        the channel above the row, where their straps rise to tracks below
        those where they cross."""
        for name in testing.PDKS:
            with self.subTest(name):
                tech = Tech(pdk_lib.load(name))
                core = tech.pdk.device_class("core")
                netlist = Netlist()
                for device, d, g in (
                    ("M1", "q", "qb"),
                    ("M2", "qb", "q"),
                    ("M3", "o1", "q"),
                    ("M4", "o2", "qb"),
                ):
                    netlist.add(
                        device,
                        core.nmos(w=1000, l=core.min_length_nm),
                        d=d,
                        g=g,
                        s="vss",
                        b="vss",
                    )
                picture = "M3 M1 | M2 M4\ntap vss"
                drawn = self._draw(
                    tech, picture, testing.devices(netlist), ["o1", "o2"]
                )
                for column in ("q(L)", "q(R)", "qb(L)", "qb(R)"):
                    self.assertIn(f"column {column} at", drawn.description)
                tracks = drawn.description.splitlines()[0].split(" | ")
                self.assertEqual(len(tracks), 6)
                self.assertNotIn("(X)", tracks[4] + tracks[5])
                image = {"q": "qb", "qb": "q", "o1": "o2", "o2": "o1"}
                self._symmetric_but_the_crossings(tech, drawn, image, [("q", "qb")])

    def test_pairs_cross_one_above_the_other(self) -> None:
        """A cross-coupled quad, whose gates and drains both cross the axis:
        the two pairs cross above the rows, on four tracks each, the
        drains' above the gates'."""
        for name in testing.PDKS:
            with self.subTest(name):
                tech = Tech(pdk_lib.load(name))
                core = tech.pdk.device_class("core")
                l = core.min_length_nm
                netlist = Netlist()
                pair = core.nmos(w=2000, l=2 * l, fingers=2, multiplier=4)
                for device, d, g in (("M1", "o1", "i1"), ("M2", "o2", "i2")):
                    netlist.add(device, pair, d=d, g=g, s="t", b="vss")
                for device, d in (("M3", "o1"), ("M4", "o2")):
                    netlist.add(
                        device, core.pmos(w=1000, l=l), d=d, g="b", s="vdd", b="vdd"
                    )
                tail = core.nmos(w=2000, l=l, fingers=2)
                netlist.add("M0", tail, d="t", g="bias", s="vss", b="vss")
                ports = ["i1", "i2", "o1", "o2", "b", "bias", "vdd", "vss"]
                drawn = self._draw(tech, testing.QUAD, testing.devices(netlist), ports)
                gates, drains = ["i1(X) i2(X)"] * 4, ["o1(X) o2(X)"] * 4
                self.assertEqual(
                    drawn.description.splitlines()[0],
                    "    tracks: " + " | ".join(drains + gates),
                )
                image = {"i1": "i2", "i2": "i1", "o1": "o2", "o2": "o1"}
                pairs = [("i1", "i2"), ("o1", "o2")]
                self._symmetric_but_the_crossings(tech, drawn, image, pairs)

    def test_a_latch_below_its_resets(self) -> None:
        """The latch's resets, a row of transistors, are on top: the clock's
        track, which crosses the axis, is just below the tracks where q and
        qb cross. The vias of straps that share one are mirror images too,
        though their middle is off the grid on SKY130."""
        for name in testing.PDKS:
            with self.subTest(name):
                tech = Tech(pdk_lib.load(name))
                core = tech.pdk.device_class("core")
                l = core.min_length_nm
                netlist = Netlist()
                for device, d, g in (("M1", "q", "qb"), ("M2", "qb", "q")):
                    nmos = core.nmos(w=1000, l=l)
                    netlist.add(device, nmos, d=d, g=g, s="vss", b="vss")
                for device, d, g in (("M3", "q", "qb"), ("M4", "qb", "q")):
                    pmos = core.pmos(w=2000, l=l)
                    netlist.add(device, pmos, d=d, g=g, s="vdd", b="vdd")
                for device, d in (("M7", "q"), ("M8", "qb")):
                    pmos = core.pmos(w=1000, l=l)
                    netlist.add(device, pmos, d=d, g="clk", s="vdd", b="vdd")
                picture = "M7 | M8\nM3 | M4\ntap vdd\nM1 | M2\ntap vss"
                ports = ["q", "qb", "clk", "vdd", "vss"]
                drawn = self._draw(tech, picture, testing.devices(netlist), ports)
                tracks = drawn.description.splitlines()[0].split(" | ")
                self.assertEqual(tracks[4], "clk")
                self._symmetric_but_the_crossings(
                    tech, drawn, {"q": "qb", "qb": "q"}, [("q", "qb")]
                )

    def test_a_net_on_both_sides_whose_image_is_on_one(self) -> None:
        """M3, centred but not mirrored, has net a at both ends, so a is on
        both sides of the axis, but its image (M2's drain to M1's) is on the
        right only: a's two sides are joined by a track of their own, and
        its image crosses nothing, whichever name comes first."""
        for name in testing.PDKS:
            for a, b in (("a", "b"), ("b", "a")):
                with self.subTest(name, a=a):
                    tech = Tech(pdk_lib.load(name))
                    core = tech.pdk.device_class("core")
                    l = core.min_length_nm
                    one, two = core.nmos(w=1000, l=l), core.nmos(w=2000, l=l, fingers=2)
                    netlist = Netlist()
                    netlist.add("M1", one, d=a, g="i1", s="t", b="vss")
                    netlist.add("M2", one, d=b, g="i2", s="t", b="vss")
                    netlist.add("M3", two, d="vss", g="r", s=a, b="vss")
                    netlist.add("M0", two, d="t", g="bias", s="vss", b="vss")
                    picture = "M3\nM1 | M2\nM0 | M0\ntap vss"
                    drawn = self._draw(
                        tech, picture, testing.devices(netlist), [a, b, "vss"]
                    )
                    tracks = drawn.description.splitlines()[0]
                    self.assertIn(f"{a}(X)", tracks)
                    self.assertNotIn(f"{b}(X)", drawn.description)
                    for column in (f"{a}(L)", f"{a}(R)"):
                        self.assertIn(f"column {column} at", drawn.description)

    def test_heads_across_the_axis_when_the_halves_differ(self) -> None:
        """M9's gates are b, as are M8's but not M7's, so only the right
        half joins its last two heads: its head mirrored would reach over
        M7's gates if it was joined to the left's across the axis. Its
        nitride poly cut would be too close to the left's."""
        for name in testing.PDKS:
            with self.subTest(name):
                tech = Tech(pdk_lib.load(name))
                core = tech.pdk.device_class("core")
                netlist = Netlist()
                for device, fingers, d, g, s in (
                    ("M7", 4, "f", "a", "c"),
                    ("M8", 4, "e", "b", "d"),
                    ("M9", 2, "vss", "b", "d"),
                ):
                    netlist.add(
                        device,
                        core.nmos(
                            w=1000 * fingers, l=core.min_length_nm, fingers=fingers
                        ),
                        d=d,
                        g=g,
                        s=s,
                        b="vss",
                    )
                ports = ["a", "b", "c", "d", "e", "f", "vss"]
                picture = "M7 M9 | M9 M8\ntap vss"
                drawn = self._draw(tech, picture, testing.devices(netlist), ports)
                if tech.has("npc"):
                    cuts = [s.rect for s in drawn.shapes if s.layer == "npc"]
                    for k, a in enumerate(cuts):
                        for b in cuts[k + 1 :]:
                            if not a.touches(b):
                                self.assertGreaterEqual(
                                    a.distance(b), tech.space("npc")
                                )

    def test_rows_turned_another_way_if_a_channel_cant_be_ordered(self) -> None:
        """Turned to join nets in the fewest places, the rows' straps would
        cross in a channel, so they are turned the next best way."""
        for name in testing.PDKS:
            with self.subTest(name):
                tech = Tech(pdk_lib.load(name))
                ports = ["a", "b", "d", "f", "vdd", "vss"]
                drawn = self._draw(
                    tech, testing.TURNED, testing.turned(tech.pdk), ports
                )
                self.assertIn(
                    "pmos M1x1 M2x1 (sources and drains up)", drawn.description
                )
                self.assertIn(
                    "nmos M3x2 M4x1 (sources and drains up)", drawn.description
                )

    def test_channels_that_cant_be_ordered_however_the_rows_are_turned(self) -> None:
        tech = Tech(pdk_lib.load("sky130A"))
        with self.assertRaisesRegex(
            RowsError,
            "channel 2: the straps of a, b, d cross each other's tracks whichever "
            "way they are ordered, however the rows are turned; try another order "
            "of rows or of the transistors in them",
        ):
            rows.draw(tech, testing.STUCK, testing.stuck(tech.pdk), [])

    def test_current_mirror_shares_its_gate(self) -> None:
        for name in testing.PDKS:
            with self.subTest(name):
                tech = Tech(pdk_lib.load(name))
                drawn = self._draw(
                    tech,
                    testing.MIRROR,
                    testing.mirror(tech.pdk),
                    ["iin", "iout", "vss"],
                )
                # One poly head joins the three gates.
                poly = [s for s in drawn.shapes if s.layer == "poly"]
                self.assertEqual({s.net for s in poly}, {"iin"})
                self.assertEqual(connectivity.check(poly, tech), [])
                self.assertIn("nmos M1x1 M2x2", drawn.description)

    def test_errors(self) -> None:
        tech = Tech(pdk_lib.load("sky130A"))
        devices = {**testing.inverter(tech.pdk), **testing.pair(tech.pdk)}
        devices["MP2"] = devices["MP"]
        cases = {
            ("tap vdd\nMN\nMP\ntap vss", "a"): (
                "line 1: tap vdd is a well's tap, but no PMOS row is in its well"
            ),
            ("MN\nMP\ntap vdd", "a"): (
                "line 1: no `tap vss` row reaches these NMOS transistors' bulk"
            ),
            # Taps across a well: SKY130's latch-up rule measures around it.
            ("tap vss\nMP\ntap vdd\nMN", "a"): (
                "line 4: no `tap vss` row reaches these NMOS transistors' bulk "
                "without crossing a well"
            ),
            ("tap vdd\nMP\nMN\ntap vss\nMP2", "a"): (
                "line 5: no `tap vdd` row reaches these PMOS transistors' bulk in "
                "their well"
            ),
            ("MN MP\ntap vss", "a"): (
                "a row's transistors must all be NMOS or all PMOS: MN, MP"
            ),
            (
                testing.INVERTER,
                "q",
            ): "port q is not on any transistor or tap in the rows",
            ("M1 | M22\ntap vss", "o1"): "M22 is not a MOSFET of the schematic",
            ("M1 | M2\nM1\ntap vss", "o1"): (
                "line 1: M1 and M2 are mirror images but have 1 and 2 fingers per place"
            ),
        }
        for (picture, port), message in cases.items():
            with self.subTest(message):
                with self.assertRaisesRegex(RowsError, message):
                    rows.draw(tech, picture, devices, [port])

    def test_a_row_shares_a_bulk(self) -> None:
        tech = Tech(pdk_lib.load("sky130A"))
        devices = testing.mirror(tech.pdk)
        devices["M2"].b = "x"
        with self.assertRaisesRegex(
            RowsError,
            "line 2: the transistors of a row must share a bulk net, not vss, x",
        ):
            rows.draw(tech, testing.MIRROR, devices, [])

    def test_a_well_and_the_substrate_have_one_bulk(self) -> None:
        """The rows in a well are joined by it, and those outside wells by
        the substrate: their bulks would be shorted."""
        tech = Tech(pdk_lib.load("sky130A"))
        core = tech.pdk.device_class("core")
        l = core.min_length_nm
        netlist = Netlist()
        for name, bulk in (("MP1", "vdd"), ("MP2", "s2")):
            netlist.add(name, core.pmos(w=2000, l=l), d="y", g="a", s=bulk, b=bulk)
        for name, bulk in (("MN1", "vss"), ("MN2", "s2")):
            netlist.add(name, core.nmos(w=1000, l=l), d="y", g="a", s=bulk, b=bulk)
        devices = testing.devices(netlist)
        cases = {
            "tap vdd\nMP1\nMP2\ntap s2\nMN1\ntap vss": (
                "line 3: the rows in a well must share a bulk net, not s2, vdd; "
                "put a row that isn't in a well between them"
            ),
            "tap vdd\nMP1\ntap vss\nMN1\nMN2\ntap s2": (
                "line 5: the rows outside wells are all on the substrate, so they "
                "must share a bulk net, not s2, vss"
            ),
        }
        for picture, message in cases.items():
            with self.subTest(message):
                with self.assertRaisesRegex(RowsError, message):
                    rows.draw(tech, picture, devices, [])
        # Wells apart can be on different nets.
        del devices["MN2"]
        picture = "tap vdd\nMP1\ntap vss\nMP2\ntap s2\nMN1\ntap vss"
        self._draw(tech, picture, devices, [])

    def test_taps_must_be_near(self) -> None:
        for name in testing.PDKS:
            with self.subTest(name):
                tech = Tech(pdk_lib.load(name))
                core = tech.pdk.device_class("core")
                netlist = Netlist()
                for i in range(5):
                    netlist.add(
                        f"M{i}",
                        core.nmos(w=5000, l=core.min_length_nm),
                        d=f"d{i}",
                        g="g",
                        s="vss",
                        b="vss",
                    )
                picture = "M0\nM1\nM2\nM3\nM4\ntap vss"
                with self.assertRaisesRegex(
                    RowsError,
                    rf"the nearest `tap vss` row is [\d.]+ um away; {name} allows "
                    r"\d+ um. Add a tap row nearer.",
                ):
                    rows.draw(tech, picture, testing.devices(netlist), [])

    def test_fingers_must_hold_contacts(self) -> None:
        tech = Tech(pdk_lib.load("gf180mcuD"))
        core = tech.pdk.device_class("core")
        netlist = Netlist()
        netlist.add("MN", core.nmos(w=300, l=280), d="d", g="g", s="vss", b="vss")
        with self.assertRaisesRegex(
            RowsError,
            r"fingers 300 nm wide are too narrow for contacts on gf180mcuD \(at least "
            r"360 nm\)",
        ):
            rows.draw(tech, "MN\ntap vss", testing.devices(netlist), [])


if __name__ == "__main__":
    unittest.main()
