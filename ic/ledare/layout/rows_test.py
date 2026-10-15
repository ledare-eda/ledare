"""Tests laying out transistors in rows from pictures, without DRC or LVS:
the plan (parsing, mirroring, finger groups, orientation and tracks), and
that drawn rows connect as their nets say."""

from __future__ import annotations

import unittest
from collections import defaultdict
from collections.abc import Collection

from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout import connectivity, mos, rows
from ic.ledare.layout.cell import Shape
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.rows import Line, RowsError
from ic.ledare.layout.tech import Tech
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.schematic.schematic import Netlist

_PDKS = ("gf180mcuD", "sky130A")


def _devices(netlist: Netlist) -> dict[str, circuit_pb2.Mosfet]:
    """The MOSFETs of `netlist`, by name, as layouts get them."""
    block = netlist.build("rows", [])
    return {d.name: d.mosfet for d in block.module.netlist.devices}


def _inverter(pdk: pdk_lib.Pdk) -> dict[str, circuit_pb2.Mosfet]:
    core = pdk.device_class("core")
    netlist = Netlist()
    l = core.min_length_nm
    netlist.add("MP", core.pmos(w=2000, l=l), d="y", g="a", s="vdd", b="vdd")
    netlist.add("MN", core.nmos(w=1000, l=l), d="y", g="a", s="vss", b="vss")
    return _devices(netlist)


_INVERTER = """
    tap vdd
    MP
    MN
    tap vss
"""


def _pair(pdk: pdk_lib.Pdk, w2: int = 2000) -> dict[str, circuit_pb2.Mosfet]:
    """A differential pair with its tail, of two fingers each."""
    core = pdk.device_class("core")
    l = 2 * core.min_length_nm
    netlist = Netlist()
    for name, d, g, w in (("M1", "o1", "i1", 2000), ("M2", "o2", "i2", w2)):
        netlist.add(name, core.nmos(w=w, l=l, fingers=2), d=d, g=g, s="t", b="vss")
    netlist.add(
        "M0", core.nmos(w=2000, l=l, fingers=2), d="t", g="bias", s="vss", b="vss"
    )
    return _devices(netlist)


_PAIR = """
    M1 | M2  # the pair
    M0 | M0  # the tail, split across the axis
    tap vss
"""
_PAIR_IMAGE = {"i1": "i2", "i2": "i1", "o1": "o2", "o2": "o1"}


def _mirror(pdk: pdk_lib.Pdk) -> dict[str, circuit_pb2.Mosfet]:
    """A current mirror: M2 is two of M1, and they share their gate."""
    core = pdk.device_class("core")
    l = core.min_length_nm
    netlist = Netlist()
    netlist.add("M1", core.nmos(w=1000, l=l), d="iin", g="iin", s="vss", b="vss")
    netlist.add(
        "M2", core.nmos(w=1000, l=l, multiplier=2), d="iout", g="iin", s="vss", b="vss"
    )
    return _devices(netlist)


_MIRROR = """
    M1 M2
    tap vss
"""


def _mosfet(s: str, d: str, width: int = 1000, g: str = "g") -> circuit_pb2.Mosfet:
    return circuit_pb2.Mosfet(
        d=d,
        g=g,
        s=s,
        b="vss",
        polarity=circuit_pb2.NMOS,
        finger_width_nm=width,
        length_nm=150,
        fingers=1,
        multiplier=1,
    )


def _mirrored(shape: Shape, image: dict[str, str]) -> Shape:
    r = shape.rect
    return Shape(
        shape.layer, Rect(-r.x1, r.y0, -r.x0, r.y1), image.get(shape.net, shape.net)
    )


def _split(shapes: list[Shape], x: int) -> tuple[set[Shape], set[Shape]]:
    """The parts of `shapes` at least `x` from the axis, and those nearer."""
    outside: set[Shape] = set()
    inside: set[Shape] = set()
    for s in shapes:
        r = s.rect
        if r.x0 < -x:
            outside.add(Shape(s.layer, Rect(r.x0, r.y0, min(r.x1, -x), r.y1), s.net))
        if r.x1 > x:
            outside.add(Shape(s.layer, Rect(max(r.x0, x), r.y0, r.x1, r.y1), s.net))
        if r.x0 < x and r.x1 > -x:
            inside.add(
                Shape(s.layer, Rect(max(r.x0, -x), r.y0, min(r.x1, x), r.y1), s.net)
            )
    return outside, inside


def _along(shapes: Collection[Shape], y: int) -> dict[str, list[tuple[int, int]]]:
    """The spans of x that each net's `shapes` cover along y, from the
    left."""
    spans: dict[str, list[tuple[int, int]]] = defaultdict(list)
    for s in sorted(shapes, key=lambda s: s.rect.x0):
        r = s.rect
        if not r.y0 < y < r.y1:
            continue
        net = spans[s.net]
        if net and r.x0 <= net[-1][1]:
            net[-1] = (net[-1][0], max(net[-1][1], r.x1))
        else:
            net.append((r.x0, r.x1))
    return dict(spans)


# A cross-coupled quad: M1 and M2 a differential pair, each on both sides of
# the axis, and M3 and M4 their loads.
_QUAD = """
    tap vdd
    M3 | M4
    M1 M2 | M1 M2
    M2 M1 | M2 M1
    M0 | M0
    tap vss
"""


class ParseTest(unittest.TestCase):
    def test_rows_from_the_top(self) -> None:
        picture = "\n".join(
            [
                "# A comment.",
                "tap vdd  # the supply",
                "M1 M2",
                "",
                "  M3 M5 | M6 M4",
                "tap vss",
            ]
        )
        self.assertEqual(
            rows.parse(picture),
            [
                Line(2, tap="vdd"),
                Line(3, ("M1", "M2")),
                Line(5, ("M3", "M5"), ("M6", "M4")),
                Line(6, tap="vss"),
            ],
        )

    def test_errors_name_the_line(self) -> None:
        cases = {
            "tap": "line 3: a tap row is `tap <net>`",
            "tap vdd vss": "line 3: a tap row is `tap <net>`",
            "M1 | M2 | M3": "line 3: a row has at most one `|`",
            "M1 M2 | M3": r"line 3: the two sides of `\|` must have as many names \(2 and 1\)",
            "|": "line 3: a row needs transistors",
        }
        for line, message in cases.items():
            with self.subTest(line):
                with self.assertRaisesRegex(RowsError, message):
                    rows.parse(f"M1\n\n{line}\nM2")

    def test_a_picture_needs_rows(self) -> None:
        with self.assertRaisesRegex(RowsError, "the picture has no rows"):
            rows.parse("\n  # only a comment\n")


class MirrorTest(unittest.TestCase):
    def setUp(self) -> None:
        self.pdk = pdk_lib.load("sky130A")

    def test_images_of_devices_and_nets(self) -> None:
        device_image, net_image = rows._mirror_map(rows.parse(_PAIR), _pair(self.pdk))
        self.assertEqual(device_image, {"M0": "M0", "M1": "M2", "M2": "M1"})
        self.assertEqual(
            net_image,
            {**_PAIR_IMAGE, "t": "t", "bias": "bias", "vss": "vss"},
        )

    def test_images_must_have_one_size(self) -> None:
        with self.assertRaisesRegex(
            RowsError, "M1 and M2 are mirror images but differ in size"
        ):
            rows._mirror_map(rows.parse(_PAIR), _pair(self.pdk, w2=4000))

    def test_a_device_has_one_image(self) -> None:
        devices = _pair(self.pdk)
        with self.assertRaisesRegex(
            RowsError, "line 2: M1 is mirrored to both M2 and M0"
        ):
            rows._mirror_map(rows.parse("M1 | M2\nM1 | M0"), devices)

    def test_nets_without_one_image_have_none(self) -> None:
        """o1 would mirror to both o2 and o3, so it has no image, and o2 and
        o3, which would mirror to it, haven't either."""
        core = self.pdk.device_class("core")
        netlist = Netlist()
        for name, d in (("M1", "o1"), ("M2", "o2"), ("M3", "o1"), ("M4", "o3")):
            netlist.add(name, core.nmos(w=1000, l=150), d=d, g="g", s="s", b="s")
        _, net_image = rows._mirror_map(
            rows.parse("M1 | M2\nM3 | M4"), _devices(netlist)
        )
        self.assertEqual(net_image, {"g": "g", "s": "s"})


class FlipsTest(unittest.TestCase):
    def _regions(self, groups: list[mos.Group]) -> list[list[str]]:
        return [g.regions for g in groups]

    def _groups(
        self, *mosfets: circuit_pb2.Mosfet, fingers: int = 1
    ) -> list[mos.Group]:
        return [mos.Group(f"M{i}", m, fingers) for i, m in enumerate(mosfets)]

    def test_neighbours_share_diffusion(self) -> None:
        groups = self._groups(_mosfet("x", "y"), _mosfet("x", "z"))
        self.assertEqual(
            self._regions(rows._flips(groups, None)), [["y", "x"], ["x", "z"]]
        )
        chain = self._groups(_mosfet("a", "b"), _mosfet("c", "b"), _mosfet("c", "e"))
        self.assertEqual(
            self._regions(rows._flips(chain, None)),
            [["a", "b"], ["b", "c"], ["c", "e"]],
        )

    def test_groups_stay_unflipped_when_it_makes_no_difference(self) -> None:
        groups = self._groups(_mosfet("p", "q"), _mosfet("r", "u"))
        self.assertEqual([g.flipped for g in rows._flips(groups, None)], [False, False])

    def test_groups_of_different_widths_dont_share(self) -> None:
        groups = self._groups(_mosfet("x", "y"), _mosfet("x", "z", width=2000))
        self.assertEqual([g.flipped for g in rows._flips(groups, None)], [False, False])

    def test_the_last_group_prefers_the_axis_net_at_its_end(self) -> None:
        (single,) = self._groups(_mosfet("s", "d"))
        self.assertEqual(rows._flips([single], "s")[0].regions, ["d", "s"])
        self.assertEqual(rows._flips([single], "d")[0].regions, ["s", "d"])
        (two,) = self._groups(_mosfet("s", "d"), fingers=2)
        self.assertEqual(two.regions, ["s", "d", "s"])
        self.assertEqual(rows._flips([two], "d")[0].regions, ["d", "s", "d"])


class PlanTest(unittest.TestCase):
    def setUp(self) -> None:
        self.pdk = pdk_lib.load("sky130A")

    def _plan(
        self, picture: str, devices: dict[str, circuit_pb2.Mosfet]
    ) -> list[rows._Row]:
        lines = rows.parse(picture)
        device_image, image = rows._mirror_map(lines, devices)
        return rows._plan(lines, devices, image, device_image)

    def _four_fingers(self) -> dict[str, circuit_pb2.Mosfet]:
        core = self.pdk.device_class("core")
        netlist = Netlist()
        netlist.add(
            "M1",
            core.nmos(w=2000, l=150, fingers=2, multiplier=2),
            d="d",
            g="g",
            s="vss",
            b="vss",
        )
        return _devices(netlist)

    def test_fingers_are_split_between_places(self) -> None:
        planned = self._plan("M1 M1\ntap vss", self._four_fingers())
        mos_row = planned[1]
        assert isinstance(mos_row, rows._MosRow)
        self.assertEqual([g.fingers for g in mos_row.groups], [2, 2])

    def test_fingers_must_split_evenly(self) -> None:
        with self.assertRaisesRegex(
            RowsError,
            "M1 has 4 fingers, which can't be split evenly between its 3 places",
        ):
            self._plan("M1 M1 M1\ntap vss", self._four_fingers())

    def test_names_must_be_core_mosfets(self) -> None:
        with self.assertRaisesRegex(RowsError, "M9 is not a MOSFET of the schematic"):
            self._plan("M1 M9\ntap vss", self._four_fingers())
        netlist = Netlist()
        thick = self.pdk.device_class("thick_oxide")
        netlist.add("M1", thick.nmos(w=1000, l=500), d="d", g="g", s="s", b="s")
        with self.assertRaisesRegex(
            RowsError, "M1 is a thick_oxide device; rows only draw core devices"
        ):
            self._plan("M1\ntap s", _devices(netlist))

    def test_tap_kinds_come_from_the_bulks(self) -> None:
        planned = self._plan(_INVERTER, _inverter(self.pdk))
        # Bottom up.
        kinds = [row.kind for row in planned if isinstance(row, rows._TapRow)]
        self.assertEqual(kinds, ["ptap", "ntap"])

    def test_a_tap_is_the_bulk_of_one_polarity(self) -> None:
        devices = _inverter(self.pdk)
        with self.assertRaisesRegex(
            RowsError, "line 4: tap y must be the bulk of NMOS or of PMOS transistors"
        ):
            self._plan("tap vdd\nMP\nMN\ntap y", devices)
        devices["MP"].b = "vss"
        with self.assertRaisesRegex(RowsError, "line 1: tap vss must be the bulk of"):
            self._plan("tap vss\nMP\nMN", devices)

    def test_inverter_faces_its_taps(self) -> None:
        """Each transistor's source is on its tap's net, so its sources
        and drains face the tap, and the source reaches the rail directly."""
        planned = self._plan(_INVERTER, _inverter(self.pdk))
        names = [
            row.groups[0].device for row in planned if isinstance(row, rows._MosRow)
        ]
        ups = dict(zip(names, rows._orientations(planned)[0]))
        self.assertEqual(ups, {"MP": True, "MN": False})


class TracksTest(unittest.TestCase):
    def setUp(self) -> None:
        self.routing = rows._routing(Tech(pdk_lib.load("sky130A")))

    def _assign(
        self,
        intervals: dict[str, tuple[int, int]],
        lower: dict[str, list[int]],
        upper: dict[str, list[int]],
        image: dict[str, str] | None = None,
    ) -> dict[str, int]:
        names = image or {}

        def mate(seg: tuple[str, str]) -> tuple[str, str]:
            return (names.get(seg[0], seg[0]), seg[1])

        def segs(values: dict[str, list[int]]) -> dict[tuple[str, str], list[int]]:
            return {(net, ""): xs for net, xs in values.items()}

        channel = rows._assign_tracks(
            3,
            {(net, ""): span for net, span in intervals.items()},
            segs(lower),
            segs(upper),
            mate,
            self.routing,
        )
        indices = {track.seg[0]: track.index for track in channel.tracks}
        self.assertEqual(channel.count, max(indices.values()) + 1)
        return indices

    def test_straps_from_below_end_below_those_from_above(self) -> None:
        both = {"a": (0, 2000), "b": (0, 2000)}
        self.assertEqual(
            self._assign(both, {"a": [1000]}, {"b": [1000]}), {"a": 0, "b": 1}
        )
        self.assertEqual(
            self._assign(both, {"b": [1000]}, {"a": [1000]}), {"a": 1, "b": 0}
        )

    def test_tracks_that_dont_overlap_share_an_index(self) -> None:
        far = 10 * self.routing.pitch
        intervals = {"a": (0, 1000), "b": (1000 + far, 2000 + far)}
        self.assertEqual(self._assign(intervals, {"a": [500]}, {}), {"a": 0, "b": 0})
        # Closer than the space between tracks, they don't.
        intervals = {"a": (0, 1000), "b": (1005, 2000)}
        self.assertEqual(sorted(self._assign(intervals, {}, {}).values()), [0, 1])

    def test_mirror_images_share_a_track(self) -> None:
        image = {"p": "q", "q": "p"}
        intervals = {"p": (-5000, -1000), "q": (1000, 5000), "r": (-6000, 6000)}
        self.assertEqual(
            self._assign(intervals, {}, {}, image), {"r": 0, "p": 1, "q": 1}
        )
        # Unless they overlap each other.
        intervals = {"p": (-2000, 500), "q": (-500, 2000)}
        self.assertEqual(
            sorted(self._assign(intervals, {}, {}, image).values()), [0, 1]
        )

    def test_mirror_images_on_two_tracks_keep_their_straps_apart(self) -> None:
        """Mirror images that overlap are ordered like other tracks: q's
        straps from below end below p's from above."""
        image = {"p": "q", "q": "p"}
        intervals = {"p": (-2000, 500), "q": (-500, 2000)}
        self.assertEqual(
            self._assign(intervals, {"q": [0]}, {"p": [100]}, image), {"q": 0, "p": 1}
        )

    def test_crossing_straps_are_an_error(self) -> None:
        clear = 10 * self.routing.clearance
        with self.assertRaisesRegex(
            RowsError,
            "channel 3: the straps of a, b cross each other's tracks whichever way "
            "they are ordered",
        ):
            self._assign(
                {"a": (0, clear), "b": (0, clear)},
                {"a": [0], "b": [clear]},
                {"a": [clear], "b": [0]},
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
        for name in _PDKS:
            with self.subTest(name):
                tech = Tech(pdk_lib.load(name))
                drawn = self._draw(
                    tech, _INVERTER, _inverter(tech.pdk), ["a", "y", "vdd", "vss"]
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
        drawn = self._draw(tech, _INVERTER, _inverter(tech.pdk), ["a"])
        self.assertEqual([pin.net for pin in drawn.pins], ["a"])

    def test_symmetric_pair_is_its_own_mirror_image(self) -> None:
        for name in _PDKS:
            with self.subTest(name):
                tech = Tech(pdk_lib.load(name))
                ports = ["i1", "i2", "o1", "o2", "bias", "vss"]
                drawn = self._draw(tech, _PAIR, _pair(tech.pdk), ports)
                shapes = set(drawn.shapes)
                mirrored = {_mirrored(s, _PAIR_IMAGE) for s in drawn.shapes}
                self.assertEqual(shapes - mirrored, set())
                pins = {Shape(p.layer, p.rect, p.net) for p in drawn.pins}
                self.assertEqual({_mirrored(p, _PAIR_IMAGE) for p in pins}, pins)
                self.assertIn("nmos M1x2 | mirrored", drawn.description)
                self.assertIn("nmos M0x1 | mirrored", drawn.description)

    def test_a_mirrored_load_mirrors_shapes_not_nets(self) -> None:
        """A current-mirror load as mirror images: its gates are x on both
        sides, so x and out have no images, but the shapes are mirror
        images all the same."""
        for name in _PDKS:
            with self.subTest(name):
                tech = Tech(pdk_lib.load(name))
                core = tech.pdk.device_class("core")
                l = 2 * core.min_length_nm
                netlist = Netlist()
                for device, d, g in (("M3", "x", "x"), ("M4", "out", "x")):
                    netlist.add(
                        device, core.pmos(w=2000, l=l), d=d, g=g, s="vdd", b="vdd"
                    )
                for device, d, g in (("M1", "x", "inp"), ("M2", "out", "inn")):
                    netlist.add(
                        device, core.nmos(w=2000, l=l), d=d, g=g, s="t", b="vss"
                    )
                netlist.add(
                    "M5",
                    core.nmos(w=4000, l=l, fingers=2),
                    d="t",
                    g="bias",
                    s="vss",
                    b="vss",
                )
                picture = "tap vdd\nM3 | M4\nM1 | M2\nM5 | M5\ntap vss"
                ports = ["inp", "inn", "out", "bias", "vdd", "vss"]
                drawn = self._draw(tech, picture, _devices(netlist), ports)
                self.assertIn("not mirrored: out, x", drawn.description)
                transistors = {
                    s.rect for s in drawn.shapes if s.layer in ("diff", "poly")
                }
                self.assertEqual(
                    {Rect(-r.x1, r.y0, -r.x0, r.y1) for r in transistors},
                    transistors,
                )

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
        There, the crossings turned half a turn about their middle, with
        each pair's nets swapped, are their own image, and their lowest and
        highest tracks, next to what is below and above them, are mirror
        images."""
        routing = rows._routing(tech)
        # A crossing's nets change tracks `routing.jog` from the axis, and
        # their tracks end clear of each other's steps; their columns are
        # at least `routing.twist` from it.
        near = routing.jog + routing.track // 2 + routing.track_space
        for line in drawn.description.splitlines():
            label, _, xs = line.removeprefix("column ").partition(" at x = ")
            if line.startswith("column ") and label.endswith(("(L)", "(R)")):
                for x in xs.removesuffix(" um").split(", "):
                    self.assertGreaterEqual(abs(float(x)), routing.twist / 1000)
        outside, inside = _split(drawn.shapes, near)
        self.assertEqual({_mirrored(s, image) for s in outside}, outside)
        odd = inside - {_mirrored(s, image) for s in inside}
        self.assertTrue(odd)
        nets = {net for pair in pairs for net in pair}
        for s in odd:
            self.assertIn(s.net, nets)
            self.assertEqual(s.layer, "m2")
        low = min(s.rect.y0 for s in odd)
        high = max(s.rect.y1 for s in odd)
        crossings = {
            s for s in inside if s.net in nets and s.rect.y1 > low and s.rect.y0 < high
        }
        self.assertEqual({s.layer for s in crossings}, {"m2"})
        swap = {a: b for pair in pairs for a, b in (pair, pair[::-1])}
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
            along = _along(crossings, y)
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
        for name in _PDKS:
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
                drawn = self._draw(tech, picture, _devices(netlist), ports)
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
        for name in _PDKS:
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
                drawn = self._draw(tech, picture, _devices(netlist), ports)
                self._symmetric_but_the_crossings(
                    tech, drawn, image, [("outn", "outp")]
                )

    def test_a_side_of_a_crossing_net_only_in_the_crossing_channel(self) -> None:
        """A cross-coupled pair in one row, with its outputs' transistors:
        q and qb are on both sides of the axis, and on one side only in
        the channel above the row, where their straps rise to tracks below
        those where they cross."""
        for name in _PDKS:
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
                drawn = self._draw(tech, picture, _devices(netlist), ["o1", "o2"])
                for column in ("q(L)", "q(R)", "qb(L)", "qb(R)"):
                    self.assertIn(f"column {column} at", drawn.description)
                tracks = drawn.description.splitlines()[0].split(" | ")
                self.assertEqual(len(tracks), 6)
                self.assertNotIn("(X)", tracks[4] + tracks[5])
                image = {"q": "qb", "qb": "q", "o1": "o2", "o2": "o1"}
                self._symmetric_but_the_crossings(tech, drawn, image, [("q", "qb")])

    def test_pairs_cross_one_inside_the_other(self) -> None:
        """A cross-coupled quad, whose gates and drains both cross the axis:
        the two pairs cross above the rows, the drains' four tracks between
        the gates', so that turning them all half a turn turns each pair's
        crossing into itself."""
        for name in _PDKS:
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
                drawn = self._draw(tech, _QUAD, _devices(netlist), ports)
                gates, drains = ["i1(X) i2(X)"] * 2, ["o1(X) o2(X)"] * 4
                self.assertEqual(
                    drawn.description.splitlines()[0],
                    "    tracks: " + " | ".join(gates + drains + gates),
                )
                image = {"i1": "i2", "i2": "i1", "o1": "o2", "o2": "o1"}
                pairs = [("i1", "i2"), ("o1", "o2")]
                self._symmetric_but_the_crossings(tech, drawn, image, pairs)

    def test_a_latch_below_its_resets(self) -> None:
        """The latch's resets, a row of transistors, are on top: the clock's
        track, which crosses the axis, is just below the tracks where q and
        qb cross. The vias of straps that share one are mirror images too,
        though their middle is off the grid on SKY130."""
        for name in _PDKS:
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
                drawn = self._draw(tech, picture, _devices(netlist), ports)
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
        for name in _PDKS:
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
                    drawn = self._draw(tech, picture, _devices(netlist), [a, b, "vss"])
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
        for name in _PDKS:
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
                drawn = self._draw(tech, picture, _devices(netlist), ports)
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
        for name in _PDKS:
            with self.subTest(name):
                tech = Tech(pdk_lib.load(name))
                core = tech.pdk.device_class("core")
                l = core.min_length_nm
                netlist = Netlist()
                for device, d, g, s in (("M1", "d", "b", "f"), ("M2", "a", "b", "f")):
                    netlist.add(device, core.pmos(w=1000, l=l), d=d, g=g, s=s, b="vdd")
                netlist.add(
                    "M3",
                    core.nmos(w=2000, l=l, fingers=2),
                    d="f",
                    g="a",
                    s="d",
                    b="vss",
                )
                netlist.add(
                    "M4", core.nmos(w=1000, l=l), d="d", g="vss", s="f", b="vss"
                )
                picture = "tap vdd\nM1 M2\nM3 M4\ntap vss"
                ports = ["a", "b", "d", "f", "vdd", "vss"]
                drawn = self._draw(tech, picture, _devices(netlist), ports)
                self.assertIn(
                    "pmos M1x1 M2x1 (sources and drains up)", drawn.description
                )
                self.assertIn(
                    "nmos M3x2 M4x1 (sources and drains up)", drawn.description
                )

    def test_channels_that_cant_be_ordered_however_the_rows_are_turned(self) -> None:
        tech = Tech(pdk_lib.load("sky130A"))
        core = tech.pdk.device_class("core")
        netlist = Netlist()
        for device, fingers, d, g, s in (
            ("M1", 1, "c", "b", "a"),
            ("M2", 2, "b", "c", "a"),
            ("M3", 1, "a", "b", "d"),
            ("M4", 1, "b", "c", "d"),
            ("M5", 2, "d", "b", "c"),
            ("M6", 1, "c", "a", "b"),
            ("M7", 2, "a", "c", "b"),
        ):
            mosfet = core.nmos(w=1000 * fingers, l=core.min_length_nm, fingers=fingers)
            netlist.add(device, mosfet, d=d, g=g, s=s, b="vss")
        with self.assertRaisesRegex(
            RowsError,
            "channel 2: the straps of a, b, d cross each other's tracks whichever "
            "way they are ordered, however the rows are turned; try another order "
            "of rows or of the transistors in them",
        ):
            rows.draw(tech, "M1 M2 M3 M4\nM5 M6 M7\ntap vss", _devices(netlist), [])

    def test_current_mirror_shares_its_gate(self) -> None:
        for name in _PDKS:
            with self.subTest(name):
                tech = Tech(pdk_lib.load(name))
                drawn = self._draw(
                    tech, _MIRROR, _mirror(tech.pdk), ["iin", "iout", "vss"]
                )
                # One poly head joins the three gates.
                poly = [s for s in drawn.shapes if s.layer == "poly"]
                self.assertEqual({s.net for s in poly}, {"iin"})
                self.assertEqual(connectivity.check(poly, tech), [])
                self.assertIn("nmos M1x1 M2x2", drawn.description)

    def test_errors(self) -> None:
        tech = Tech(pdk_lib.load("sky130A"))
        devices = {**_inverter(tech.pdk), **_pair(tech.pdk)}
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
            (_INVERTER, "q"): "port q is not on any transistor or tap in the rows",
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
        devices = _mirror(tech.pdk)
        devices["M2"].b = "x"
        with self.assertRaisesRegex(
            RowsError,
            "line 2: the transistors of a row must share a bulk net, not vss, x",
        ):
            rows.draw(tech, _MIRROR, devices, [])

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
        devices = _devices(netlist)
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
        for name in _PDKS:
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
                    rows.draw(tech, picture, _devices(netlist), [])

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
            rows.draw(tech, "MN\ntap vss", _devices(netlist), [])


if __name__ == "__main__":
    unittest.main()
