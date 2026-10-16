"""Tests drawing the routing once the rows are placed (`wiring`): tracks at
their y, straps to their tracks or rails, the vias that close straps
share, and columns with their vias to tracks, crossings and rails, twins'
as tall as each other."""

from __future__ import annotations

import unittest
from collections.abc import Collection, Mapping, Sequence

from ic.ledare.layout import mos, primitives
from ic.ledare.layout.cell import Shape
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.rows import testing, wiring
from ic.ledare.layout.rows.channels import PackedChannel, Track
from ic.ledare.layout.rows.crossing import Twist, twist_shapes
from ic.ledare.layout.rows.dimensions import Dimensions, dimensions
from ic.ledare.layout.rows.plan import Seg
from ic.ledare.layout.rows.routing import End
from ic.ledare.layout.tech import Tech


def _strap(routing: Dimensions, x: int, y0: int, y1: int) -> Rect:
    """An "m1" strap from y0 to y1, its middle at x."""
    left = x - routing.strap // 2
    return Rect(left, y0, left + routing.strap, y1)


def _row(*terminals: mos.Terminal) -> mos.Row:
    """A placed transistor row of `terminals` alone: all that `wires`
    needs of it."""
    box = Rect.bounding(t.strap for t in terminals)
    return mos.Row(
        shapes=[],
        terminals=list(terminals),
        bottom=box.y0,
        top=box.y1,
        active=box,
        kind="nmos",
    )


def _tap(net: str, y: int) -> mos.Row:
    """A placed tap row of `net`, the middle of its rail at y."""
    rail = Rect(-5000, y - 200, 5000, y + 200)
    return mos.Row(
        shapes=[],
        terminals=[],
        bottom=rail.y0,
        top=rail.y1,
        active=rail,
        kind="ptap",
        net=net,
        rail=rail,
    )


def _track(routing: Dimensions, net: str, x0: int, x1: int, y: int) -> Shape:
    """An "m2" track of `net` from x0 to x1, its middle at y."""
    bottom = y - routing.track // 2
    return Shape("m2", Rect(x0, bottom, x1, bottom + routing.track), net)


def _column(routing: Dimensions, net: str, x: int, low: int, high: int) -> Shape:
    """An "m3" column of `net` at x, past the vias at `low` and `high` by
    half its width."""
    half = routing.column // 2
    return Shape(
        "m3", Rect(x - half, low - half, x - half + routing.column, high + half), net
    )


def _via(tech: Tech, bottom: str, top: str, x: int, y: int, net: str) -> list[Shape]:
    """A via from `bottom` up to `top` at (x, y), landed on wires on both."""
    return primitives.via(tech, bottom, top, x, y, net, landed=(bottom, top))


def _cuts(shapes: Sequence[Shape], layer: str) -> list[tuple[int, int, str]]:
    """The middles of the cuts on `layer`, with their nets."""
    return sorted((s.rect.cx, s.rect.cy, s.net) for s in shapes if s.layer == layer)


def _wires(
    tech: Tech,
    placed: Sequence[mos.Row],
    ends: Sequence[End],
    channels: Mapping[int, PackedChannel],
    columns: Mapping[Seg, list[int]] | None = None,
    rails: Mapping[int, str] | None = None,
    split: Collection[str] = (),
    twins: Mapping[str, str] | None = None,
) -> list[Shape]:
    """What `wires` draws, with the nets in `split` routed on each side of
    the axis apart, and lost nets' `twins`."""
    return wiring.wires(
        tech,
        placed,
        ends,
        split,
        channels,
        columns or {},
        dimensions(tech),
        rails or {},
        twins or {},
    )


class WiresTest(unittest.TestCase):
    def test_tracks_are_a_pitch_apart_from_their_channels_first(self) -> None:
        """Track k of a channel is k pitches above its track 0, on "m2"
        and on its segment's net."""
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                routing = dimensions(tech)
                channels = {
                    1: PackedChannel(
                        tracks=[
                            Track(Seg("a"), -2000, 1000, 0),
                            Track(Seg("q", "L"), -500, 3000, 2),
                        ],
                        count=3,
                        y0=2000,
                    ),
                    2: PackedChannel(
                        tracks=[Track(Seg("a"), 0, 1000, 0)], count=1, y0=7000
                    ),
                }
                self.assertCountEqual(
                    _wires(tech, [], [], channels),
                    [
                        _track(routing, "a", -2000, 1000, 2000),
                        _track(routing, "q", -500, 3000, 2000 + 2 * routing.pitch),
                        _track(routing, "a", 0, 1000, 7000),
                    ],
                )

    def test_straps_reach_the_middle_of_their_tracks_from_the_placed_rows(
        self,
    ) -> None:
        """a's strap rises from the row below to the middle of its track,
        and b's falls to its own from the row above, each with a via there.
        Routing saw the rows before they were placed: the straps start where
        the terminals are once they are."""
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                routing = dimensions(tech)
                below = mos.Terminal("a", "sd", _strap(routing, -1000, 0, 1000))
                above = mos.Terminal("b", "gate", _strap(routing, 1000, 4000, 5000))
                routed = mos.Terminal("b", "gate", above.strap.moved(0, -4500))
                ends = [End(0, 0, below, 1, True, -1), End(1, 0, routed, 1, False, -1)]
                channels = {
                    1: PackedChannel(
                        tracks=[
                            Track(Seg("a"), -1500, 0, 0),
                            Track(Seg("b"), 0, 1500, 1),
                        ],
                        count=2,
                        y0=2000,
                    )
                }
                a, b = 2000, 2000 + routing.pitch
                self.assertCountEqual(
                    _wires(tech, [_row(below), _row(above)], ends, channels),
                    [
                        _track(routing, "a", -1500, 0, a),
                        _track(routing, "b", 0, 1500, b),
                        Shape("m1", Rect(below.strap.x0, 0, below.strap.x1, a), "a"),
                        Shape("m1", Rect(above.strap.x0, b, above.strap.x1, 5000), "b"),
                        *_via(tech, "m1", "m2", -1000, a, "a"),
                        *_via(tech, "m1", "m2", 1000, b, "b"),
                    ],
                )

    def test_straps_to_rails_reach_their_middle(self) -> None:
        """vss falls straight to the rail of the tap row below, and vdd
        rises to the one above: no tracks, no vias."""
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                routing = dimensions(tech)
                vss = mos.Terminal("vss", "sd", _strap(routing, 0, 3000, 4000))
                vdd = mos.Terminal("vdd", "gate", _strap(routing, 1000, 5000, 6000))
                placed = [_tap("vss", 0), _row(vss, vdd), _tap("vdd", 9000)]
                ends = [End(1, 0, vss, 1, False, 0), End(1, 1, vdd, 2, True, 2)]
                self.assertCountEqual(
                    _wires(
                        tech,
                        placed,
                        ends,
                        {1: PackedChannel(), 2: PackedChannel()},
                        rails={0: "vss", 2: "vdd"},
                    ),
                    [
                        Shape("m1", Rect(vss.strap.x0, 0, vss.strap.x1, 4000), "vss"),
                        Shape(
                            "m1", Rect(vdd.strap.x0, 5000, vdd.strap.x1, 9000), "vdd"
                        ),
                    ],
                )

    def test_straps_closer_than_the_landing_share_a_via(self) -> None:
        """a's first two straps are closer than the landing: they land on
        one via at their middle, with an "m1" bridge across them at their
        track. a's third, a landing from the second, has a via of its own,
        as has b's, though it is as near a's first as a's second is."""
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                routing = dimensions(tech)
                near = routing.landing - 10
                terminals = [
                    mos.Terminal(net, "sd", _strap(routing, x, 0, 1000))
                    for net, x in (
                        ("a", 0),
                        ("a", near),
                        ("a", near + routing.landing),
                        ("b", -near),
                    )
                ]
                ends = [End(0, k, t, 1, True, -1) for k, t in enumerate(terminals)]
                channels = {
                    1: PackedChannel(
                        tracks=[
                            Track(Seg("a"), -500, 2000, 0),
                            Track(Seg("b"), -1000, 0, 1),
                        ],
                        count=2,
                        y0=2000,
                    )
                }
                shapes = _wires(tech, [_row(*terminals)], ends, channels)
                a, b = 2000, 2000 + routing.pitch
                pad = routing.via1_m1.height
                straps = [t.strap for t in terminals]
                self.assertCountEqual(
                    shapes,
                    [
                        _track(routing, "a", -500, 2000, a),
                        _track(routing, "b", -1000, 0, b),
                        *(
                            Shape("m1", Rect(r.x0, r.y0, r.x1, y), t.net)
                            for r, t, y in zip(straps, terminals, (a, a, a, b))
                        ),
                        *_via(tech, "m1", "m2", tech.snap_down(near // 2), a, "a"),
                        *_via(tech, "m1", "m2", near + routing.landing, a, "a"),
                        *_via(tech, "m1", "m2", -near, b, "b"),
                        Shape(
                            "m1",
                            Rect(
                                straps[0].x0,
                                a - pad // 2,
                                straps[1].x1,
                                a - pad // 2 + pad,
                            ),
                            "a",
                        ),
                    ],
                )

    def test_straps_from_both_rows_share_vias_by_their_x(self) -> None:
        """a's straps rise to its track from the row below at 0 and 2000 nm,
        and one falls to it from the row above, nearer the first than the
        landing: those two share a via, though the strap at 2000 nm comes
        between them in the order of the ends, and it has its own."""
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                routing = dimensions(tech)
                near = routing.landing - 10
                below = [
                    mos.Terminal("a", "sd", _strap(routing, x, 0, 1000))
                    for x in (0, 2000)
                ]
                above = mos.Terminal("a", "gate", _strap(routing, near, 4000, 5000))
                ends = [End(0, k, t, 1, True, -1) for k, t in enumerate(below)]
                ends.append(End(1, 0, above, 1, False, -1))
                channels = {
                    1: PackedChannel(
                        tracks=[Track(Seg("a"), -500, 2500, 0)], count=1, y0=2000
                    )
                }
                shapes = _wires(tech, [_row(*below), _row(above)], ends, channels)
                self.assertEqual(
                    _cuts(shapes, "via1"),
                    [(tech.snap_down(near // 2), 2000, "a"), (2000, 2000, "a")],
                )

    def test_sides_of_a_split_net_land_on_vias_of_their_own(self) -> None:
        """q's straps either side of the axis are closer than the landing,
        but go to the tracks of q's two sides, each with its own via."""
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                routing = dimensions(tech)
                terminals = [
                    mos.Terminal("q", "sd", _strap(routing, x, 0, 1000))
                    for x in (-150, 150)
                ]
                ends = [End(0, k, t, 1, True, -1) for k, t in enumerate(terminals)]
                channels = {
                    1: PackedChannel(
                        tracks=[
                            Track(Seg("q", "L"), -1000, -10, 0),
                            Track(Seg("q", "R"), 10, 1000, 1),
                        ],
                        count=2,
                        y0=2000,
                    )
                }
                shapes = _wires(tech, [_row(*terminals)], ends, channels, split=["q"])
                self.assertEqual(
                    _cuts(shapes, "via1"),
                    [(-150, 2000, "q"), (150, 2000 + routing.pitch, "q")],
                )

    def test_shared_vias_are_rounded_towards_the_axis(self) -> None:
        """a's straps at 1000 and 1395 nm share a via, as do their mirror
        images, b's: their middle, 1197.5 nm from the axis, is rounded
        towards it on both sides, so that the vias are mirror images too,
        as is all that is drawn."""
        image = {"a": "b", "b": "a"}
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                routing = dimensions(tech)
                terminals = [
                    mos.Terminal(net, "sd", _strap(routing, sign * x, 0, 1000))
                    for net, sign in (("a", 1), ("b", -1))
                    for x in (1000, 1395)
                ]
                ends = [End(0, k, t, 1, True, -1) for k, t in enumerate(terminals)]
                channels = {
                    1: PackedChannel(
                        tracks=[
                            Track(Seg("a"), 800, 1600, 0),
                            Track(Seg("b"), -1600, -800, 0),
                        ],
                        count=1,
                        y0=2000,
                    )
                }
                shapes = _wires(tech, [_row(*terminals)], ends, channels)
                self.assertEqual(
                    _cuts(shapes, "via1"), [(-1195, 2000, "b"), (1195, 2000, "a")]
                )
                self.assertEqual(
                    {testing.mirrored(s, image) for s in shapes}, set(shapes)
                )

    def test_columns_join_their_tracks_and_rails(self) -> None:
        """A column has vias to its segment's tracks in every channel and
        to its net's rails, and reaches from the lowest to the highest;
        each of a pair of columns does. c's track has no column, and a's
        column passes b's track by."""
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                routing = dimensions(tech)
                b = 2000 + routing.pitch
                channels = {
                    1: PackedChannel(
                        tracks=[
                            Track(Seg("a"), -3000, 3000, 0),
                            Track(Seg("b"), -3000, 3000, 1),
                            Track(Seg("c"), -3000, 3000, 2),
                        ],
                        count=3,
                        y0=2000,
                    ),
                    2: PackedChannel(
                        tracks=[Track(Seg("a"), -3000, 3000, 0)], count=1, y0=6000
                    ),
                }
                columns = {Seg("a"): [-2000], Seg("b"): [-500, 500]}
                shapes = _wires(
                    tech,
                    [_tap("a", 0), _tap("b", 9000)],
                    [],
                    channels,
                    columns,
                    rails={0: "a", 1: "b"},
                )
                expected = [
                    _track(routing, "a", -3000, 3000, 2000),
                    _track(routing, "b", -3000, 3000, b),
                    _track(routing, "c", -3000, 3000, 2000 + 2 * routing.pitch),
                    _track(routing, "a", -3000, 3000, 6000),
                    *_via(tech, "m2", "m3", -2000, 2000, "a"),
                    *_via(tech, "m2", "m3", -2000, 6000, "a"),
                    *_via(tech, "m1", "m3", -2000, 0, "a"),
                    _column(routing, "a", -2000, 0, 6000),
                ]
                for x in (-500, 500):
                    expected += [
                        *_via(tech, "m2", "m3", x, b, "b"),
                        *_via(tech, "m1", "m3", x, 9000, "b"),
                        _column(routing, "b", x, b, 9000),
                    ]
                self.assertCountEqual(shapes, expected)

    def test_a_twins_column_reaches_as_far_as_its_twins(self) -> None:
        """x and out are twins: x has tracks in channels 1 and 2, and out
        in channels 1 and 3. Each column has vias to its own tracks only,
        but reaches as far as the other's vias too, from channel 1 to
        channel 3, so that the two are alike."""
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                routing = dimensions(tech)
                x = Track(Seg("x"), -3000, -500, 0)
                out = Track(Seg("out"), 500, 3000, 0)
                channels = {
                    1: PackedChannel(tracks=[x, out], count=1, y0=2000),
                    2: PackedChannel(tracks=[x], count=1, y0=6000),
                    3: PackedChannel(tracks=[out], count=1, y0=10000),
                }
                columns = {Seg("x"): [-2000], Seg("out"): [2000]}
                shapes = _wires(
                    tech, [], [], channels, columns, twins={"x": "out", "out": "x"}
                )
                self.assertCountEqual(
                    shapes,
                    [
                        _track(routing, "x", -3000, -500, 2000),
                        _track(routing, "out", 500, 3000, 2000),
                        _track(routing, "x", -3000, -500, 6000),
                        _track(routing, "out", 500, 3000, 10000),
                        *_via(tech, "m2", "m3", -2000, 2000, "x"),
                        *_via(tech, "m2", "m3", -2000, 6000, "x"),
                        *_via(tech, "m2", "m3", 2000, 2000, "out"),
                        *_via(tech, "m2", "m3", 2000, 10000, "out"),
                        _column(routing, "x", -2000, 2000, 10000),
                        _column(routing, "out", 2000, 2000, 10000),
                    ],
                )

    def test_a_sides_column_joins_the_track_across_the_axis(self) -> None:
        """a is routed on each side of the axis apart: each side's column
        has vias to its own track and to a's track across the axis, its
        "X", in the channel above the rows."""
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                routing = dimensions(tech)
                channels = {
                    1: PackedChannel(
                        tracks=[
                            Track(Seg("a", "L"), -1500, -500, 0),
                            Track(Seg("a", "R"), 500, 1500, 0),
                        ],
                        count=1,
                        y0=2000,
                    ),
                    2: PackedChannel(
                        tracks=[Track(Seg("a", "X"), -1200, 1200, 0)], count=1, y0=5000
                    ),
                }
                columns = {Seg("a", "L"): [-1000], Seg("a", "R"): [1000]}
                expected = [
                    _track(routing, "a", -1500, -500, 2000),
                    _track(routing, "a", 500, 1500, 2000),
                    _track(routing, "a", -1200, 1200, 5000),
                ]
                for x in (-1000, 1000):
                    expected += [
                        *_via(tech, "m2", "m3", x, 2000, "a"),
                        *_via(tech, "m2", "m3", x, 5000, "a"),
                        _column(routing, "a", x, 2000, 5000),
                    ]
                self.assertCountEqual(
                    _wires(tech, [], [], channels, columns, split=["a"]), expected
                )

    def test_sides_columns_meet_the_crossings(self) -> None:
        """q and qb cross on four tracks above the rows, tracks 0 and 1 and
        2 and 3 of their channel: the crossing is drawn as `crossing`
        draws it, and each side's column has vias where it meets it."""
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                routing = dimensions(tech)
                near, far = routing.twist, routing.twist + routing.column_pitch
                columns = {
                    Seg("q", "L"): [-near],
                    Seg("qb", "R"): [near],
                    Seg("q", "R"): [far],
                    Seg("qb", "L"): [-far],
                }
                twist = Twist("q", "qb", 0, 2)
                channels = {1: PackedChannel(count=4, y0=3000, twists=[twist])}
                drawn, meets = twist_shapes(
                    twist, 3000, 3000 + 2 * routing.pitch, columns, routing
                )
                expected = list(drawn)
                for s, (x,) in columns.items():
                    ys = meets[s]
                    for y in ys:
                        expected += _via(tech, "m2", "m3", x, y, s.net)
                    expected.append(_column(routing, s.net, x, min(ys), max(ys)))
                self.assertCountEqual(
                    _wires(tech, [], [], channels, columns, split=["q", "qb"]),
                    expected,
                )


class LandingTest(unittest.TestCase):
    def test_runs_of_straps_closer_than_the_landing_share_a_via(self) -> None:
        """Straps land on one via with their neighbours closer than the
        landing, so a run of them does, however long it is."""
        straps = [Rect(x - 100, 0, x + 100, 1000) for x in (-900, -650, 0, 250, 500)]
        straps.append(Rect(1900, 0, 2100, 1000))
        clusters = wiring._clusters(straps, 300)
        self.assertEqual(
            [[r.cx for r in cluster] for cluster in clusters],
            [[-900, -650], [0, 250, 500], [2000]],
        )

    def test_straps_as_far_apart_as_the_landing_land_apart(self) -> None:
        straps = [Rect(x - 100, 0, x + 100, 1000) for x in (0, 300, 599)]
        clusters = wiring._clusters(straps, 300)
        self.assertEqual(
            [[r.cx for r in cluster] for cluster in clusters], [[0], [300, 599]]
        )
        self.assertEqual(wiring._clusters([], 300), [])


if __name__ == "__main__":
    unittest.main()
