"""Tests ordering a channel's tracks on indices (`channels`)."""

from __future__ import annotations

import random
import unittest
from collections import defaultdict
from collections.abc import Mapping

from ic.ledare.layout.rows import RowsError, testing
from ic.ledare.layout.rows.channels import Track, assign_tracks
from ic.ledare.layout.rows.dimensions import Dimensions, dimensions
from ic.ledare.layout.rows.mirroring import Seg, label, mates
from ic.ledare.layout.tech import Tech
from ic.ledare.pdk import pdk as pdk_lib


class TracksTest(unittest.TestCase):
    def setUp(self) -> None:
        self.routing = dimensions(Tech(pdk_lib.load("sky130A")))

    def _assign(
        self,
        intervals: dict[str, tuple[int, int]],
        lower: dict[str, list[int]],
        upper: dict[str, list[int]],
        image: dict[str, str] | None = None,
        tiers: dict[str, int] | None = None,
    ) -> dict[str, int]:
        names = image or {}

        def mate(seg: tuple[str, str]) -> tuple[str, str]:
            return (names.get(seg[0], seg[0]), seg[1])

        def segs(values: dict[str, list[int]]) -> dict[tuple[str, str], list[int]]:
            return {(net, ""): xs for net, xs in values.items()}

        channel = assign_tracks(
            3,
            {(net, ""): span for net, span in intervals.items()},
            segs(lower),
            segs(upper),
            mate,
            self.routing,
            {(net, ""): tier for net, tier in (tiers or {}).items()},
        )
        indices = {track.seg[0]: track.index for track in channel.tracks}
        self.assertEqual(channel.count, max(indices.values()) + 1)
        return indices

    def _error(
        self,
        intervals: dict[str, tuple[int, int]],
        lower: dict[str, list[int]],
        upper: dict[str, list[int]],
        image: dict[str, str] | None = None,
    ) -> str:
        """The message of the error that ordering the tracks raises."""
        with self.assertRaises(RowsError) as caught:
            self._assign(intervals, lower, upper, image)
        return str(caught.exception)

    def test_straps_from_below_end_below_those_from_above(self) -> None:
        both = {"a": (0, 2000), "b": (0, 2000)}
        self.assertEqual(
            self._assign(both, {"a": [1000]}, {"b": [1000]}), {"a": 0, "b": 1}
        )
        self.assertEqual(
            self._assign(both, {"b": [1000]}, {"a": [1000]}), {"a": 1, "b": 0}
        )

    def test_straps_meet_closer_than_the_clearance(self) -> None:
        """Left to themselves, b's track, which starts further left, would
        be the lower; a's strap from below puts a's track below it only if
        it is nearer b's strap from above than the clearance, on either
        side."""
        intervals = {"a": (100, 5000), "b": (0, 5000)}
        for name in testing.PDKS:
            self.routing = dimensions(testing.tech(name))
            clearance = self.routing.clearance
            for offset in (clearance - 1, 1 - clearance):
                with self.subTest(name, offset=offset):
                    self.assertEqual(
                        self._assign(intervals, {"a": [2000]}, {"b": [2000 + offset]}),
                        {"a": 0, "b": 1},
                    )
            for offset in (clearance, -clearance):
                with self.subTest(name, offset=offset):
                    self.assertEqual(
                        self._assign(intervals, {"a": [2000]}, {"b": [2000 + offset]}),
                        {"a": 1, "b": 0},
                    )

    def test_a_track_is_above_every_track_whose_straps_meet_its_own(self) -> None:
        """c's straps from above meet a's and b's from below, and b's meet
        a's: c is above both, though it starts furthest left."""
        intervals = {"a": (200, 5000), "b": (100, 5000), "c": (0, 5000)}
        self.assertEqual(
            self._assign(
                intervals,
                {"a": [1000], "b": [3000]},
                {"b": [1000], "c": [1000, 3000]},
            ),
            {"a": 0, "b": 1, "c": 2},
        )

    def test_tracks_of_a_lower_tier_are_below_those_of_a_higher_one(self) -> None:
        """a, b and c could share index 0, but a is of the highest tier and
        c of the lowest: c's track is the lowest, a's the highest, and b,
        which has no tier, is of the middle one, as is d, which shares its
        index."""
        far = 10 * self.routing.pitch
        intervals = {
            "a": (0, 1000),
            "b": (1000 + far, 2000 + far),
            "c": (2 * (1000 + far), 3000 + 2 * far),
            "d": (3 * (1000 + far), 4000 + 3 * far),
        }
        self.assertEqual(
            self._assign(intervals, {}, {}, tiers={"a": 2, "c": 0}),
            {"a": 2, "b": 1, "c": 0, "d": 1},
        )

    def test_straps_order_tracks_before_tiers_do(self) -> None:
        """a is of the lowest tier, but its straps from above meet b's from
        below: b's track is below it all the same."""
        both = {"a": (0, 2000), "b": (0, 2000)}
        self.assertEqual(
            self._assign(both, {"b": [1000]}, {"a": [1000]}, tiers={"a": 0}),
            {"a": 1, "b": 0},
        )

    def test_a_segments_own_straps_dont_order_it(self) -> None:
        self.assertEqual(
            self._assign({"a": (0, 2000)}, {"a": [1000]}, {"a": [1000]}), {"a": 0}
        )

    def test_an_empty_channel_has_no_tracks(self) -> None:
        channel = assign_tracks(0, {}, {}, {}, mates({}), self.routing)
        self.assertEqual((channel.tracks, channel.count), ([], 0))

    def test_each_segment_has_one_track_over_its_interval(self) -> None:
        intervals: dict[Seg, tuple[int, int]] = {
            ("p", ""): (-5000, -1000),
            ("q", ""): (1000, 4000),
            ("r", ""): (-6000, 6000),
        }
        channel = assign_tracks(
            0, intervals, {}, {}, mates({"p": "q", "q": "p"}), self.routing
        )
        self.assertCountEqual(
            channel.tracks,
            [
                Track(("r", ""), -6000, 6000, 0),
                Track(("p", ""), -5000, -1000, 1),
                Track(("q", ""), 1000, 4000, 1),
            ],
        )

    def test_tracks_that_dont_overlap_share_an_index(self) -> None:
        far = 10 * self.routing.pitch
        intervals = {"a": (0, 1000), "b": (1000 + far, 2000 + far)}
        self.assertEqual(self._assign(intervals, {"a": [500]}, {}), {"a": 0, "b": 0})
        # Closer than the space between tracks, they don't.
        intervals = {"a": (0, 1000), "b": (1005, 2000)}
        self.assertEqual(sorted(self._assign(intervals, {}, {}).values()), [0, 1])

    def test_tracks_on_one_index_keep_the_space_of_m2(self) -> None:
        """Tracks share an index if they are the space of "m2" apart, and
        not if they are any nearer, whether or not they are mirror
        images."""
        image = {"p": "q", "q": "p"}
        for name in testing.PDKS:
            self.routing = dimensions(testing.tech(name))
            space = self.routing.track_space
            half = space // 2
            with self.subTest(name):
                self.assertEqual(
                    self._assign({"a": (0, 1000), "b": (1000 + space, 2000)}, {}, {}),
                    {"a": 0, "b": 0},
                )
                self.assertEqual(
                    self._assign({"a": (0, 1000), "b": (999 + space, 2000)}, {}, {}),
                    {"a": 0, "b": 1},
                )
                self.assertEqual(
                    self._assign(
                        {"p": (-2000, -half), "q": (space - half, 2000)}, {}, {}, image
                    ),
                    {"p": 0, "q": 0},
                )
                self.assertEqual(
                    self._assign(
                        {"p": (-2000, -half), "q": (space - half - 1, 2000)},
                        {},
                        {},
                        image,
                    ),
                    {"p": 0, "q": 1},
                )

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

    def test_mirror_images_move_together(self) -> None:
        """Left to themselves, the track that starts furthest left would
        be the lowest: p's and q's in the first case, r's in the second.
        But a strap of either of p and q orders both."""
        image = {"p": "q", "q": "p"}
        pair = {"p": (-5000, -1000), "q": (1000, 5000)}
        self.assertEqual(
            self._assign(
                pair | {"r": (-4000, 4000)}, {"r": [3000]}, {"q": [3000]}, image
            ),
            {"r": 0, "p": 1, "q": 1},
        )
        self.assertEqual(
            self._assign(
                pair | {"r": (-6000, 6000)}, {"q": [3000]}, {"r": [3000]}, image
            ),
            {"p": 0, "q": 0, "r": 1},
        )

    def test_the_sides_of_nets_that_cross_are_mirror_images(self) -> None:
        """q's left side shares an index with qb's right one, and its right
        side with qb's left one, but not with its own left side."""
        intervals: dict[Seg, tuple[int, int]] = {
            ("q", "L"): (-5000, -1000),
            ("qb", "R"): (1000, 5000),
            ("q", "R"): (2000, 3000),
            ("qb", "L"): (-3000, -2000),
        }
        channel = assign_tracks(
            0, intervals, {}, {}, mates({"q": "qb", "qb": "q"}), self.routing
        )
        self.assertEqual(
            {track.seg: track.index for track in channel.tracks},
            {("q", "L"): 0, ("qb", "R"): 0, ("q", "R"): 1, ("qb", "L"): 1},
        )

    def test_a_track_whose_image_is_in_another_channel_is_ordered_alone(
        self,
    ) -> None:
        """p's image, q, has no track in this channel: p's own strap puts
        it below r, which starts further left."""
        self.assertEqual(
            self._assign(
                {"p": (-5000, -1000), "r": (-6000, 6000)},
                {"p": [-3000]},
                {"r": [-3000]},
                {"p": "q", "q": "p"},
            ),
            {"p": 0, "r": 1},
        )

    def test_mirror_images_on_two_tracks_keep_their_straps_apart(self) -> None:
        """Mirror images that overlap are ordered like other tracks: q's
        straps from below end below p's from above."""
        image = {"p": "q", "q": "p"}
        intervals = {"p": (-2000, 500), "q": (-500, 2000)}
        self.assertEqual(
            self._assign(intervals, {"q": [0]}, {"p": [100]}, image), {"q": 0, "p": 1}
        )

    def test_mirror_images_that_overlap_are_ordered_as_two_tracks(self) -> None:
        """p's straps from below meet r's from above, and r's from below
        meet q's from above: p and q overlap, so are on two tracks, and p,
        r, q is an order."""
        self.assertEqual(
            self._assign(
                {"p": (-2000, 500), "q": (-500, 2000), "r": (-3000, 3000)},
                {"p": [-1500], "r": [1500]},
                {"r": [-1500], "q": [1500]},
                {"p": "q", "q": "p"},
            ),
            {"p": 0, "r": 1, "q": 2},
        )

    def test_mirror_images_are_split_clear_of_the_tracks_on_their_index(
        self,
    ) -> None:
        """a takes index 0, and b, which overlaps it, index 1. p and q,
        mirror images that overlap each other, are split before ordering:
        however they are put on indices then, every track keeps clear of
        those on its index."""
        intervals: dict[Seg, tuple[int, int]] = {
            ("a", ""): (0, 1000),
            ("b", ""): (500, 1500),
            ("p", ""): (3000, 6000),
            ("q", ""): (5000, 8000),
        }
        for name in testing.PDKS:
            with self.subTest(name):
                routing = dimensions(testing.tech(name))
                _check(self, intervals, {}, {}, {"p": "q", "q": "p"}, routing)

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

    def test_straps_that_cross_in_a_ring_of_three_are_an_error(self) -> None:
        """a's straps from below meet b's from above, b's meet c's, and c's
        meet a's: no two of them cross each other, but no order works."""
        span = (0, 5000)
        self.assertEqual(
            self._error(
                {"a": span, "b": span, "c": span},
                {"a": [0], "b": [2000], "c": [4000]},
                {"b": [0], "c": [2000], "a": [4000]},
            ),
            "channel 3: the straps of a, b, c cross each other's tracks whichever "
            "way they are ordered",
        )

    def test_mirror_images_arent_split_to_order_their_straps(self) -> None:
        """p's straps from below meet r's from above, and r's from below
        meet q's from above: apart, p, r, q would be an order, but mirror
        images that don't overlap share an index."""
        self.assertEqual(
            self._error(
                {"p": (-5000, -1000), "q": (1000, 5000), "r": (-6000, 6000)},
                {"p": [-3000], "r": [3000]},
                {"r": [-3000], "q": [3000]},
                {"p": "q", "q": "p"},
            ),
            "channel 3: the straps of p/q, r cross each other's tracks whichever "
            "way they are ordered",
        )

    def test_mirror_images_whose_straps_cross_are_an_error(self) -> None:
        """p and q overlap, so are on two tracks, and each one's straps
        from below meet the other's from above."""
        self.assertEqual(
            self._error(
                {"p": (-2000, 500), "q": (-500, 2000)},
                {"p": [-200], "q": [200]},
                {"q": [-200], "p": [200]},
                {"p": "q", "q": "p"},
            ),
            "channel 3: the straps of p, q cross each other's tracks whichever "
            "way they are ordered",
        )

    def test_the_error_names_only_the_tracks_whose_straps_cross(self) -> None:
        """a's and b's straps cross each other's tracks; c's straps from
        above meet a's from below, which only puts c above a."""
        span = (0, 5000)
        self.assertEqual(
            self._error(
                {"a": span, "b": span, "c": span},
                {"a": [0], "b": [3000]},
                {"b": [0], "a": [3000], "c": [0]},
            ),
            "channel 3: the straps of a, b cross each other's tracks whichever "
            "way they are ordered",
        )

    def test_random_channels_keep_the_rules(self) -> None:
        """Of many random channels on each PDK, those whose straps can be
        ordered get tracks that keep the rules (see `_check`), and the
        others are errors."""
        for name in testing.PDKS:
            routing = dimensions(testing.tech(name))
            rng = random.Random(name)
            for trial in range(300):
                intervals, lower, upper, image = _random_channel(rng, routing)
                with self.subTest(name, trial=trial):
                    _check(self, intervals, lower, upper, image, routing)


def _random_channel(
    rng: random.Random, routing: Dimensions
) -> tuple[
    dict[Seg, tuple[int, int]],
    dict[Seg, list[int]],
    dict[Seg, list[int]],
    dict[str, str],
]:
    """A channel of up to two pairs of mirror images, left of the axis and
    right of it, or sometimes reaching across it, so that the two overlap,
    and up to four nets that are their own images, anywhere; sometimes
    also a net whose image is in another channel, the sides of two nets
    that cross the axis, and twins, whose tracks aren't mirror images.
    Each segment has up to two straps from below and two from above, as
    far inside its track as `routing` puts them, so that the straps of
    mirror images whose tracks keep the space of "m2" apart never meet."""
    half = max(routing.via1_m2.width, routing.via2_m2.width) // 2
    keep = -(-routing.track_space // 2)

    def span(x0: int, x1: int) -> tuple[int, int]:
        start = rng.randrange(x0, x1 - 2 * half)
        return start, rng.randrange(start + 2 * half, x1 + 1)

    intervals: dict[Seg, tuple[int, int]] = {}
    image: dict[str, str] = {}
    for k in range(rng.randint(0, 2)):
        x0, x1 = span(-4000, 2000 if rng.random() < 0.3 else -keep)
        intervals[(f"p{k}", "")], intervals[(f"q{k}", "")] = (x0, x1), (-x1, -x0)
        image[f"p{k}"], image[f"q{k}"] = f"q{k}", f"p{k}"
    for k in range(rng.randint(1, 4)):
        intervals[(f"n{k}", "")] = span(-4000, 4000)
    if rng.random() < 0.3:
        intervals[("m", "")] = span(-4000, -keep)
        image["m"], image["mb"] = "mb", "m"
    if rng.random() < 0.3:
        for side, other in (("L", "R"), ("R", "L")):
            x0, x1 = span(-4000, -keep)
            if side == "R":
                x0, x1 = -x1, -x0
            intervals[("s", side)], intervals[("sb", other)] = (x0, x1), (-x1, -x0)
        image["s"], image["sb"] = "sb", "s"
    if rng.random() < 0.3:
        intervals[("t", "")] = span(-4000, 4000)
        intervals[("tb", "")] = span(-4000, 4000)
        image["t"], image["tb"] = "tb", "t"
    lower: dict[Seg, list[int]] = {}
    upper: dict[Seg, list[int]] = {}
    for seg, (x0, x1) in intervals.items():
        for straps in (lower, upper):
            xs = [
                rng.randrange(x0 + half, x1 - half + 1)
                for _ in range(rng.randint(0, 2))
            ]
            if xs:
                straps[seg] = xs
    return intervals, lower, upper, image


def _check(
    test: unittest.TestCase,
    intervals: dict[Seg, tuple[int, int]],
    lower: Mapping[Seg, list[int]],
    upper: Mapping[Seg, list[int]],
    image: Mapping[str, str],
    routing: Dimensions,
) -> None:
    """Checks the tracks that `assign_tracks` puts the channel's segments
    on against what it promises: each segment has one track, over its
    interval; mirror images that keep the space of "m2" apart share an
    index; where a strap from below and one of another segment from above
    are closer than the clearance, the track of the one from below is the
    lower; tracks on one index keep the space of "m2" apart; and no index
    is empty. If there is no such order, it must raise, and name the
    segments whose straps cross each other's tracks (those of units that
    would have to be above themselves), not those only above them."""
    mate = mates(image)
    space = routing.track_space

    def apart(a: Seg, b: Seg) -> bool:
        (a0, a1), (b0, b1) = intervals[a], intervals[b]
        return a1 + space <= b0 or b1 + space <= a0

    # The segments that share an index, by the first of them: mirror
    # images that keep the space of "m2" apart.
    unit = {
        seg: min(seg, mate(seg))
        if mate(seg) in intervals and apart(seg, mate(seg))
        else seg
        for seg in intervals
    }
    above: dict[Seg, set[Seg]] = defaultdict(set)
    for a, xs in lower.items():
        for b, ys in upper.items():
            if unit[a] != unit[b] and any(
                abs(x - y) < routing.clearance for x in xs for y in ys
            ):
                above[unit[a]].add(unit[b])
    # Whether the units can be ordered: take away those with nothing that
    # must be below them until none are left, or none can be taken.
    left = set(unit.values())
    while True:
        free = {u for u in left if not any(u in above[v] for v in left)}
        if not free:
            break
        left -= free
    if left:
        with test.assertRaisesRegex(RowsError, "cross each other's tracks") as caught:
            assign_tracks(1, intervals, lower, upper, mate, routing)
        named = str(caught.exception).split("straps of ")[1].split(" cross ")[0]

        def reaches(u: Seg, target: Seg) -> bool:
            seen: set[Seg] = set()
            stack = list(above[u])
            while stack:
                v = stack.pop()
                if v == target:
                    return True
                if v not in seen:
                    seen.add(v)
                    stack.extend(above[v])
            return False

        crossing = {seg for seg in intervals if reaches(unit[seg], unit[seg])}
        test.assertEqual(
            set(named.replace("/", ", ").split(", ")),
            {label(seg) for seg in crossing},
        )
        return
    channel = assign_tracks(1, intervals, lower, upper, mate, routing)
    tracks = {track.seg: track for track in channel.tracks}
    test.assertEqual(len(channel.tracks), len(intervals))
    test.assertEqual({seg: (t.x0, t.x1) for seg, t in tracks.items()}, intervals)
    index = {seg: t.index for seg, t in tracks.items()}
    for seg in intervals:
        test.assertEqual(index[seg], index[unit[seg]])
    for a, bs in above.items():
        for b in bs:
            test.assertLess(index[a], index[b], (a, b))
    for s in channel.tracks:
        for t in channel.tracks:
            if s.seg < t.seg and s.index == t.index:
                test.assertTrue(apart(s.seg, t.seg), (s, t))
    test.assertEqual(set(index.values()), set(range(channel.count)))


if __name__ == "__main__":
    unittest.main()
