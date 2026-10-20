"""Tests routing the rows turned as a plan turns them (`routing`): where each
terminal's strap goes, the nets routed on each side of the axis apart, the
columns' x, placed in the generator's order, and the extent of each
segment's track in a channel, twins' columns and tracks made mirror images
of each other, and where the generator puts the tracks of lost nets that
can't be."""

from __future__ import annotations

import random
import unittest
from collections import defaultdict
from collections.abc import Collection, Mapping, Sequence
from unittest.mock import patch

from ic.ledare.layout.rows import RowsError, generating, planning, testing
from ic.ledare.layout.rows.building import turned
from ic.ledare.layout.rows.crossing import Twist
from ic.ledare.layout.rows.dimensions import dimensions
from ic.ledare.layout.rows.mirroring import mates, seg
from ic.ledare.layout.rows.plan import (
    Crossing,
    Port,
    Reach,
    Seg,
    Spacing,
    Transistors,
    grouped,
)
from ic.ledare.layout.rows.routing import (
    KeepOut,
    NoRoom,
    Routes,
    Segments,
    _intervals,
    _lost_tracks,
    _twin_tracks,
    column_extent,
    keep_outs,
    pins,
    place_columns,
)
from ic.ledare.layout.tech import Tech


class EndsTest(unittest.TestCase):
    def test_straps_go_to_the_channel_their_side_faces(self) -> None:
        """Channel i is below row i, so a row's terminals that face up are
        in channel i + 1. A strap goes straight to the rail of the tap row
        across its channel if the tap is on its net; turned away from
        their taps, vss and vdd go to tracks like other nets."""
        # The inverter's rows, bottom up: tap vss, MN, MP, tap vdd.
        cases = {
            (False, True): [
                (1, "a", 2, True, -1),
                (1, "vss", 1, False, 0),
                (1, "y", 1, False, -1),
                (2, "a", 2, False, -1),
                (2, "vdd", 3, True, 3),
                (2, "y", 3, True, -1),
            ],
            (True, False): [
                (1, "a", 1, False, -1),
                (1, "vss", 2, True, -1),
                (1, "y", 2, True, -1),
                (2, "a", 3, True, -1),
                (2, "vdd", 2, False, -1),
                (2, "y", 2, False, -1),
            ],
        }
        for name in testing.PDKS:
            tech = testing.tech(name)
            for ups, expected in cases.items():
                with self.subTest(name, ups=ups):
                    routes = testing.Picture(
                        tech, testing.INVERTER, testing.inverter(tech.pdk)
                    ).routed(ups)
                    self.assertEqual(
                        sorted(
                            (e.row, e.terminal.net, e.channel, e.facing_up, e.rail)
                            for e in routes.ends
                        ),
                        expected,
                    )
                    # `wiring` finds each end's terminal in its row by index.
                    for e in routes.ends:
                        self.assertEqual(
                            routes.built[e.row].terminals[e.index], e.terminal
                        )

    def test_rows_facing_down_are_turned_over(self) -> None:
        """Each transistor row's `up` is the way the plan turns it, and the
        rows whose sources and drains face down are turned over; tap rows
        are as drawn."""
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                drawn = testing.Picture(
                    tech, testing.INVERTER, testing.inverter(tech.pdk)
                )
                plan = drawn.plan((False, True))
                self.assertEqual(
                    [r.sd for r in plan.rows if isinstance(r, Transistors)],
                    ["up", "down"],
                )
                rows, routes = drawn.resolved(plan)
                self.assertEqual(
                    [r.up for r in rows if isinstance(r, planning.MosRow)],
                    [False, True],
                )
                upright = drawn.upright
                self.assertEqual(
                    routes.built,
                    [upright[0], turned(upright[1]), upright[2], upright[3]],
                )


class RoutedTest(unittest.TestCase):
    def test_nets_in_more_than_one_place_and_ports_have_columns(self) -> None:
        """A net's places are the channels it has tracks in and the rails
        it reaches, its own tap rows' included. Turned one way, y is on
        tracks below and above the rows, and the others in one place each:
        a in the channel between the rows, vss and vdd on their rails.
        Turned the other way, a is in two channels, and vss and vdd each
        on a track and its rail. Ports have columns wherever they are."""
        cases = {
            ((False, True), ()): {"y"},
            ((False, True), ("a", "vss")): {"a", "vss", "y"},
            ((True, False), ()): {"a", "vdd", "vss"},
        }
        for name in testing.PDKS:
            tech = testing.tech(name)
            for (ups, ports), nets in cases.items():
                with self.subTest(name, ups=ups, ports=ports):
                    routes = testing.Picture(
                        tech, testing.INVERTER, testing.inverter(tech.pdk), ports
                    ).routed(ups)
                    self.assertEqual(set(routes.columns), {Seg(n) for n in nets})

    def test_tracks_reach_their_straps_and_columns(self) -> None:
        """Each channel has a track for each segment with straps to it,
        reaching half a via's pad past each of them and of its columns."""
        for name in testing.PDKS:
            tech = testing.tech(name)
            routing = dimensions(tech)
            half = max(routing.via1_m2.width, routing.via2_m2.width) // 2
            inverter = testing.Picture(
                tech, testing.INVERTER, testing.inverter(tech.pdk)
            ).routed((True, False))
            ports = ["i1", "i2", "o1", "o2", "bias", "vss"]
            pair = testing.routes(tech, testing.PAIR, testing.pair(tech.pdk), ports)[1]
            for picture, routes in (("inverter", inverter), ("pair", pair)):
                with self.subTest(name, picture=picture):
                    for c, channel in routes.channels.items():
                        straps: dict[Seg, list[int]] = defaultdict(list)
                        for e in routes.ends:
                            if e.channel == c and e.rail < 0:
                                t = e.terminal
                                straps[seg(routes.split, t.net, t.strap.cx)].append(
                                    t.strap.cx
                                )
                        self.assertEqual({t.seg for t in channel.tracks}, set(straps))
                        for track in channel.tracks:
                            xs = straps[track.seg] + routes.columns.get(track.seg, [])
                            self.assertLessEqual(track.x0, min(xs) - half)
                            self.assertGreaterEqual(track.x1, max(xs) + half)

    def test_a_channel_that_cant_be_ordered_is_an_error(self) -> None:
        """Turned so that both rows' sources and drains face channel 1, the
        straps of d and f there cross each other's tracks whichever way
        they are ordered (a's only have to be on one side of theirs).
        Turned another way, the rows are routed."""
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                devices = testing.nmos(
                    tech.pdk,
                    ("M1", "d", "b", "f", 1),
                    ("M2", "a", "b", "f", 1),
                    ("M3", "f", "a", "d", 2),
                    ("M4", "d", "vss", "f", 1),
                )
                for picture, channel in (
                    ("M1 M2\nM3 M4", 1),
                    ("M1 M2\nM3 M4\ntap vss", 1),
                    ("tap vss\nM1 M2\nM3 M4", 2),
                ):
                    with self.subTest(picture=picture):
                        drawn = testing.Picture(tech, picture, devices)
                        with self.assertRaisesRegex(
                            RowsError,
                            rf"channels\[{channel}\]: the straps of d, f cross "
                            "each other's tracks whichever way they are ordered",
                        ):
                            drawn.routed((True, False))
                        drawn.routed((False, False))


class SplitTest(unittest.TestCase):
    def test_mirror_images_on_both_sides_cross_above_the_rows(self) -> None:
        """A latch's q and qb are mirror images, each on both sides of the
        axis: each side of each is a segment of its own, with a column on
        its side at least `twist` from the axis, at x and -x with its
        image's other side. The two cross on four tracks of the channel
        above the rows, above its other tracks."""
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                routing = dimensions(tech)
                devices = testing.nmos(
                    tech.pdk, ("M1", "q", "qb", "vss", 1), ("M2", "qb", "q", "vss", 1)
                )
                routes = testing.Picture(tech, "M1 | M2", devices).routed((True,))
                self.assertEqual(routes.split, {"q", "qb"})
                self.assertEqual(seg(routes.split, "q", -1), Seg("q", "L"))
                self.assertEqual(seg(routes.split, "q", 1), Seg("q", "R"))
                self.assertEqual(seg(routes.split, "vss", -1), Seg("vss"))
                for net, image in (("q", "qb"), ("qb", "q")):
                    (left,) = routes.columns[Seg(net, "L")]
                    self.assertLessEqual(left, -routing.twist)
                    self.assertEqual(routes.columns[Seg(image, "R")], [-left])
                above = routes.channels[1]
                others = max(t.index for t in above.tracks) + 1
                self.assertEqual(above.twists, [Twist("q", "qb", others, others + 2)])
                self.assertEqual(above.count, others + 4)
                # Their crossing joins each net's sides: neither has a track
                # of its own across the axis.
                self.assertEqual([t.seg for t in above.tracks if t.seg.part == "X"], [])

    def test_a_port_that_crosses_its_image_spans_the_cell_on_one_side(
        self,
    ) -> None:
        """q and qb, a latch's outputs, are ports that cross each other:
        only q's left side and qb's right side, mirror images, span the
        cell, as their pins; the others span the places they join. b, a
        port that crosses nothing, spans the cell too."""
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                devices = testing.nmos(
                    tech.pdk,
                    ("M1", "q", "qb", "vss", 1),
                    ("M2", "qb", "q", "vss", 1),
                    ("M3", "vss", "b", "vss", 1),
                )
                ports = ["q", "qb", "b"]
                picture = testing.Picture(tech, "M1 | M2\nM3", devices, ports)
                routes = picture.routed((True, True))
                self.assertEqual(
                    routes.pinned,
                    {Seg("q", "L"): "full", Seg("qb", "R"): "full", Seg("b"): "full"},
                )

    def test_a_side_that_isnt_a_pin_leaves_room_below_and_above(self) -> None:
        """q and qb cross each other in channel 3. Their sides that aren't
        pins, q's right and qb's left, span channels 1 to 3, so c, from row
        0's rail to channel 0, takes the x of q's right side, its median,
        below it; with both sides spanning the cell, it keeps a column
        pitch from it."""
        sides = [Seg(net, part) for net in ("q", "qb") for part in ("L", "R")]
        for name in testing.PDKS:
            for twisted in ((), ("q", "qb")):
                with self.subTest(name, twisted=twisted):
                    tech = testing.tech(name)
                    pitch = dimensions(tech).column_pitch
                    places: dict[Seg, list[tuple[str, int]]] = {
                        s: [("channel", 1), ("channel", 3)] for s in sides
                    }
                    places[Seg("c")] = [("rail", 0), ("channel", 0)]
                    terminal_x = {s: [-50 if s.part == "L" else 50] for s in sides}
                    columns = _placed_columns(
                        tech,
                        places,
                        terminal_x,
                        ports=["q", "qb"],
                        image={"q": "qb", "qb": "q"},
                        twisted=twisted,
                    )
                    (q,) = columns[Seg("q", "R")]
                    terminal_x[Seg("c")] = [q]
                    columns = _placed_columns(
                        tech,
                        places,
                        terminal_x,
                        ports=["q", "qb"],
                        image={"q": "qb", "qb": "q"},
                        twisted=twisted,
                    )
                    (c,) = columns[Seg("c")]
                    self.assertEqual(columns[Seg("q", "R")], [q])
                    self.assertEqual(abs(c - q), 0 if twisted else pitch)

    def test_a_side_that_isnt_a_pin_is_placed_among_the_ports(self) -> None:
        """q's right side, not a pin, spans channels 1 to 3, less than a
        and its image b, from row 0's rail to channel 3; but it is placed
        as if it spanned the cell, among the ports' columns, so it keeps
        its x when a wants the same one, and a keeps a column pitch away."""
        sides = [Seg(net, part) for net in ("q", "qb") for part in ("L", "R")]
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                pitch = dimensions(tech).column_pitch
                places: dict[Seg, list[tuple[str, int]]] = {
                    s: [("channel", 1), ("channel", 3)] for s in sides
                }
                terminal_x = {s: [-50 if s.part == "L" else 50] for s in sides}
                image = {"q": "qb", "qb": "q", "a": "b", "b": "a"}
                columns = _placed_columns(
                    tech,
                    places,
                    terminal_x,
                    ports=["q", "qb"],
                    image=image,
                    twisted=("q", "qb"),
                )
                (q,) = columns[Seg("q", "R")]
                places[Seg("a")] = [("rail", 0), ("channel", 3)]
                places[Seg("b")] = [("rail", 0), ("channel", 3)]
                terminal_x[Seg("a")] = [q]
                terminal_x[Seg("b")] = [-q]
                columns = _placed_columns(
                    tech,
                    places,
                    terminal_x,
                    ports=["q", "qb"],
                    image=image,
                    twisted=("q", "qb"),
                )
                (a,) = columns[Seg("a")]
                self.assertEqual(columns[Seg("q", "R")], [q])
                self.assertGreaterEqual(abs(a - q), pitch)

    def test_a_net_on_both_sides_whose_image_is_on_one_is_joined_across(
        self,
    ) -> None:
        """M3, centred but not mirrored, has a at both ends, but a's image
        b (M1's drain to M2's) is on the right only: a's two sides have a
        column each on their side, joined by a track of their own (a's
        "X") in the channel above the rows, and nothing crosses there."""
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                routing = dimensions(tech)
                half = max(routing.via1_m2.width, routing.via2_m2.width) // 2
                devices = testing.nmos(
                    tech.pdk,
                    ("M1", "a", "i1", "t", 1),
                    ("M2", "b", "i2", "t", 1),
                    ("M3", "vss", "r", "a", 2),
                )
                rows, routes = testing.routes(tech, "M3\nM1 | M2", devices, [])
                self.assertEqual(routes.split, {"a"})
                (left,) = routes.columns[Seg("a", "L")]
                (right,) = routes.columns[Seg("a", "R")]
                self.assertLess(left, 0)
                self.assertGreater(right, 0)
                above = routes.channels[len(rows)]
                self.assertEqual(above.twists, [])
                (across,) = [t for t in above.tracks if t.seg == Seg("a", "X")]
                self.assertEqual((across.x0, across.x1), (left - half, right + half))


class TwinsTest(unittest.TestCase):
    """Lost nets that the mirrored rows map only to each other: their
    tracks are made mirror images of each other, on one index."""

    def _tracks(self, routes: Routes, space: int) -> list[int]:
        """The channels where x or out has a track: in each, both have one,
        on one index, mirror images of each other with x's on the left, but
        where that would bring them nearer each other than the space of
        "m2", at the axis: there they are that space apart."""
        found = []
        for c, channel in sorted(routes.channels.items()):
            tracks = {t.seg: t for t in channel.tracks if t.seg.net in ("x", "out")}
            if not tracks:
                continue
            with self.subTest(channel=c):
                self.assertEqual(set(tracks), {Seg("x"), Seg("out")})
                x, out = tracks[Seg("x")], tracks[Seg("out")]
                self.assertEqual((x.index, x.x0), (out.index, -out.x1))
                self.assertIn(x.x1, (-out.x0, out.x0 - space))
                self.assertGreaterEqual(out.x0 - x.x1, space)
            found.append(c)
        return found

    def test_twins_tracks_are_mirror_images_on_one_index(self) -> None:
        """In a telescopic OTA, the load's gates, on x, are alone in their
        channel, but out has a track there too, from its column, the mirror
        image of x's but for the space it keeps from x's at the axis; in
        the channels of the load's and the cascodes' drains, where both
        have terminals, their tracks are mirror images in the same way."""
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                ports = ["inp", "inn", "out", "c", "bias", "vdd", "vss"]
                devices = testing.mirror_load(tech.pdk, cascoded=True)
                _, routes = testing.routes(tech, testing.CASCODED_LOAD, devices, ports)
                ends = {
                    (e.channel, e.terminal.net, e.terminal.side) for e in routes.ends
                }
                (gates,) = [c for c, net, side in ends if (net, side) == ("x", "gate")]
                self.assertNotIn(gates, [c for c, net, _ in ends if net == "out"])
                channels = self._tracks(routes, dimensions(tech).track_space)
                self.assertEqual(len(channels), 3)
                self.assertIn(gates, channels)

    def test_a_twin_has_a_track_where_only_the_other_has_terminals(self) -> None:
        """The OTA's output, which isn't a port, also drives the gate of a
        second stage, in a row below it that isn't mirrored. x has no
        terminal in that gate's channel, but a track there all the same,
        from its column, the mirror image of out's, as far as the image of
        out's track."""
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                devices = testing.mirror_load(tech.pdk)
                devices |= testing.nmos(tech.pdk, ("M6", "y", "out", "vss", 1))
                picture = testing.MIRROR_LOAD + "M6\ntap vss"
                ports = ["inp", "inn", "y", "bias", "vdd", "vss"]
                _, routes = testing.routes(tech, picture, devices, ports)
                (out,) = routes.columns[Seg("out")]
                self.assertEqual(routes.columns[Seg("x")], [-out])
                (gate,) = [
                    e.channel
                    for e in routes.ends
                    if (e.terminal.net, e.terminal.side) == ("out", "gate")
                ]
                self.assertNotIn(
                    gate, [e.channel for e in routes.ends if e.terminal.net == "x"]
                )
                self.assertIn(gate, self._tracks(routes, dimensions(tech).track_space))

    def test_twins_whose_tracks_overlap_span_both_sides_by_their_straps(
        self,
    ) -> None:
        """Below the input pair, a mirrored pair has its gates on out on the
        left and on x on the right, so that each twin has a terminal on the
        other's side, and their tracks there can't share an index. Turned
        so that those gates face up and the input pair's down, each twin's
        track is its own mirror image, on one of the two lowest indices,
        next to the row its straps come from, and the inputs' above."""
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                devices = testing.mirror_load(tech.pdk)
                devices |= testing.nmos(
                    tech.pdk, ("M6", "p", "out", "vss", 1), ("M7", "q", "x", "vss", 1)
                )
                picture = testing.MIRROR_LOAD.replace("M5 | M5", "M6 | M7\n    M5 | M5")
                ports = ["inp", "inn", "out", "p", "q", "bias", "vdd", "vss"]
                drawn = testing.Picture(tech, picture, devices, ports)
                self.assertEqual(drawn.twins, {"x": "out", "out": "x"})
                # Bottom up: the tail, the crossed pair (sources and drains
                # down, gates up), the input pair (gates down) and the load.
                routes = drawn.routed((True, False, True, True))
                channel = routes.channels[3]
                tracks = {t.seg.net: t for t in channel.tracks}
                for net in ("x", "out"):
                    self.assertEqual(tracks[net].x0, -tracks[net].x1)
                    self.assertTrue(
                        all(
                            e.facing_up
                            for e in routes.ends
                            if e.channel == 3 and e.terminal.net == net
                        )
                    )
                self.assertEqual({tracks["x"].index, tracks["out"].index}, {0, 1})
                self.assertEqual(tracks["inp"].index, tracks["inn"].index)
                self.assertEqual(tracks["inp"].index, 2)


class LostTracksTest(unittest.TestCase):
    """The tracks of lost nets without a twin (`_lost_tracks`), and where
    tracks that aren't mirror images go among a channel's others
    (`_tiers`)."""

    LOST = frozenset({"x", "out", "y", "z"})
    TWINS = {"x": "out", "out": "x"}

    def _tiers(
        self,
        intervals: Mapping[str, tuple[int, int]],
        lower: Collection[str],
        upper: Collection[str],
    ) -> dict[str, int]:
        """The tiers of the tracks of `intervals`, by net, with straps from
        below of the nets in `lower` and from above of those in `upper`:
        x and out are twins, and y and z lost nets without one."""
        tiers = generating._tiers(
            {Seg(net): span for net, span in intervals.items()},
            {Seg(net) for net in lower},
            {Seg(net) for net in upper},
            self.LOST,
            self.TWINS,
            dimensions(testing.tech("sky130A")),
        )
        return {s.net: tier for s, tier in tiers.items()}

    def test_a_lost_nets_track_without_a_twin_is_its_own_image(self) -> None:
        """y's track reaches from -500 to 3000 nm: it is lengthened to
        -3000 nm. x's, a twin's, and a's, a net with an image, are as they
        were."""
        intervals: dict[Seg, tuple[int, int]] = {
            Seg("y"): (-500, 3000),
            Seg("x"): (-3000, -1000),
            Seg("a"): (1000, 2000),
        }
        self.assertEqual(
            _lost_tracks(intervals, self.LOST, self.TWINS),
            {
                Seg("y"): (-3000, 3000),
                Seg("x"): (-3000, -1000),
                Seg("a"): (1000, 2000),
            },
        )

    def test_a_lost_nets_track_without_a_twin_is_beyond_the_others(self) -> None:
        """y's straps come from below: its track is above the others; z's
        come from above: below them. a's, which has an image, is among
        them, as is a lost net's whose straps come from both rows."""
        intervals = {"y": (-1000, 1000), "z": (-1000, 1000), "a": (2000, 3000)}
        self.assertEqual(self._tiers(intervals, ["y", "a"], ["z"]), {"y": 2, "z": 0})
        self.assertEqual(self._tiers(intervals, ["y"], ["y", "z"]), {"z": 0})

    def test_twins_whose_tracks_overlap_are_next_to_their_straps(self) -> None:
        """x's and out's tracks overlap, and their straps come from below:
        both are below the others, even if only x has straps in the
        channel; and from above, above them. With straps from both rows,
        they are among the others, and so are twins' tracks that don't
        overlap."""
        overlapping = {"x": (-2000, 500), "out": (0, 1500)}
        self.assertEqual(self._tiers(overlapping, ["x", "out"], []), {"x": 0, "out": 0})
        self.assertEqual(self._tiers(overlapping, ["x"], []), {"x": 0, "out": 0})
        self.assertEqual(self._tiers(overlapping, [], ["out"]), {"x": 2, "out": 2})
        self.assertEqual(self._tiers(overlapping, ["x"], ["out"]), {})
        apart = {"x": (-2000, -500), "out": (500, 2000)}
        self.assertEqual(self._tiers(apart, ["x", "out"], []), {})

    def test_lost_nets_tracks_without_a_twin_are_beyond_mirrored_ones(
        self,
    ) -> None:
        """M1 and M2 are mirror images of M4 and M3, but both drains on
        the left are x, so that none of x, y and z has an image or a twin;
        M5 and M6, between them, have their drains on p and q and their
        gates on x and y. Each lost net's track is its own mirror image,
        and beyond the tracks of the nets with images, away from the row:
        in the drains' channel, below the row, under p's and q's; in the
        gates', above it, over a's, b's, c's and e's, though there the lost
        nets' tracks, the longest, would come first from the left."""
        lost = {"x", "y", "z"}
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                devices = testing.nmos(
                    tech.pdk,
                    ("M1", "x", "a", "vss", 1),
                    ("M2", "x", "c", "vss", 1),
                    ("M3", "y", "e", "vss", 1),
                    ("M4", "z", "b", "vss", 1),
                    ("M5", "p", "x", "vss", 1),
                    ("M6", "q", "y", "vss", 1),
                )
                ports = ["x", "y", "z", "a", "b", "c", "e", "p", "q", "vss"]
                _, routes = testing.routes(
                    tech, "M1 M5 M2 | M3 M6 M4\ntap vss", devices, ports
                )
                ends = [e for e in routes.ends if e.rail < 0]
                (drains,) = {e.channel for e in ends if e.terminal.net == "p"}
                (gates,) = {e.channel for e in ends if e.terminal.net == "a"}
                beyond: set[tuple[str, str]] = set()
                for c, others in ((drains, {"p", "q"}), (gates, {"a", "b", "c", "e"})):
                    tracks = {t.seg.net: t for t in routes.channels[c].tracks}
                    self.assertEqual(set(tracks) - lost, others)
                    # The straps in the channel all come from the row.
                    (up,) = {e.facing_up for e in ends if e.channel == c}
                    for net in lost & set(tracks):
                        track = tracks[net]
                        self.assertEqual(track.x0, -track.x1)
                        for other in others:
                            if up:
                                self.assertGreater(track.index, tracks[other].index)
                            else:
                                self.assertLess(track.index, tracks[other].index)
                        beyond.add((net, "above" if up else "below"))
                self.assertEqual(
                    beyond,
                    {(net, "below") for net in lost} | {("x", "above"), ("y", "above")},
                )

    def test_a_lost_nets_track_goes_beyond_those_its_straps_allow(
        self,
    ) -> None:
        """An OTA above a row like the one above, whose lost nets are u, y
        and z, sharing the tail's tap: in the channel between the tail and
        that row, u's, y's and z's straps come from below, and the tail's,
        t's, from above. t's straps meet u's and y's, so their tracks must
        be below t's; z's meet none from above, so its track is above t's,
        as far from the row as it can be, though it is the longest, and
        would come first from the left. p's and q's, with images, are below
        the lost nets' tracks."""
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                devices = testing.mirror_load(tech.pdk) | testing.nmos(
                    tech.pdk,
                    ("N1", "u", "a", "vss", 1),
                    ("N2", "u", "c", "vss", 1),
                    ("N3", "y", "e", "vss", 1),
                    ("N4", "z", "b", "vss", 1),
                    ("N5", "p", "u", "vss", 1),
                    ("N6", "q", "y", "vss", 1),
                )
                picture = testing.MIRROR_LOAD.replace(
                    "tap vss", "N1 N5 N2 | N3 N6 N4\n    tap vss"
                )
                ports = ["inp", "inn", "out", "bias", "vdd", "vss"]
                ports += ["a", "b", "c", "e", "u", "y", "z", "p", "q"]
                _, routes = testing.routes(tech, picture, devices, ports)
                (c,) = {e.channel for e in routes.ends if e.terminal.net == "z"}
                tracks = {t.seg.net: t for t in routes.channels[c].tracks}
                index = {net: tracks[net].index for net in ("t", "u", "y", "z", "p")}
                self.assertEqual(tracks["p"].index, tracks["q"].index)
                self.assertGreater(index["z"], index["t"])
                self.assertLess(max(index["u"], index["y"]), index["t"])
                self.assertLess(index["p"], min(index["u"], index["y"]))


class ColumnsTest(unittest.TestCase):
    def test_columns_are_mirror_images_in_a_symmetric_layout(self) -> None:
        """The pair's inputs and outputs, mirror images, have columns at x
        and -x, on the side of their terminals: M1's on the left. The
        columns of a net that is its own image are on the axis or a pair
        either side of it."""
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                ports = ["i1", "i2", "o1", "o2", "bias", "vss"]
                _, routes = testing.routes(
                    tech, testing.PAIR, testing.pair(tech.pdk), ports
                )
                for left, right in (("i1", "i2"), ("o1", "o2")):
                    (x,) = routes.columns[Seg(left)]
                    self.assertLess(x, 0)
                    self.assertEqual(routes.columns[Seg(right)], [-x])
                for net in ("bias", "vss"):
                    xs = routes.columns[Seg(net)]
                    self.assertEqual(sorted(-x for x in xs), sorted(xs))

    def test_lost_nets_without_a_twin_have_columns_where_their_terminals_are(
        self,
    ) -> None:
        """M1 and M2 are mirror images of M4 and M3, but both drains on
        the left are x, so x would mirror to both y and z, and none of the
        three has an image or a twin: x's column is left of the axis, where
        its drains are, and y's and z's right of it, where theirs are. w,
        only in a row that isn't mirrored, is its own image: its column is
        on the axis or a pair either side."""
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                devices = testing.three_lost(tech.pdk)
                devices |= testing.nmos(tech.pdk, ("M5", "w", "r", "vss", 1))
                ports = ["x", "y", "z", "w"]
                _, routes = testing.routes(
                    tech, "M5\n" + testing.THREE_LOST, devices, ports
                )
                for net, side in (("x", -1), ("y", 1), ("z", 1)):
                    drains = [
                        e.terminal.strap.cx
                        for e in routes.ends
                        if e.terminal.net == net
                    ]
                    for x in [*drains, *routes.columns[Seg(net)]]:
                        self.assertGreater(side * x, 0)
                xs = routes.columns[Seg("w")]
                self.assertEqual(sorted(-x for x in xs), sorted(xs))

    def test_twins_have_columns_at_x_and_minus_x(self) -> None:
        """A mirrored load's x and out have no images, but they are twins:
        their columns are at x and -x, out's right of the axis, where its
        drains are, and with them every column is a mirror image."""
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                ports = ["inp", "inn", "out", "bias", "vdd", "vss"]
                _, routes = testing.routes(
                    tech, testing.MIRROR_LOAD, testing.mirror_load(tech.pdk), ports
                )
                (out,) = routes.columns[Seg("out")]
                self.assertGreater(out, 0)
                self.assertEqual(routes.columns[Seg("x")], [-out])
                xs = [x for xs in routes.columns.values() for x in xs]
                self.assertEqual(sorted(-x for x in xs), sorted(xs))

    def test_mirror_images_are_on_the_side_of_their_terminals_off_the_axis(
        self,
    ) -> None:
        """a is M2's drain, right of the axis, and the gate of M5 and M6,
        rows that aren't mirrored, on the axis; its image b is M1's drain,
        on the left. a's column is on the right, b's on the left."""
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                devices = testing.nmos(
                    tech.pdk,
                    ("M1", "b", "i1", "t", 1),
                    ("M2", "a", "i2", "t", 1),
                    ("M5", "p", "a", "vss", 1),
                    ("M6", "r", "a", "vss", 1),
                )
                _, routes = testing.routes(tech, "M5\nM6\nM1 | M2", devices, ["a", "b"])
                (x,) = routes.columns[Seg("a")]
                self.assertGreater(x, 0)
                self.assertEqual(routes.columns[Seg("b")], [-x])


def _placed_columns(
    tech: Tech,
    places: Mapping[Seg, Collection[tuple[str, int]]],
    terminal_x: Mapping[Seg, list[int]],
    ports: Sequence[str] = (),
    image: Mapping[str, str] | None = None,
    centred: Collection[str] = (),
    count: int = 3,
    twins: Mapping[str, str] | None = None,
    twisted: Collection[str] = (),
    reaches: Mapping[str, Reach] | None = None,
    keep: Sequence[KeepOut] = (),
    spacings: Sequence[Spacing] = (),
) -> dict[Seg, list[int]]:
    """The columns of the segments in `places`, with their terminals at
    `terminal_x`, between `count` rows, placed in the generator's order:
    nets are mapped to their images by `image`, lost nets to their twins by
    `twins`, those in `centred` are their own images in a symmetric layout,
    and those in `twisted` cross their images, in the generator's
    crossings; ports' pins reach as `reaches` says, over every row for a
    port that it leaves out; and the clear groups' spans in `keep` taken
    for the columns of nets that aren't theirs."""
    segmented = Segments(
        ends=[],
        symmetric=bool(centred),
        split=frozenset(s.net for s in places if s.part in ("L", "R")),
        twisted=frozenset(twisted),
        places={s: set(p) for s, p in places.items()},
        terminal_x=dict(terminal_x),
        lower={},
        upper={},
        count=count,
    )
    images = {**(image or {}), **(twins or {})}
    every = set(places) | set(mates(places, images).values())
    mated = mates(every, images)
    crossings = generating._crossings(twisted, image or {})
    stated = [Port(p, reach=(reaches or {}).get(p, "full")) for p in ports]
    pinned = pins(places, ports, twisted, crossings, stated)
    order = generating._columns(segmented, ports, pinned, mated, twins or {})
    return place_columns(
        tech,
        segmented,
        order,
        ports,
        pinned,
        mated,
        twins or {},
        frozenset(s for s in every if s.net in centred),
        dimensions(tech),
        keep,
        spacings=spacings,
    )


class PinsTest(unittest.TestCase):
    def test_the_sides_of_a_crossing_port_that_are_pins(self) -> None:
        """Under pins="one", the rising net's left side and the falling
        net's right; under "both", both sides of each; each reaching as its
        port's statement says. A port that crosses nothing has one pin, and
        a net that isn't a port none."""
        places = [
            Seg("q", "L"),
            Seg("q", "R"),
            Seg("qb", "L"),
            Seg("qb", "R"),
            Seg("b"),
            Seg("c"),
        ]
        reaches = [Port("q", reach="top"), Port("qb", reach="top")]
        reaches.append(Port("b", reach="bottom"))
        for kind, pinned in (
            ("one", {Seg("q", "L"), Seg("qb", "R")}),
            ("both", {Seg("q", "L"), Seg("q", "R"), Seg("qb", "L"), Seg("qb", "R")}),
        ):
            with self.subTest(kind):
                crossing = Crossing("q", "qb", style="four_tracks", pins=kind)
                self.assertEqual(
                    pins(places, ["q", "qb", "b"], ["q", "qb"], [crossing], reaches),
                    {**dict.fromkeys(pinned, "top"), Seg("b"): "bottom"},
                )

    def test_a_pin_spans_its_places_and_on_to_the_edge_it_reaches(self) -> None:
        """Between 3 rows, from channel 1 to 2 (2 to 4 in row units), and
        on to the top (6) or the bottom (0), or every row; a twin's as far
        as its pinned twin's."""
        places = {Seg("p"): [("channel", 1), ("channel", 2)], Seg("t"): [("rail", 0)]}
        twins = {"p": "t", "t": "p"}
        mated = {Seg("p"): Seg("t"), Seg("t"): Seg("p")}
        for reach, extent, twin in (
            ("full", (0, 6), (0, 6)),
            ("top", (2, 6), (1, 6)),
            ("bottom", (0, 4), (0, 4)),
        ):
            with self.subTest(reach):
                pinned: dict[Seg, Reach] = {Seg("p"): reach}
                self.assertEqual(
                    column_extent(Seg("p"), places, pinned, {}, {}, 3), extent
                )
                self.assertEqual(
                    column_extent(Seg("t"), places, pinned, mated, twins, 3), twin
                )
        self.assertEqual(column_extent(Seg("p"), places, {}, {}, {}, 3), (2, 4))


class PlacedColumnsTest(unittest.TestCase):
    """`place_columns` on segments made for the purpose, in the generator's
    order."""

    def test_spacing_uses_overlapping_extents_and_pin_reach(self) -> None:
        places = {
            Seg("a"): [("channel", 0), ("channel", 1)],
            Seg("b"): [("channel", 2), ("channel", 3)],
        }
        for pdk in testing.PDKS:
            tech = testing.tech(pdk)
            pitch = dimensions(tech).column_pitch
            cases: tuple[tuple[tuple[str, ...], dict[str, Reach], bool], ...] = (
                ((), {}, False),
                (("a", "b"), {}, True),
                (("a", "b"), {"a": "bottom", "b": "top"}, False),
                (("a", "b"), {"a": "top", "b": "bottom"}, True),
            )
            for ports, reaches, overlap in cases:
                with self.subTest(pdk=pdk, reaches=reaches, ports=ports):
                    columns = _placed_columns(
                        tech,
                        places,
                        {},
                        ports,
                        reaches=reaches,
                        spacings=(Spacing("a", "b", pitches=4),),
                    )
                    distance = abs(columns[Seg("a")][0] - columns[Seg("b")][0])
                    if overlap:
                        self.assertGreaterEqual(distance, 4 * pitch)
                    else:
                        self.assertEqual(distance, 0)
            # A shared endpoint (one channel) is overlap too.
            touching = {**places, Seg("b"): [("channel", 1), ("channel", 2)]}
            columns = _placed_columns(
                tech, touching, {}, spacings=(Spacing("a", "b", pitches=4),)
            )
            self.assertGreaterEqual(
                abs(columns[Seg("a")][0] - columns[Seg("b")][0]), 4 * pitch
            )

    def test_spacing_failure_is_bounded_and_names_its_statement(self) -> None:
        tech = testing.tech("sky130A")
        places = {Seg("a"): [("channel", 0)], Seg("b"): [("channel", 0)]}
        with patch("ic.ledare.layout.rows.routing._REACH", 3):
            with self.assertRaisesRegex(NoRoom, r"b.*within 3 column pitches.*Spacing"):
                _placed_columns(
                    tech,
                    places,
                    {},
                    ("a", "b"),
                    spacings=(Spacing("a", "b", pitches=10),),
                )

    def test_segments_in_two_places_sides_and_ports_have_columns(self) -> None:
        """Segments in more than one place have columns, as do the sides of
        a split net and ports, even in one place."""
        for name in testing.PDKS:
            with self.subTest(name):
                columns = _placed_columns(
                    testing.tech(name),
                    {
                        Seg("a"): [("channel", 1)],
                        Seg("b"): [("channel", 1), ("rail", 0)],
                        Seg("p"): [("rail", 2)],
                        Seg("q", "L"): [("channel", 3)],
                    },
                    {},
                    ports=["p"],
                )
                self.assertEqual(set(columns), {Seg("b"), Seg("p"), Seg("q", "L")})

    def test_mirror_images_are_at_x_and_minus_x_on_their_terminals_side(
        self,
    ) -> None:
        """a's terminals are on the left, then on the right, and b's are
        their mirror images: each column is at the median of its
        terminals."""
        both = [("channel", 0), ("channel", 1)]
        for name in testing.PDKS:
            for side in (-1, 1):
                with self.subTest(name, side=side):
                    columns = _placed_columns(
                        testing.tech(name),
                        {Seg("a"): both, Seg("b"): both},
                        {
                            Seg("a"): [side * x for x in (1500, 2000, 2500)],
                            Seg("b"): [-side * x for x in (1500, 2000, 2500)],
                        },
                        image={"a": "b", "b": "a"},
                    )
                    self.assertEqual(
                        columns, {Seg("a"): [side * 2000], Seg("b"): [-side * 2000]}
                    )

    def test_mirror_images_keep_from_the_axis_and_apart(self) -> None:
        """Mirror images with terminals near the axis have columns `axis`
        from it, and a column pitch apart: on gf180mcuD, the first keeps
        them further from it; on sky130A, the second."""
        both = [("channel", 0), ("channel", 1)]
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                routing = dimensions(tech)
                columns = _placed_columns(
                    tech,
                    {Seg("a"): both, Seg("b"): both},
                    {Seg("a"): [-50], Seg("b"): [50]},
                    image={"a": "b", "b": "a"},
                )
                x = max(routing.axis, routing.column_pitch // 2)
                self.assertEqual(columns, {Seg("a"): [-x], Seg("b"): [x]})

    def test_mirror_images_nearer_the_axis_keep_a_pitch_apart(self) -> None:
        """c and d, and e and f, take the places at the median of a's
        terminals and a column pitch further out. The next place in,
        `axis` from the axis, is free of them, but on sky130A, where that
        is less than half a column pitch, a and b there would be too near
        each other, so they go further out."""
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                routing = dimensions(tech)
                pitch = routing.column_pitch
                near, far = routing.axis + pitch, routing.axis + 2 * pitch
                wide = [("channel", 0), ("channel", 2)]
                both = [("channel", 0), ("channel", 1)]
                columns = _placed_columns(
                    tech,
                    {
                        **{Seg(net): wide for net in "cdef"},
                        Seg("a"): both,
                        Seg("b"): both,
                    },
                    {
                        Seg("c"): [-near],
                        Seg("d"): [near],
                        Seg("e"): [-far],
                        Seg("f"): [far],
                        Seg("a"): [-near],
                        Seg("b"): [near],
                    },
                    image={"a": "b", "b": "a", "c": "d", "d": "c", "e": "f", "f": "e"},
                )
                self.assertEqual(columns[Seg("c")], [-near])
                self.assertEqual(columns[Seg("e")], [-far])
                (x,) = columns[Seg("b")]
                self.assertEqual(columns[Seg("a")], [-x])
                self.assertGreaterEqual(x, routing.axis)
                self.assertGreaterEqual(2 * x, pitch)

    def test_mirror_images_both_keep_clear_of_the_columns_they_meet(self) -> None:
        """a and b are mirror images, but a reaches only the channels below
        row 1, and b those above it, as c and d do: b keeps a column pitch
        from c, and a stays its mirror image, though nothing that a meets
        is in its way."""
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                pitch = dimensions(tech).column_pitch
                above = [("rail", 1), ("channel", 3)]
                columns = _placed_columns(
                    tech,
                    {
                        Seg("c"): above,
                        Seg("d"): above,
                        Seg("a"): [("channel", 0), ("channel", 1)],
                        Seg("b"): [("channel", 2), ("channel", 3)],
                    },
                    {
                        Seg("c"): [2000],
                        Seg("d"): [-2000],
                        Seg("a"): [-2000],
                        Seg("b"): [2000],
                    },
                    image={"a": "b", "b": "a", "c": "d", "d": "c"},
                )
                self.assertEqual(columns[Seg("c")], [2000])
                (x,) = columns[Seg("b")]
                self.assertEqual(abs(x - 2000), pitch)
                self.assertEqual(columns[Seg("a")], [-x])

    def test_later_columns_keep_clear_of_both_mirror_images(self) -> None:
        """a and b are mirror images, placed first; c, which isn't, has its
        terminals where b's column is, and meets it, so it is a column
        pitch from it."""
        both = [("channel", 0), ("channel", 1)]
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                pitch = dimensions(tech).column_pitch
                columns = _placed_columns(
                    tech,
                    {Seg("a"): both, Seg("b"): both, Seg("c"): both},
                    {Seg("a"): [-2000], Seg("b"): [2000], Seg("c"): [2000]},
                    image={"a": "b", "b": "a"},
                )
                self.assertEqual(columns[Seg("b")], [2000])
                (c,) = columns[Seg("c")]
                self.assertEqual(abs(c - 2000), pitch)

    def test_sides_of_nets_that_cross_keep_twist_from_the_axis(self) -> None:
        """Each side's column is on its side, at least `twist` from the
        axis, at x and -x with its image's other side, and a column pitch
        from the other pair's."""
        sides = [Seg(net, part) for net in ("q", "qb") for part in ("L", "R")]
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                routing = dimensions(tech)
                columns = _placed_columns(
                    tech,
                    {s: [("channel", 1), ("channel", 3)] for s in sides},
                    {s: [-50 if s.part == "L" else 50] for s in sides},
                    image={"q": "qb", "qb": "q"},
                )
                for net, image in (("q", "qb"), ("qb", "q")):
                    (x,) = columns[Seg(net, "R")]
                    self.assertEqual(columns[Seg(image, "L")], [-x])
                near, far = routing.twist, routing.twist + routing.column_pitch
                self.assertEqual(
                    sorted([columns[Seg("q", "R")][0], columns[Seg("qb", "R")][0]]),
                    [near, far],
                )

    def test_a_segment_that_is_its_own_image_is_on_the_axis_or_either_side(
        self,
    ) -> None:
        """c is on the axis; d, which meets c in channel 2, is a pair of
        columns a column pitch either side of it; e, from row 2's rail up,
        doesn't meet either, and is on the axis too."""
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                pitch = dimensions(tech).column_pitch
                columns = _placed_columns(
                    tech,
                    {
                        Seg("c"): [("channel", 0), ("channel", 2)],
                        Seg("d"): [("channel", 1), ("channel", 2)],
                        Seg("e"): [("rail", 2), ("channel", 3)],
                    },
                    {},
                    centred=["c", "d", "e"],
                )
                self.assertEqual(
                    columns,
                    {Seg("c"): [0], Seg("d"): [-pitch, pitch], Seg("e"): [0]},
                )

    def test_a_pair_either_side_keeps_clear_of_columns_on_both(self) -> None:
        """z, which isn't its own image, has its column just left of the
        axis; c, its own image, meets it, so c is a pair of columns either
        side of the axis, both a column pitch from z's."""
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                pitch = dimensions(tech).column_pitch
                z = -(pitch - 10)
                columns = _placed_columns(
                    tech,
                    {
                        Seg("z"): [("channel", 0), ("channel", 2)],
                        Seg("c"): [("channel", 1), ("channel", 2)],
                    },
                    {Seg("z"): [z], Seg("c"): [0]},
                    centred=["c"],
                )
                self.assertEqual(columns[Seg("z")], [z])
                xs = columns[Seg("c")]
                self.assertEqual(len(xs), 2)
                self.assertEqual(sorted(-x for x in xs), sorted(xs))
                for x in xs:
                    self.assertGreaterEqual(abs(x - z), pitch)

    def test_columns_are_a_pitch_apart_where_their_extents_meet(self) -> None:
        """Columns span their places in row units, channel i at 2i and row
        i at 2i + 1, each at the median of its terminals unless that is
        taken. b meets a in channel 1, so it is a column pitch from it; c,
        from row 2's rail up, meets neither, and shares a's x."""
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                pitch = dimensions(tech).column_pitch
                columns = _placed_columns(
                    tech,
                    {
                        Seg("a"): [("channel", 0), ("channel", 1)],
                        Seg("b"): [("channel", 1), ("channel", 2)],
                        Seg("c"): [("rail", 2), ("channel", 3)],
                    },
                    {
                        Seg("a"): [-3000, 1000, 1200],
                        Seg("b"): [1000],
                        Seg("c"): [1000],
                    },
                )
                self.assertEqual(columns[Seg("a")], [1000])
                (b,) = columns[Seg("b")]
                self.assertEqual(abs(b - 1000), pitch)
                self.assertEqual(columns[Seg("c")], [1000])

    def test_a_ports_column_spans_every_row(self) -> None:
        """p is in channel 1 only, but its column is its pin, over the whole
        height of the cell: from channel 0, below the bottom row, to
        channel 3, above the top one. A column in either of those (a side
        of a split net, which has one even in one place) keeps a column
        pitch from it."""
        for name in testing.PDKS:
            for channel in (0, 3):
                with self.subTest(name, channel=channel):
                    tech = testing.tech(name)
                    pitch = dimensions(tech).column_pitch
                    places = {
                        Seg("p"): [("channel", 1)],
                        Seg("q", "L"): [("channel", channel)],
                    }
                    columns = _placed_columns(
                        tech, places, dict.fromkeys(places, [-1000]), ports=["p"]
                    )
                    (p,) = columns[Seg("p")]
                    (q,) = columns[Seg("q", "L")]
                    self.assertEqual(abs(p - q), pitch)

    def test_a_pin_reaches_as_its_port_says(self) -> None:
        """p is in channel 2 only, between 3 rows, and its pin reaches the
        top (channel 3) or the bottom (channel 0) from there: a column in
        the channel that it reaches keeps a column pitch from it, and one
        in the channel at its other end takes its x."""
        for name in testing.PDKS:
            for reach, channel, apart in (
                ("top", 3, True),
                ("top", 0, False),
                ("bottom", 0, True),
                ("bottom", 3, False),
                ("full", 0, True),
            ):
                with self.subTest(name, reach=reach, channel=channel):
                    tech = testing.tech(name)
                    pitch = dimensions(tech).column_pitch
                    places = {
                        Seg("p"): [("channel", 1)],
                        Seg("q", "L"): [("channel", channel)],
                    }
                    columns = _placed_columns(
                        tech,
                        places,
                        dict.fromkeys(places, [-1000]),
                        ports=["p"],
                        reaches={"p": reach},
                    )
                    (p,) = columns[Seg("p")]
                    (q,) = columns[Seg("q", "L")]
                    self.assertEqual(abs(p - q), pitch if apart else 0)

    def test_twins_are_at_x_and_minus_x_in_the_middle_of_both_terminals(
        self,
    ) -> None:
        """a and b are twins, whose terminals aren't mirror images: the
        middle of a's and of b's mirrored, -2000 nm, is a's column, on the
        left, and b's is its mirror image, though a's terminals alone would
        put it at -1000 nm, and b's at 3000 nm."""
        both = [("channel", 0), ("channel", 1)]
        for name in testing.PDKS:
            with self.subTest(name):
                columns = _placed_columns(
                    testing.tech(name),
                    {Seg("a"): both, Seg("b"): both},
                    {Seg("a"): [-1000, -2000], Seg("b"): [3000]},
                    twins={"a": "b", "b": "a"},
                )
                self.assertEqual(columns, {Seg("a"): [-2000], Seg("b"): [2000]})

    def test_the_twin_of_a_lost_net_with_a_column_has_one(self) -> None:
        """a is in two places, so it has a column, and so has its twin b,
        though b is in one place only. c and d, twins in one place each,
        have none."""
        for name in testing.PDKS:
            with self.subTest(name):
                columns = _placed_columns(
                    testing.tech(name),
                    {
                        Seg("a"): [("channel", 0), ("channel", 1)],
                        Seg("b"): [("channel", 1)],
                        Seg("c"): [("channel", 2)],
                        Seg("d"): [("channel", 2)],
                    },
                    {
                        Seg("a"): [-2000],
                        Seg("b"): [2000],
                        Seg("c"): [-1000],
                        Seg("d"): [1000],
                    },
                    twins={"a": "b", "b": "a", "c": "d", "d": "c"},
                )
                self.assertEqual(columns, {Seg("a"): [-2000], Seg("b"): [2000]})

    def test_twins_columns_span_what_either_joins(self) -> None:
        """a joins channels 0 and 1, and its twin b channels 2 and 3, so
        both columns span channels 0 to 3: c, in channels 0 and 1 at b's
        x, keeps a column pitch from b's column, though it meets none of
        b's places."""
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                pitch = dimensions(tech).column_pitch
                below = [("channel", 0), ("channel", 1)]
                columns = _placed_columns(
                    tech,
                    {
                        Seg("a"): below,
                        Seg("b"): [("channel", 2), ("channel", 3)],
                        Seg("c"): below,
                    },
                    {Seg("a"): [-2000], Seg("b"): [2000], Seg("c"): [2000]},
                    twins={"a": "b", "b": "a"},
                )
                self.assertEqual(columns[Seg("a")], [-2000])
                self.assertEqual(columns[Seg("b")], [2000])
                (c,) = columns[Seg("c")]
                self.assertEqual(abs(c - 2000), pitch)

    def test_a_ports_twin_spans_every_row(self) -> None:
        """p is a port, and t its twin, both in channel 1 only: t has a
        column, which spans every row as p's does, so a column in channel 3
        at t's x keeps a column pitch from it."""
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                pitch = dimensions(tech).column_pitch
                columns = _placed_columns(
                    tech,
                    {
                        Seg("p"): [("channel", 1)],
                        Seg("t"): [("channel", 1)],
                        Seg("q", "L"): [("channel", 3)],
                    },
                    {Seg("p"): [1000], Seg("t"): [-1000], Seg("q", "L"): [-1000]},
                    ports=["p"],
                    twins={"p": "t", "t": "p"},
                )
                self.assertEqual(columns[Seg("p")], [1000])
                self.assertEqual(columns[Seg("t")], [-1000])
                (q,) = columns[Seg("q", "L")]
                self.assertEqual(abs(q + 1000), pitch)

    def test_a_ports_twin_reaches_as_its_pin(self) -> None:
        """p's pin reaches the top from channel 1, and its twin t's
        column, in channel 2, reaches as far: from channel 1, where p is,
        to the top. A column in channel 0 at t's x takes its x."""
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                pitch = dimensions(tech).column_pitch
                columns = _placed_columns(
                    tech,
                    {
                        Seg("p"): [("channel", 1)],
                        Seg("t"): [("channel", 2)],
                        Seg("q", "L"): [("channel", 0)],
                        Seg("r", "L"): [("channel", 3)],
                    },
                    {
                        Seg("p"): [1000],
                        Seg("t"): [-1000],
                        Seg("q", "L"): [-1000],
                        Seg("r", "L"): [-1000],
                    },
                    ports=["p"],
                    twins={"p": "t", "t": "p"},
                    reaches={"p": "top"},
                )
                self.assertEqual(columns[Seg("t")], [-1000])
                self.assertEqual(columns[Seg("q", "L")], [-1000])
                (r,) = columns[Seg("r", "L")]
                self.assertEqual(abs(r + 1000), pitch)

    def test_a_side_of_a_split_net_has_its_column_on_its_side(self) -> None:
        """a is split, but its image b is on one side only, so a's sides
        have no mirror images. A mirror pair of ports, p and pp at -900
        and 900 nm, is in the way of a column at the median of a's left
        terminals, which are nearer the axis than a column pitch: a's left
        column is further left."""
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                near = dimensions(tech).column_pitch - 100
                wide = [("channel", 0), ("channel", 2)]
                high = [("channel", 1), ("channel", 2)]
                columns = _placed_columns(
                    tech,
                    {Seg("p"): wide, Seg("pp"): wide, Seg("a", "L"): high},
                    {Seg("p"): [-900], Seg("pp"): [900], Seg("a", "L"): [-near]},
                    ports=["p", "pp"],
                    image={"p": "pp", "pp": "p", "a": "b", "b": "a"},
                    count=2,
                )
                self.assertEqual(columns[Seg("p")], [-900])
                (x,) = columns[Seg("a", "L")]
                self.assertLess(x, 0)

    def test_a_mirror_image_whose_image_has_no_column_keeps_its_side(
        self,
    ) -> None:
        """a is in two channels, but its image b, right of the axis, in
        only one, so a has a column and b none. A mirror pair of ports, p
        and pp at -900 and 900 nm, is in the way of a column at a's
        terminal, left of the axis and nearer it than a column pitch: a's
        column is further left, as far from the axis as mirror images'
        are, not right of it, where its track would reach past b's."""
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                routing = dimensions(tech)
                near = routing.column_pitch - 100
                wide = [("channel", 0), ("channel", 2)]
                columns = _placed_columns(
                    tech,
                    {
                        Seg("p"): wide,
                        Seg("pp"): wide,
                        Seg("a"): [("channel", 1), ("channel", 2)],
                        Seg("b"): [("channel", 1)],
                    },
                    {
                        Seg("p"): [-900],
                        Seg("pp"): [900],
                        Seg("a"): [-near],
                        Seg("b"): [near],
                    },
                    ports=["p", "pp"],
                    image={"p": "pp", "pp": "p", "a": "b", "b": "a"},
                    count=2,
                )
                self.assertNotIn(Seg("b"), columns)
                (x,) = columns[Seg("a")]
                self.assertLessEqual(x, -routing.axis)


class KeepOutTest(unittest.TestCase):
    """Clear groups' spans, which the columns of nets that aren't theirs
    keep off (`place_columns`), and the spans of a plan's clear groups
    (`keep_outs`)."""

    def _span(self, tech: Tech, nets: Collection[str] = ("g",)) -> KeepOut:
        """Row 1 of three, from x = -2 to 2 um, whose nets are `nets`."""
        return KeepOut("pair", -2000, 2000, 3, 3, frozenset(nets))

    def test_other_nets_columns_stand_beside_a_clear_groups_rows(self) -> None:
        """a, b and its own image c would be over the group's row, at
        -0.1 um, 1.2 um and on the axis; they stand beside it, at the
        nearest x that keeps their m3 off its diffusion and a column pitch
        from each other: a and b each on its terminals' side, and c as a
        pair either side. d, the group's own, may cross it; e, from row 2's
        rail up, doesn't meet its row, and stays."""
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                d = dimensions(tech)
                half = d.column // 2
                span = self._span(tech, ("d",))
                places = {
                    Seg("a"): [("channel", 0), ("channel", 2)],
                    Seg("b"): [("channel", 0), ("channel", 3)],
                    Seg("c"): [("channel", 0), ("channel", 3)],
                    Seg("d"): [("channel", 0), ("channel", 3)],
                    Seg("e"): [("rail", 2), ("channel", 3)],
                }
                terminals = {
                    Seg("a"): [-100],
                    Seg("b"): [1200],
                    Seg("d"): [0],
                    Seg("e"): [0],
                }
                plain = _placed_columns(tech, places, terminals, centred=["c"], count=3)
                columns = _placed_columns(
                    tech, places, terminals, centred=["c"], count=3, keep=[span]
                )
                for s in (Seg("a"), Seg("b"), Seg("c")):
                    self.assertTrue(
                        any(
                            span.x0 < x + half and x - half < span.x1 for x in plain[s]
                        ),
                        f"{s} at x = {plain[s]} without the span",
                    )
                    for x in columns[s]:
                        self.assertTrue(
                            x + half <= span.x0 or span.x1 <= x - half,
                            f"{s} at x = {x}, half a column {half}; the span "
                            f"from x = {span.x0} to {span.x1}",
                        )
                        # Beside it, a few column pitches out at most, as
                        # the three keep a pitch apart.
                        self.assertLess(
                            min(abs(x + half - span.x0), abs(x - half - span.x1)),
                            3 * d.column_pitch,
                            s,
                        )
                self.assertLess(columns[Seg("a")][0], 0)
                self.assertGreater(columns[Seg("b")][0], 0)
                self.assertEqual(len(columns[Seg("c")]), 2)
                # d at its terminal's x, over the row; e near it, still
                # within the group's span, as it doesn't meet the row.
                self.assertEqual(columns[Seg("d")], [0])
                (e,) = columns[Seg("e")]
                self.assertTrue(span.x0 < e - half and e + half < span.x1)

    def test_a_columns_metal_keeps_off_the_span_not_only_its_centre(
        self,
    ) -> None:
        """a and b would stand on the span's edges, at x = 2 and -2 um:
        their centres beside its diffusion, but half their m3 over it. Each
        stands a column pitch further out, the nearest x where its m3 is
        clear of the span."""
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                d = dimensions(tech)
                half = d.column // 2
                span = self._span(tech)
                places = {
                    Seg("a"): [("channel", 0), ("channel", 3)],
                    Seg("b"): [("channel", 0), ("channel", 3)],
                }
                terminals = {Seg("a"): [span.x1], Seg("b"): [span.x0]}
                columns = _placed_columns(tech, places, terminals, keep=[span])
                expected = {
                    Seg("a"): span.x1 + d.column_pitch,
                    Seg("b"): span.x0 - d.column_pitch,
                }
                for s, x in expected.items():
                    (placed,) = columns[s]
                    where = (
                        f"{s} at x = {placed}, half a column {half}; the span "
                        f"from x = {span.x0} to {span.x1}"
                    )
                    self.assertTrue(
                        placed + half <= span.x0 or span.x1 <= placed - half, where
                    )
                    self.assertEqual(placed, x, where)

    def test_mirror_images_both_keep_off_and_stay_mirror_images(self) -> None:
        """m and its image n, each kept off, at x and -x."""
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                half = dimensions(tech).column // 2
                span = self._span(tech)
                columns = _placed_columns(
                    tech,
                    {
                        Seg("m"): [("channel", 0), ("channel", 3)],
                        Seg("n"): [("channel", 0), ("channel", 3)],
                    },
                    {Seg("m"): [-500], Seg("n"): [500]},
                    image={"m": "n", "n": "m"},
                    centred=["g"],
                    keep=[span],
                )
                (m,), (n,) = columns[Seg("m")], columns[Seg("n")]
                self.assertEqual(m, -n)
                self.assertLessEqual(m + half, span.x0)

    def test_a_column_with_no_room_beside_the_rows_is_named(self) -> None:
        """A span past the search's reach: the error names the column and
        the group whose span keeps it off."""
        tech = testing.tech("sky130A")
        span = KeepOut("pair", -(10**9), 10**9, 3, 3, frozenset())
        with self.assertRaises(NoRoom) as raised:
            _placed_columns(
                tech, {Seg("a"): [("channel", 0), ("channel", 3)]}, {}, keep=[span]
            )
        self.assertEqual(raised.exception.segment, Seg("a"))
        self.assertEqual(raised.exception.kept, (span,))
        self.assertEqual(
            str(raised.exception),
            "no room for a's column within 10000 column pitches of where it should "
            "be, beside the rows that keep it off: group pair's, from x = -1e+06 to "
            "1e+06 um",
        )

    def test_a_plans_clear_groups_spans(self) -> None:
        """The quad's rows, clear in a group inside one that isn't: their
        rows, the extent of their diffusion, and their nets."""
        tech = testing.tech("gf180mcuD")
        text, devices, ports = testing.pictures(tech.pdk)["quad"]
        plan = generating.generate(tech, text, devices, ports)
        plan = plan._group_indices("pair", 2, 3, columns="clear")._group_indices(
            "core", 1, 3
        )
        picture = testing.Picture(tech, text, devices, ports)
        rows, routes = picture.resolved(plan)
        (span,) = keep_outs(grouped(plan.rows), rows, routes.built)
        self.assertEqual(span.group, "pair")
        # The cell's rows 2 and 3 of six are rows 3 and 2 bottom up.
        self.assertEqual((span.low, span.high), (5, 7))
        self.assertEqual(span.nets, {"i1", "i2", "o1", "o2", "t", "vss"})
        active = [routes.built[i].active for i in (2, 3)]
        self.assertEqual(span.x0, min(r.x0 for r in active))
        self.assertEqual(span.x1, max(r.x1 for r in active))
        self.assertEqual(
            keep_outs(
                grouped(plan._with_group_name("pair", columns="any").rows),
                rows,
                routes.built,
            ),
            (),
        )


class IntervalsTest(unittest.TestCase):
    """The extent of each segment's track in a channel (`_intervals`)."""

    def test_a_track_reaches_half_a_via_past_its_straps_and_columns(self) -> None:
        """Half the wider of the two vias' "m2" pads: via2's on sky130A."""
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                routing = dimensions(tech)
                half = max(routing.via1_m2.width, routing.via2_m2.width) // 2
                intervals = _intervals(
                    tech, {Seg("a"): [500, -1000, 2000]}, {}, routing
                )
                self.assertEqual(intervals, {Seg("a"): (-1000 - half, 2000 + half)})

    def test_a_short_track_is_lengthened_about_its_middle(self) -> None:
        """For the least area of "m2": a track of one strap is longer than
        its via's pad on gf180mcuD, and as long on sky130A."""
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                routing = dimensions(tech)
                half = max(routing.via1_m2.width, routing.via2_m2.width) // 2
                intervals = _intervals(tech, {Seg("a"): [5000]}, {}, routing)
                x0, x1 = intervals[Seg("a")]
                self.assertEqual(x1 - x0, max(routing.min_track, 2 * half))
                self.assertEqual(x0 + x1, 2 * 5000)
                self.assertEqual((x0 % tech.grid, x1 % tech.grid), (0, 0))

    def test_a_mirror_images_track_keeps_clear_of_its_images(self) -> None:
        """a's strap and its image b's are `axis` from the axis. On
        gf180mcuD, lengthened about its middle, a's track would come nearer
        b's than the space of "m2" on the same index; it reaches away from
        the axis instead, and b's is its mirror image. c's, its own image,
        is lengthened about its middle."""
        image = {"a": "b", "b": "a"}
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                routing = dimensions(tech)
                x = routing.axis
                intervals = _intervals(
                    tech,
                    {Seg("a"): [x], Seg("b"): [-x], Seg("c"): [x]},
                    mates([Seg("a"), Seg("b"), Seg("c")], image),
                    routing,
                )
                a0, a1 = intervals[Seg("a")]
                self.assertEqual(intervals[Seg("b")], (-a1, -a0))
                # The space between a's track and b's.
                self.assertGreaterEqual(2 * a0, routing.track_space)
                self.assertGreaterEqual(a1 - a0, routing.min_track)
                c0, c1 = intervals[Seg("c")]
                self.assertEqual(c0 + c1, 2 * x)


class TwinTracksTest(unittest.TestCase):
    """Twins' tracks in a channel, made mirror images of each other
    (`_twin_tracks`)."""

    def _tracks(
        self,
        name: str,
        intervals: Mapping[Seg, tuple[int, int]],
        columns: Mapping[Seg, list[int]] | None = None,
    ) -> dict[Seg, tuple[int, int]]:
        """`intervals` with x's and out's, twins, made mirror images, x's
        and out's columns at `columns`."""
        tech = testing.tech(name)
        twins = {"x": "out", "out": "x"}
        return _twin_tracks(tech, intervals, twins, columns or {}, dimensions(tech))

    def test_each_reaches_as_far_as_the_others_image(self) -> None:
        """x's track ends further from the axis than out's image, and
        out's nearer it than x's image: each is lengthened to the other's
        image. a's track, which isn't a twin's, is as it was."""
        for name in testing.PDKS:
            with self.subTest(name):
                tracks = self._tracks(
                    name,
                    {
                        Seg("x"): (-3000, -1000),
                        Seg("out"): (500, 2000),
                        Seg("a"): (-400, 400),
                    },
                )
                self.assertEqual(
                    tracks,
                    {
                        Seg("x"): (-3000, -500),
                        Seg("out"): (500, 3000),
                        Seg("a"): (-400, 400),
                    },
                )

    def test_where_both_reach_the_axis_they_keep_the_space_of_m2(self) -> None:
        """x's track crosses the axis to 100 nm: out's reaches towards x's
        image, at -100 nm, but ends the space of "m2" from x's, and x's
        reaches as far out as out's image."""
        for name in testing.PDKS:
            with self.subTest(name):
                space = dimensions(testing.tech(name)).track_space
                tracks = self._tracks(
                    name, {Seg("x"): (-2000, 100), Seg("out"): (300 + space, 1500)}
                )
                self.assertEqual(
                    tracks,
                    {Seg("x"): (-2000, 100), Seg("out"): (100 + space, 2000)},
                )

    def test_a_twin_without_a_track_gets_one_from_its_column(self) -> None:
        """Only x has a track in the channel, which crosses the axis to
        100 nm: out gets one from its column, at 1500 nm, the image of x's
        but for the space of "m2" it keeps from it. And the other way
        round."""
        for name in testing.PDKS:
            with self.subTest(name):
                space = dimensions(testing.tech(name)).track_space
                tracks = self._tracks(
                    name, {Seg("x"): (-2000, 100)}, {Seg("out"): [1500]}
                )
                self.assertEqual(tracks[Seg("out")], (100 + space, 2000))
                tracks = self._tracks(
                    name, {Seg("out"): (-100, 2000)}, {Seg("x"): [-1500]}
                )
                self.assertEqual(tracks[Seg("x")], (-2000, -100 - space))

    def test_a_twins_track_from_its_column_is_at_least_the_least_long(
        self,
    ) -> None:
        """x's track reaches half a via's pad past its column, at -1500 nm,
        both ways: out's, from its column, is the image of it on sky130A,
        but on gf180mcuD, where that is shorter than the least area of "m2"
        allows, it is lengthened away from the axis."""
        for name in testing.PDKS:
            with self.subTest(name):
                routing = dimensions(testing.tech(name))
                half = max(routing.via1_m2.width, routing.via2_m2.width) // 2
                tracks = self._tracks(
                    name,
                    {Seg("x"): (-1500 - half, -1500 + half)},
                    {Seg("out"): [1500]},
                )
                low = 1500 - half
                self.assertEqual(
                    tracks[Seg("out")],
                    (low, low + max(2 * half, routing.min_track)),
                )

    def test_a_twin_gets_no_track_where_the_others_covers_its_column(
        self,
    ) -> None:
        """x's track crosses the axis and passes over out's column, at
        1500 nm: out gets no track from its column, which x's image, clear
        of x's track, wouldn't reach; nor does a twin without a column."""
        for name in testing.PDKS:
            with self.subTest(name):
                track = {Seg("x"): (-2000, 2000)}
                for columns in ({Seg("out"): [1500]}, {}):
                    with self.subTest(columns=columns):
                        self.assertEqual(self._tracks(name, track, columns), track)

    def test_twins_whose_tracks_overlap_each_reach_both_and_its_image(
        self,
    ) -> None:
        """x's track reaches past the start of out's: they can't share an
        index, so each reaches across both's reach, to 2000 nm from the
        axis, and its mirror image, so that each is its own image."""
        for name in testing.PDKS:
            with self.subTest(name):
                tracks = {Seg("x"): (-2000, 500), Seg("out"): (0, 1500)}
                self.assertEqual(
                    self._tracks(name, tracks),
                    {Seg("x"): (-2000, 2000), Seg("out"): (-2000, 2000)},
                )


class RandomTest(unittest.TestCase):
    def test_random_pictures_keep_the_columns_rules(self) -> None:
        """Of many random symmetric pictures on each PDK, each routed the
        first way that routes: mirror images' columns, and twins', are at
        x and -x; the column of a net with an image or a twin is on the
        side of its terminals off the axis where those (its own, and its
        image's mirrored) are all on one side, whether or not its image
        has a column; and each side of a net routed on each side apart has
        its column on its side."""
        for name in testing.PDKS:
            tech = testing.tech(name)
            rng = random.Random(name)
            for trial in range(100):
                picture, devices, ports = testing.random_picture(rng)
                with self.subTest(name, trial=trial, picture=picture):
                    drawn = testing.Picture(
                        tech, picture, testing.nmos(tech.pdk, *devices), ports
                    )
                    routes = _first(drawn)
                    if routes is None:
                        continue
                    xs: dict[Seg, list[int]] = defaultdict(list)
                    for end in routes.ends:
                        x = end.terminal.strap.cx
                        xs[seg(routes.split, end.terminal.net, x)].append(x)
                    mated = mates(
                        {*xs, *routes.columns}, {**drawn.image, **drawn.twins}
                    )
                    for s, columns in routes.columns.items():
                        if s.part in ("L", "R"):
                            side = -1 if s.part == "L" else 1
                            for x in columns:
                                self.assertGreater(side * x, 0, s)
                        other = mated.get(s, s)
                        if other == s:
                            continue
                        if other in routes.columns:
                            self.assertEqual(
                                routes.columns[other], [-x for x in columns], s
                            )
                        off = [x for x in xs[s] + [-x for x in xs[other]] if x]
                        if off and len({x > 0 for x in off}) == 1:
                            self.assertGreater(columns[0] * off[0], 0, s)


def _first(drawn: testing.Picture) -> Routes | None:
    """The rows of `drawn` routed the first way that routes, if one of the
    first 16 does."""
    for ups in drawn.ways[:16]:
        try:
            return drawn.routed(ups)
        except RowsError:
            continue
    return None


if __name__ == "__main__":
    unittest.main()
