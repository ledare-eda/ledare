"""Tests the crossings of nets that are each other's mirror image
(`crossing`): the tracks each pair of a plan's crossings crosses on, and
its shapes there."""

from __future__ import annotations

import unittest
from collections.abc import Collection, Mapping
from dataclasses import dataclass

from ic.ledare.layout.cell import Shape
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.rows import crossing, testing
from ic.ledare.layout.rows.crossing import Twist
from ic.ledare.layout.rows.dimensions import Dimensions, dimensions
from ic.ledare.layout.rows.mirroring import mates
from ic.ledare.layout.rows.plan import Crossing, Seg
from ic.ledare.layout.tech import Tech

_IMAGE = {"q": "qb", "qb": "q"}


def _crossing(rising: str, falling: str) -> Crossing:
    return Crossing(rising, falling, style="four_tracks", pins="one")


class TwistsTest(unittest.TestCase):
    def test_mixed_styles_use_only_their_own_tracks(self) -> None:
        found = crossing.twists(
            3,
            [
                Crossing("a", "b", style="two_tracks", pins="one"),
                _crossing("c", "d"),
                Crossing("e", "f", style="two_tracks", pins="both"),
            ],
        )
        self.assertEqual(
            found,
            [
                Twist("a", "b", 3, 4, "two_tracks"),
                Twist("c", "d", 5, 7),
                Twist("e", "f", 9, 10, "two_tracks"),
            ],
        )
        self.assertEqual(sum(t.count for t in found), 8)

    def test_two_tracks_join_both_columns_once_on_each_pdk(self) -> None:
        for name in testing.PDKS:
            with self.subTest(name):
                routing = dimensions(testing.tech(name))
                columns = {
                    Seg("a", "L"): [-routing.axis],
                    Seg("a", "R"): [routing.axis + routing.column_pitch],
                    Seg("b", "L"): [-routing.axis - routing.column_pitch],
                    Seg("b", "R"): [routing.axis],
                }
                shapes, meets = crossing.twist_shapes(
                    Twist("a", "b", 0, 1, "two_tracks"),
                    0,
                    routing.pitch,
                    columns,
                    routing,
                )
                self.assertEqual(len(shapes), 2)
                for shape, (net, y) in zip(
                    shapes, (("a", 0), ("b", routing.pitch)), strict=True
                ):
                    self.assertEqual(shape.net, net)
                    self.assertEqual(shape.layer, "m2")
                    self.assertEqual(shape.rect.height, routing.track)
                    self.assertGreaterEqual(shape.rect.width, routing.min_track)
                    for side in ("L", "R"):
                        self.assertEqual(meets[Seg(net, side)], [y])
                        self.assertLess(shape.rect.x0, columns[Seg(net, side)][0])
                        self.assertGreater(shape.rect.x1, columns[Seg(net, side)][0])

    def test_a_pair_crosses_on_four_tracks_from_the_first(self) -> None:
        self.assertEqual(
            crossing.twists(3, [_crossing("q", "qb")]), [Twist("q", "qb", 3, 5)]
        )

    def test_the_net_that_the_plan_says_rises(self) -> None:
        self.assertEqual(
            crossing.twists(0, [_crossing("outp", "outn")]),
            [Twist("outp", "outn", 0, 2)],
        )

    def test_pairs_cross_one_above_the_other(self) -> None:
        """Three pairs from track 5 cross on four tracks each, 5 to 16
        between them, each pair on four tracks next to each other, in the
        plan's order from the lowest up."""
        pairs = [_crossing("c", "cb"), _crossing("a", "ab"), _crossing("eb", "e")]
        self.assertEqual(
            crossing.twists(5, pairs),
            [Twist("c", "cb", 5, 7), Twist("a", "ab", 9, 11), Twist("eb", "e", 13, 15)],
        )

    def test_no_nets_cross_on_no_tracks(self) -> None:
        self.assertEqual(crossing.twists(2, []), [])


@dataclass
class _Crossing:
    """A twist drawn on a PDK, with its columns, shapes, and the y at which
    each column meets them."""

    label: str
    tech: Tech
    routing: Dimensions
    twist: Twist
    lower_y: int
    upper_y: int
    columns: dict[Seg, list[int]]
    shapes: list[Shape]
    meets: dict[Seg, list[int]]

    def tracks(self) -> list[int]:
        """The y of the four tracks' centres, bottom up."""
        pitch = self.routing.pitch
        return [self.lower_y, self.lower_y + pitch, self.upper_y, self.upper_y + pitch]


class TwistShapesTest(unittest.TestCase):
    def _crossings(self, techs: Mapping[str, Tech] | None = None) -> list[_Crossing]:
        """q and qb crossing on each PDK (or with each of `techs`' rules),
        with their upper tracks two or six pitches above the lower ones (the
        innermost pair, or one with another inside it), and with their
        columns where `routing` would put them: mirror images at x and -x,
        q's left column, and so qb's right one, as near the axis as they may
        be or further, and q's right column, and so qb's left one, too."""
        crossings: list[_Crossing] = []
        if techs is None:
            techs = {name: testing.tech(name) for name in testing.PDKS}
        for name, tech in techs.items():
            routing = dimensions(tech)
            near, far = routing.twist, routing.twist + routing.column_pitch
            twist = Twist("q", "qb", 0, 2)
            for left, right in ((near, near), (near, far), (far, near), (5000, far)):
                for gap in (2, 6):
                    columns = _columns(twist, left, right)
                    lower_y = 3000
                    upper_y = lower_y + gap * routing.pitch
                    shapes, meets = crossing.twist_shapes(
                        twist, lower_y, upper_y, columns, routing
                    )
                    crossings.append(
                        _Crossing(
                            f"{name}, columns {left} and {right} from the axis, "
                            f"upper tracks {gap} pitches up",
                            tech,
                            routing,
                            twist,
                            lower_y,
                            upper_y,
                            columns,
                            shapes,
                            meets,
                        )
                    )
        return crossings

    def test_the_two_nets_keep_apart(self) -> None:
        """q and qb cross on four tracks, all on "m2", and never come
        nearer each other than the space of "m2", nor do their columns'
        vias where they meet the tracks."""
        for c in self._crossings():
            with self.subTest(c.label):
                self.assertEqual({s.layer for s in c.shapes}, {"m2"})
                shapes = c.shapes + _pads(c.routing, c.columns, c.meets)
                self.assertEqual(testing.closer(shapes, c.tech.space("m2")), [])

    def test_each_column_meets_the_tracks_its_image_does(self) -> None:
        """Each side's column meets the tracks that its mirror image's
        meets, at their centres, where its via lands on one of its net's
        shapes."""
        for c in self._crossings():
            with self.subTest(c.label):
                self.assertEqual(set(c.meets), set(c.columns))
                mated = mates(c.meets, _IMAGE)
                for s, ys in c.meets.items():
                    self.assertEqual(sorted(ys), sorted(c.meets[mated[s]]))
                    self.assertLessEqual(set(ys), set(c.tracks()))
                for pad in _pads(c.routing, c.columns, c.meets):
                    self.assertTrue(
                        any(
                            s.net == pad.net and s.rect.contains(pad.rect)
                            for s in c.shapes
                        ),
                        pad,
                    )

    def test_each_net_joins_its_two_columns(self) -> None:
        """Each net's shapes and its columns' vias are one piece of "m2"
        and "m3": the two sides of each net are joined, and none of its
        shapes is left apart from them."""
        for c in self._crossings():
            for net in (c.twist.rising, c.twist.falling):
                with self.subTest(c.label, net=net):
                    pads = {
                        side: [
                            p.rect
                            for p in _pads(
                                c.routing,
                                {Seg(net, side): c.columns[Seg(net, side)]},
                                c.meets,
                            )
                        ]
                        for side in ("L", "R")
                    }
                    rects = [s.rect for s in c.shapes if s.net == net]
                    self.assertEqual(
                        _pieces(rects + pads["L"] + pads["R"], pads.values()), 1
                    )

    def test_turned_half_a_turn_with_its_nets_swapped_it_is_its_own_image(
        self,
    ) -> None:
        """Turned half a turn about the middle of the four tracks, halfway
        between the lowest and the highest, with q and qb swapped, the
        crossing's shapes are the same."""
        for c in self._crossings():
            with self.subTest(c.label):
                tracks = c.tracks()
                twice = tracks[0] + tracks[-1]
                shapes = set(c.shapes)
                self.assertEqual({_turned(s, twice, _IMAGE) for s in shapes}, shapes)

    def test_the_lowest_and_highest_tracks_are_mirror_images(self) -> None:
        """Along the lowest and the highest track, next to what is below
        and above the crossing, q's shapes are the mirror image of qb's:
        neither crosses the axis there."""
        for c in self._crossings():
            for y in (c.tracks()[0], c.tracks()[-1]):
                with self.subTest(c.label, y=y):
                    spans = testing.along(c.shapes, y)
                    self.assertEqual(
                        sorted((-x1, -x0) for x0, x1 in spans["q"]), spans["qb"]
                    )

    def test_the_rising_net_steps_up_left_of_the_axis(self) -> None:
        """q, which rises, steps up from the lowest track to the second
        just left of the axis, and crosses the axis on the second; qb steps
        down from the highest track to the third just right of it, and
        crosses it on the third. Neither crosses it on the lowest or the
        highest."""
        for c in self._crossings():
            with self.subTest(c.label):
                low, high, upper, top = c.tracks()
                pitch = c.routing.pitch
                across = {
                    y: sorted(
                        net
                        for net, spans in testing.along(c.shapes, y).items()
                        if any(x0 < 0 < x1 for x0, x1 in spans)
                    )
                    for y in c.tracks()
                }
                self.assertEqual(across, {low: [], high: ["q"], upper: ["qb"], top: []})
                # Between the tracks of each step, only the step.
                steps = testing.along(c.shapes, low + pitch // 2)
                self.assertEqual(list(steps), ["q"])
                ((_, x1),) = steps["q"]
                self.assertLess(x1, 0)
                steps = testing.along(c.shapes, upper + pitch // 2)
                self.assertEqual(list(steps), ["qb"])
                ((x0, _),) = steps["qb"]
                self.assertGreater(x0, 0)

    def test_every_track_is_long_enough_for_the_least_area_of_m2(self) -> None:
        """Every shape has the least area of "m2", and every track the
        least length, even the falling net's on the second track, which to a
        left column as near the axis as it may be would be shorter on
        GF180MCU."""
        for c in self._crossings():
            with self.subTest(c.label):
                for s in c.shapes:
                    self.assertGreaterEqual(s.rect.area, c.tech.area("m2"), s)
                    if s.rect.height == c.routing.track:
                        self.assertGreaterEqual(s.rect.width, c.routing.min_track, s)

    def test_tracks_to_columns_on_either_side_are_lengthened(self) -> None:
        """With ten times sky130A's least area of "m2", the tracks from the
        columns nearest the axis on either side to the axis would be too
        short for it: each is as long as a track must be. (The steps
        between tracks are part of the tracks they join.)"""
        area = 10 * testing.tech("sky130A").area("m2")
        tech = testing.varied("sky130A", {("m2", "min_area_nm2"): area})
        for c in self._crossings({"sky130A, ten times the area of m2": tech}):
            with self.subTest(c.label):
                for s in c.shapes:
                    if s.rect.height == c.routing.track:
                        self.assertGreaterEqual(s.rect.width, c.routing.min_track, s)

    def test_crossings_one_above_the_other_keep_apart(self) -> None:
        """Two pairs, q and qb below, r and rb above, crossing on the eight
        tracks above three others, with their columns a column pitch
        apart: each pair turned half a turn about the middle of its own
        four tracks, with its nets swapped, is its own image, and no two
        nets come nearer each other than the space of "m2"."""
        image = _IMAGE | {"r": "rb", "rb": "r"}
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                routing = dimensions(tech)
                near, apart = routing.twist, routing.column_pitch
                twists = crossing.twists(
                    3, [_crossing("q", "qb"), _crossing("r", "rb")]
                )
                columns: dict[Seg, list[int]] = {}
                for t, k in zip(twists, (2, 0), strict=True):
                    columns |= _columns(t, near + k * apart, near + (k + 1) * apart)
                y0 = 1000
                shapes: list[Shape] = []
                for t in twists:
                    drawn, _ = crossing.twist_shapes(
                        t,
                        y0 + t.lower * routing.pitch,
                        y0 + t.upper * routing.pitch,
                        columns,
                        routing,
                    )
                    twice = 2 * y0 + (2 * t.lower + 3) * routing.pitch
                    self.assertEqual(
                        {_turned(s, twice, image) for s in drawn}, set(drawn)
                    )
                    shapes += drawn
                self.assertEqual(testing.closer(shapes, tech.space("m2")), [])


def _columns(twist: Twist, left: int, right: int) -> dict[Seg, list[int]]:
    """The columns of `twist`'s nets as `routing` puts them, mirror images
    at x and -x: the rising net's left column, and so the falling one's
    right, `left` from the axis, and its right column, and so the falling
    one's left, `right` from it."""
    a, b = twist.rising, twist.falling
    return {
        Seg(a, "L"): [-left],
        Seg(b, "R"): [left],
        Seg(a, "R"): [right],
        Seg(b, "L"): [-right],
    }


def _pads(
    routing: Dimensions,
    columns: Mapping[Seg, list[int]],
    meets: Mapping[Seg, list[int]],
) -> list[Shape]:
    """The "m2" pads of the vias from `columns` up to "m3" where they meet
    the tracks, as `wiring` draws them."""
    return [
        Shape("m2", routing.via2_m2.moved(x, y), s.net)
        for s, xs in columns.items()
        for x in xs
        for y in meets[s]
    ]


def _turned(shape: Shape, twice: int, image: Mapping[str, str]) -> Shape:
    """`shape` turned half a turn about (0, `twice` / 2), on its net's
    image."""
    r = shape.rect
    return Shape(
        shape.layer,
        Rect(-r.x1, twice - r.y1, -r.x0, twice - r.y0),
        image.get(shape.net, shape.net),
    )


def _pieces(rects: list[Rect], joined: Collection[list[Rect]]) -> int:
    """How many pieces `rects` make: those that touch are joined, and so
    are those in each of `joined` (such as the pads of one column's
    vias)."""
    piece = list(range(len(rects)))

    def find(i: int) -> int:
        while piece[i] != i:
            i = piece[i]
        return i

    def join(i: int, j: int) -> None:
        piece[find(i)] = find(j)

    for i, a in enumerate(rects):
        for j, b in enumerate(rects[:i]):
            if a.touches(b):
                join(i, j)
    for group in joined:
        for a in group[1:]:
            join(rects.index(a), rects.index(group[0]))
    return len({find(i) for i in range(len(rects))})


if __name__ == "__main__":
    unittest.main()
