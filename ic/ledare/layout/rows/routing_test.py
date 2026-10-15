"""Tests routing the rows turned one way (`routing`): where each terminal's
strap goes, the nets routed on each side of the axis apart, the columns'
x, and the extent of each segment's track in a channel."""

from __future__ import annotations

import unittest
from collections import defaultdict
from collections.abc import Collection, Mapping, Sequence

from ic.ledare.layout.rows import RowsError, planning, testing
from ic.ledare.layout.rows.building import turned
from ic.ledare.layout.rows.crossing import Twist
from ic.ledare.layout.rows.dimensions import dimensions
from ic.ledare.layout.rows.mirroring import Seg, mates
from ic.ledare.layout.rows.routing import _columns, _intervals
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
        """Each transistor row's `up` is the way it is routed, and the rows
        whose sources and drains face down are turned over; tap rows are
        as drawn."""
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                drawn = testing.Picture(
                    tech, testing.INVERTER, testing.inverter(tech.pdk)
                )
                routes = drawn.routed((False, True))
                self.assertEqual(
                    [r.up for r in drawn.rows if isinstance(r, planning.MosRow)],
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
                    self.assertEqual(set(routes.columns), {(n, "") for n in nets})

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
                                straps[routes.seg(t.net, t.strap.cx)].append(t.strap.cx)
                        self.assertEqual({t.seg for t in channel.tracks}, set(straps))
                        for track in channel.tracks:
                            xs = straps[track.seg] + routes.columns.get(track.seg, [])
                            self.assertLessEqual(track.x0, min(xs) - half)
                            self.assertGreaterEqual(track.x1, max(xs) + half)

    def test_a_channel_that_cant_be_ordered_is_an_error(self) -> None:
        """Turned so that both rows' sources and drains face channel 1, the
        straps of a, d and f there cross each other's tracks whichever way
        they are ordered. Turned another way, the rows are routed."""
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
                drawn = testing.Picture(tech, "M1 M2\nM3 M4", devices)
                with self.assertRaisesRegex(
                    RowsError,
                    "channel 1: the straps of a, d, f cross each other's tracks "
                    "whichever way they are ordered",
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
                self.assertEqual(routes.seg("q", -1), ("q", "L"))
                self.assertEqual(routes.seg("q", 1), ("q", "R"))
                self.assertEqual(routes.seg("vss", -1), ("vss", ""))
                for net, image in (("q", "qb"), ("qb", "q")):
                    (left,) = routes.columns[(net, "L")]
                    self.assertLessEqual(left, -routing.twist)
                    self.assertEqual(routes.columns[(image, "R")], [-left])
                above = routes.channels[1]
                others = max(t.index for t in above.tracks) + 1
                self.assertEqual(above.twists, [Twist("q", "qb", others, others + 2)])
                self.assertEqual(above.count, others + 4)
                # Their crossing joins each net's sides: neither has a track
                # of its own across the axis.
                self.assertEqual([t.seg for t in above.tracks if t.seg[1] == "X"], [])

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
                (left,) = routes.columns[("a", "L")]
                (right,) = routes.columns[("a", "R")]
                self.assertLess(left, 0)
                self.assertGreater(right, 0)
                above = routes.channels[len(rows)]
                self.assertEqual(above.twists, [])
                (across,) = [t for t in above.tracks if t.seg == ("a", "X")]
                self.assertEqual((across.x0, across.x1), (left - half, right + half))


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
                    (x,) = routes.columns[(left, "")]
                    self.assertLess(x, 0)
                    self.assertEqual(routes.columns[(right, "")], [-x])
                for net in ("bias", "vss"):
                    xs = routes.columns[(net, "")]
                    self.assertEqual(sorted(-x for x in xs), sorted(xs))

    def test_lost_nets_have_columns_where_their_terminals_are(self) -> None:
        """M3 and M4 are mirror images, but x is M3's drain and both gates,
        so x and out have no image: out's column is at its drain, right of
        the axis. z, only in a row that isn't mirrored, is its own image:
        its column is on the axis or a pair either side."""
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                devices = testing.nmos(
                    tech.pdk,
                    ("M3", "x", "x", "vss", 1),
                    ("M4", "out", "x", "vss", 1),
                    ("M5", "z", "r", "vss", 1),
                )
                _, routes = testing.routes(tech, "M5\nM3 | M4", devices, ["out", "z"])
                (drain,) = [e for e in routes.ends if e.terminal.net == "out"]
                self.assertGreater(drain.terminal.strap.cx, 0)
                self.assertEqual(routes.columns[("out", "")], [drain.terminal.strap.cx])
                xs = routes.columns[("z", "")]
                self.assertEqual(sorted(-x for x in xs), sorted(xs))

    # Fails: a pair's side is that of the median of the first one's
    # terminals, here the x of a's two gates, 0, which counts as the left.
    # So a's column is on the left and b's on the right, and their tracks in
    # the channel above the pair overlap each other, so they can't share one
    # (on gf180mcuD, that costs the channel a track).
    @unittest.expectedFailure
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
                (x,) = routes.columns[("a", "")]
                self.assertGreater(x, 0)
                self.assertEqual(routes.columns[("b", "")], [-x])


def _placed_columns(
    tech: Tech,
    places: Mapping[Seg, Collection[tuple[str, int]]],
    terminal_x: Mapping[Seg, list[int]],
    ports: Sequence[str] = (),
    image: Mapping[str, str] | None = None,
    centred: Collection[str] = (),
    count: int = 3,
) -> dict[Seg, list[int]]:
    """The columns that `_columns` gives the segments in `places`, with
    their terminals at `terminal_x`, between `count` rows; nets are mapped
    to their images by `image`, and those in `centred` are their own
    images in a symmetric layout."""
    return _columns(
        tech,
        {s: set(p) for s, p in places.items()},
        terminal_x,
        ports,
        mates(image or {}),
        lambda s: s[0] in centred,
        dimensions(tech),
        count,
    )


class PlacedColumnsTest(unittest.TestCase):
    """`_columns` on segments made for the purpose."""

    def test_segments_in_two_places_sides_and_ports_have_columns(self) -> None:
        """Segments in more than one place have columns, as do the sides of
        a split net and ports, even in one place."""
        for name in testing.PDKS:
            with self.subTest(name):
                columns = _placed_columns(
                    testing.tech(name),
                    {
                        ("a", ""): [("channel", 1)],
                        ("b", ""): [("channel", 1), ("rail", 0)],
                        ("p", ""): [("rail", 2)],
                        ("q", "L"): [("channel", 3)],
                    },
                    {},
                    ports=["p"],
                )
                self.assertEqual(set(columns), {("b", ""), ("p", ""), ("q", "L")})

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
                        {("a", ""): both, ("b", ""): both},
                        {
                            ("a", ""): [side * x for x in (1500, 2000, 2500)],
                            ("b", ""): [-side * x for x in (1500, 2000, 2500)],
                        },
                        image={"a": "b", "b": "a"},
                    )
                    self.assertEqual(
                        columns, {("a", ""): [side * 2000], ("b", ""): [-side * 2000]}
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
                    {("a", ""): both, ("b", ""): both},
                    {("a", ""): [-50], ("b", ""): [50]},
                    image={"a": "b", "b": "a"},
                )
                x = max(routing.axis, routing.column_pitch // 2)
                self.assertEqual(columns, {("a", ""): [-x], ("b", ""): [x]})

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
                        **{(net, ""): wide for net in "cdef"},
                        ("a", ""): both,
                        ("b", ""): both,
                    },
                    {
                        ("c", ""): [-near],
                        ("d", ""): [near],
                        ("e", ""): [-far],
                        ("f", ""): [far],
                        ("a", ""): [-near],
                        ("b", ""): [near],
                    },
                    image={"a": "b", "b": "a", "c": "d", "d": "c", "e": "f", "f": "e"},
                )
                self.assertEqual(columns[("c", "")], [-near])
                self.assertEqual(columns[("e", "")], [-far])
                (x,) = columns[("b", "")]
                self.assertEqual(columns[("a", "")], [-x])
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
                        ("c", ""): above,
                        ("d", ""): above,
                        ("a", ""): [("channel", 0), ("channel", 1)],
                        ("b", ""): [("channel", 2), ("channel", 3)],
                    },
                    {
                        ("c", ""): [2000],
                        ("d", ""): [-2000],
                        ("a", ""): [-2000],
                        ("b", ""): [2000],
                    },
                    image={"a": "b", "b": "a", "c": "d", "d": "c"},
                )
                self.assertEqual(columns[("c", "")], [2000])
                (x,) = columns[("b", "")]
                self.assertEqual(abs(x - 2000), pitch)
                self.assertEqual(columns[("a", "")], [-x])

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
                    {("a", ""): both, ("b", ""): both, ("c", ""): both},
                    {("a", ""): [-2000], ("b", ""): [2000], ("c", ""): [2000]},
                    image={"a": "b", "b": "a"},
                )
                self.assertEqual(columns[("b", "")], [2000])
                (c,) = columns[("c", "")]
                self.assertEqual(abs(c - 2000), pitch)

    def test_sides_of_nets_that_cross_keep_twist_from_the_axis(self) -> None:
        """Each side's column is on its side, at least `twist` from the
        axis, at x and -x with its image's other side, and a column pitch
        from the other pair's."""
        sides = [(net, part) for net in ("q", "qb") for part in ("L", "R")]
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                routing = dimensions(tech)
                columns = _placed_columns(
                    tech,
                    {s: [("channel", 1), ("channel", 3)] for s in sides},
                    {s: [-50 if s[1] == "L" else 50] for s in sides},
                    image={"q": "qb", "qb": "q"},
                )
                for net, image in (("q", "qb"), ("qb", "q")):
                    (x,) = columns[(net, "R")]
                    self.assertEqual(columns[(image, "L")], [-x])
                near, far = routing.twist, routing.twist + routing.column_pitch
                self.assertEqual(
                    sorted([columns[("q", "R")][0], columns[("qb", "R")][0]]),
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
                        ("c", ""): [("channel", 0), ("channel", 2)],
                        ("d", ""): [("channel", 1), ("channel", 2)],
                        ("e", ""): [("rail", 2), ("channel", 3)],
                    },
                    {},
                    centred=["c", "d", "e"],
                )
                self.assertEqual(
                    columns,
                    {("c", ""): [0], ("d", ""): [-pitch, pitch], ("e", ""): [0]},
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
                        ("z", ""): [("channel", 0), ("channel", 2)],
                        ("c", ""): [("channel", 1), ("channel", 2)],
                    },
                    {("z", ""): [z], ("c", ""): [0]},
                    centred=["c"],
                )
                self.assertEqual(columns[("z", "")], [z])
                xs = columns[("c", "")]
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
                        ("a", ""): [("channel", 0), ("channel", 1)],
                        ("b", ""): [("channel", 1), ("channel", 2)],
                        ("c", ""): [("rail", 2), ("channel", 3)],
                    },
                    {
                        ("a", ""): [-3000, 1000, 1200],
                        ("b", ""): [1000],
                        ("c", ""): [1000],
                    },
                )
                self.assertEqual(columns[("a", "")], [1000])
                (b,) = columns[("b", "")]
                self.assertEqual(abs(b - 1000), pitch)
                self.assertEqual(columns[("c", "")], [1000])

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
                        ("p", ""): [("channel", 1)],
                        ("q", "L"): [("channel", channel)],
                    }
                    columns = _placed_columns(
                        tech, places, dict.fromkeys(places, [1000]), ports=["p"]
                    )
                    (p,) = columns[("p", "")]
                    (q,) = columns[("q", "L")]
                    self.assertEqual(abs(p - q), pitch)

    # Fails: the search takes the nearest free x, a column pitch to the
    # right, across the axis, so a's left column is right of it, though
    # `mirroring` says that each side of a split net is routed to a column
    # on its side.
    @unittest.expectedFailure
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
                    {("p", ""): wide, ("pp", ""): wide, ("a", "L"): high},
                    {("p", ""): [-900], ("pp", ""): [900], ("a", "L"): [-near]},
                    ports=["p", "pp"],
                    image={"p": "pp", "pp": "p", "a": "b", "b": "a"},
                    count=2,
                )
                self.assertEqual(columns[("p", "")], [-900])
                (x,) = columns[("a", "L")]
                self.assertLess(x, 0)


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
                    tech, {("a", ""): [500, -1000, 2000]}, mates({}), routing
                )
                self.assertEqual(intervals, {("a", ""): (-1000 - half, 2000 + half)})

    def test_a_short_track_is_lengthened_about_its_middle(self) -> None:
        """For the least area of "m2": a track of one strap is longer than
        its via's pad on gf180mcuD, and as long on sky130A."""
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                routing = dimensions(tech)
                half = max(routing.via1_m2.width, routing.via2_m2.width) // 2
                intervals = _intervals(tech, {("a", ""): [5000]}, mates({}), routing)
                x0, x1 = intervals[("a", "")]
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
                    {("a", ""): [x], ("b", ""): [-x], ("c", ""): [x]},
                    mates(image),
                    routing,
                )
                a0, a1 = intervals[("a", "")]
                self.assertEqual(intervals[("b", "")], (-a1, -a0))
                # The space between a's track and b's.
                self.assertGreaterEqual(2 * a0, routing.track_space)
                self.assertGreaterEqual(a1 - a0, routing.min_track)
                c0, c1 = intervals[("c", "")]
                self.assertEqual(c0 + c1, 2 * x)


if __name__ == "__main__":
    unittest.main()
