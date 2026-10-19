"""Tests putting a channel's tracks on indices: the generator's order of
them (`generating.order_tracks`), packed by the library
(`channels.pack_tracks`), which together give what the rows engine gave
before it was split (`_assign_tracks`, kept here to check that they do);
and the library's packing of orders that the generator doesn't make."""

from __future__ import annotations

import random
import unittest
from collections import defaultdict
from collections.abc import Mapping, Sequence

from ic.ledare.layout.rows import RowsError, testing
from ic.ledare.layout.rows.channels import PackedChannel, Track, pack_tracks
from ic.ledare.layout.rows.dimensions import Dimensions, dimensions
from ic.ledare.layout.rows.generating import order_tracks
from ic.ledare.layout.rows.mirroring import mates
from ic.ledare.layout.rows.plan import Seg, segs, tracks
from ic.ledare.layout.tech import Tech
from ic.ledare.pdk import pdk as pdk_lib


def _ordered(
    channel: int,
    intervals: Mapping[Seg, tuple[int, int]],
    lower: Mapping[Seg, list[int]],
    upper: Mapping[Seg, list[int]],
    image: Mapping[str, str],
    routing: Dimensions,
    tiers: Mapping[Seg, int] | None = None,
) -> PackedChannel:
    """The channel's tracks as the generator orders them and the library
    packs the order, mirror images by `image`."""
    mated = mates(intervals, image)
    bands = order_tracks(channel, intervals, lower, upper, mated, routing, tiers or {})
    return pack_tracks(bands, intervals, lower, upper, mated, routing)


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

        def whole(values: Mapping[str, list[int]]) -> dict[Seg, list[int]]:
            return {Seg(net): xs for net, xs in values.items()}

        channel = _ordered(
            3,
            {Seg(net): span for net, span in intervals.items()},
            whole(lower),
            whole(upper),
            image or {},
            self.routing,
            {Seg(net): tier for net, tier in (tiers or {}).items()},
        )
        indices = {track.seg.net: track.index for track in channel.tracks}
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

    def test_tracks_that_a_lower_tier_waits_for_go_before_others(self) -> None:
        """z is of the lowest tier, but its straps from above meet a's from
        below, so a's track must be below z's. b's, which has no tier,
        could share a's index, but would then be below z's: a's track is
        the lowest, then z's, and b's above them."""
        intervals = {"z": (-3000, 3000), "a": (-200, 200), "b": (1000, 2500)}
        self.assertEqual(
            self._assign(
                intervals, {"a": [0], "b": [1500]}, {"z": [0]}, tiers={"z": 0}
            ),
            {"a": 0, "z": 1, "b": 2},
        )

    def test_tracks_of_a_tier_go_first_if_others_wait_for_them(self) -> None:
        """As between an OTA's tail and a row of lost nets below it: the
        lost nets' u, y and z are of the highest tier, with straps from
        below; the tail's t, with straps from above that meet u's and y's,
        must be above u's and y's tracks, but not z's. So u's and y's go
        first, though z's is the longest and would come first from the
        left, then t's, and z's is above it. p's and q's, mirror images,
        are below them all."""
        intervals = {
            "u": (-2000, 2000),
            "y": (-500, 500),
            "z": (-7000, 7000),
            "t": (-450, 450),
            "p": (-1100, -900),
            "q": (900, 1100),
        }
        lower = {"u": [-2000, -500], "y": [500], "z": [2000], "p": [-1000], "q": [1000]}
        self.assertEqual(
            self._assign(
                intervals,
                lower,
                {"t": [-450, 450]},
                image={"p": "q", "q": "p"},
                tiers={"u": 2, "y": 2, "z": 2},
            ),
            {"p": 0, "q": 0, "u": 1, "y": 2, "t": 3, "z": 4},
        )

    def test_tracks_that_a_lower_tier_waits_for_go_first_whatever_their_own(
        self,
    ) -> None:
        """x is of the highest tier, but its straps from below meet z's from
        above, and z is of the lowest: x's track must be below z's. y, which
        has no tier and no straps, could go first, but would then be below
        z's, a track of the middle tier below one of the lowest that the
        straps don't put there. A track ranks by the lowest tier that waits
        for it before its own: x's track is the lowest, then z's, and y's
        above them."""
        intervals = {"x": (-3000, 3000), "z": (-3000, 3000), "y": (-1000, 1000)}
        self.assertEqual(
            self._assign(intervals, {"x": [0]}, {"z": [0]}, tiers={"x": 2, "z": 0}),
            {"x": 0, "z": 1, "y": 2},
        )

    def test_a_tracks_own_tier_ranks_it_too(self) -> None:
        """z is of the lowest tier and x of the highest, and z's straps
        from below meet x's from above: z's track must be below x's. If
        only x, which waits for z, ranked z's track, y's, which has no tier
        and no straps, would go first, a track of the middle tier below
        one of the lowest that the straps don't put there. A track's own
        tier ranks it too: z's track is the lowest, then y's, and x's
        above them."""
        intervals = {"x": (-3000, 3000), "z": (-3000, 3000), "y": (-1000, 1000)}
        self.assertEqual(
            self._assign(intervals, {"z": [0]}, {"x": [0]}, tiers={"x": 2, "z": 0}),
            {"z": 0, "y": 1, "x": 2},
        )

    def test_tracks_wait_for_lower_tiers_through_others(self) -> None:
        """x's straps from below meet y's from above, and y's from below
        meet z's from above: x's track must be below y's, and y's below
        z's. z, of the lowest tier, so waits for x, of the highest, through
        y, which has none: x's, y's and z's tracks go first, and w's, which
        has no tier and no straps, above them, though it could have gone
        first."""
        intervals = {
            "x": (-3000, 3000),
            "y": (-2000, 2000),
            "z": (-3000, 3000),
            "w": (-1000, 1000),
        }
        self.assertEqual(
            self._assign(
                intervals,
                {"x": [-1500], "y": [1500]},
                {"y": [-1500], "z": [1500]},
                tiers={"x": 2, "z": 0},
            ),
            {"x": 0, "y": 1, "z": 2, "w": 3},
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
        channel = _ordered(0, {}, {}, {}, {}, self.routing)
        self.assertEqual((channel.tracks, channel.count), ([], 0))

    def test_each_segment_has_one_track_over_its_interval(self) -> None:
        intervals: dict[Seg, tuple[int, int]] = {
            Seg("p"): (-5000, -1000),
            Seg("q"): (1000, 4000),
            Seg("r"): (-6000, 6000),
        }
        channel = _ordered(0, intervals, {}, {}, {"p": "q", "q": "p"}, self.routing)
        self.assertCountEqual(
            channel.tracks,
            [
                Track(Seg("r"), -6000, 6000, 0),
                Track(Seg("p"), -5000, -1000, 1),
                Track(Seg("q"), 1000, 4000, 1),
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
            Seg("q", "L"): (-5000, -1000),
            Seg("qb", "R"): (1000, 5000),
            Seg("q", "R"): (2000, 3000),
            Seg("qb", "L"): (-3000, -2000),
        }
        channel = _ordered(0, intervals, {}, {}, {"q": "qb", "qb": "q"}, self.routing)
        self.assertEqual(
            {track.seg: track.index for track in channel.tracks},
            {Seg("q", "L"): 0, Seg("qb", "R"): 0, Seg("q", "R"): 1, Seg("qb", "L"): 1},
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
            Seg("a"): (0, 1000),
            Seg("b"): (500, 1500),
            Seg("p"): (3000, 6000),
            Seg("q"): (5000, 8000),
        }
        for name in testing.PDKS:
            with self.subTest(name):
                routing = dimensions(testing.tech(name))
                _check(self, intervals, {}, {}, {"p": "q", "q": "p"}, routing, {})

    def test_crossing_straps_are_an_error(self) -> None:
        clear = 10 * self.routing.clearance
        with self.assertRaisesRegex(
            RowsError,
            r"channels\[3\]: the straps of a, b cross each other's tracks whichever way "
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
            "channels[3]: the straps of a, b, c cross each other's tracks whichever "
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
            "channels[3]: the straps of p/q, r cross each other's tracks whichever "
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
            "channels[3]: the straps of p, q cross each other's tracks whichever "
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
            "channels[3]: the straps of a, b cross each other's tracks whichever "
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
                intervals, lower, upper, image, tiers = _random_channel(rng, routing)
                with self.subTest(name, trial=trial):
                    _check(self, intervals, lower, upper, image, routing, tiers)


class EngineTest(unittest.TestCase):
    """The generator's order, packed by the library, against what the rows
    engine gave before it was split (`_assign_tracks`)."""

    def test_the_packed_order_gives_the_engines_tracks(self) -> None:
        """On many random channels with random tiers, on each PDK: every
        track on the index that the engine gave it, and as many indices;
        where the straps can't be ordered, the engine's error. Some of the
        channels' orders are in more than one band."""
        banded = 0
        for name in testing.PDKS:
            routing = dimensions(testing.tech(name))
            rng = random.Random(f"{name} engine")
            for trial in range(600):
                intervals, lower, upper, image, tiers = _random_channel(rng, routing)
                mated = mates(intervals, image)
                with self.subTest(name, trial=trial):
                    try:
                        engine = _assign_tracks(
                            2, intervals, lower, upper, mated, routing, tiers
                        )
                    except RowsError as error:
                        with self.assertRaises(RowsError) as raised:
                            _ordered(2, intervals, lower, upper, image, routing, tiers)
                        self.assertEqual(
                            str(raised.exception),
                            str(error).replace("channel 2:", "channels[2]:", 1),
                        )
                        continue
                    bands = order_tracks(
                        2, intervals, lower, upper, mated, routing, tiers
                    )
                    banded += len(bands) > 1
                    packed = pack_tracks(bands, intervals, lower, upper, mated, routing)
                    self.assertEqual(packed.count, engine.count)
                    self.assertEqual(_indices(packed), _indices(engine))
        self.assertGreater(banded, 100)


def _indices(channel: PackedChannel) -> list[tuple[Seg, int, int, int]]:
    """A channel's tracks, each as its segment, extent and index."""
    return sorted((t.seg, t.x0, t.x1, t.index) for t in channel.tracks)


class PackTest(unittest.TestCase):
    """The library's packing of an order in bands (`pack_tracks`), of
    orders that the generator might not make."""

    def setUp(self) -> None:
        self.routing = dimensions(testing.tech("sky130A"))

    def _pack(
        self,
        order: str,
        intervals: Mapping[str, tuple[int, int]],
        lower: Mapping[str, list[int]] | None = None,
        upper: Mapping[str, list[int]] | None = None,
        image: Mapping[str, str] | None = None,
    ) -> dict[str, int]:
        """Each track's index, by net, of the channel of whole nets'
        `intervals` packed in `order`, bands as `tracks` reads them."""

        def whole(values: Mapping[str, list[int]] | None) -> dict[Seg, list[int]]:
            return {Seg(net): xs for net, xs in (values or {}).items()}

        spans = {Seg(net): span for net, span in intervals.items()}
        channel = pack_tracks(
            tracks(order).bands,
            spans,
            whole(lower),
            whole(upper),
            mates(spans, image or {}),
            self.routing,
        )
        indices = {t.seg.net: t.index for t in channel.tracks}
        self.assertEqual(channel.count, max(indices.values(), default=-1) + 1)
        return indices

    def test_a_band_is_above_the_bands_below(self) -> None:
        """a and b don't overlap, so they share an index in one band, and
        don't in two; c, in the band above, is above b's index though it
        overlaps neither."""
        far = 10 * self.routing.pitch
        intervals = {"a": (0, 1000), "b": (1000 + far, 2000 + far)}
        self.assertEqual(self._pack("a b", intervals), {"a": 0, "b": 0})
        self.assertEqual(self._pack("a / b", intervals), {"a": 0, "b": 1})
        intervals["c"] = (5000 + 2 * far, 6000 + 2 * far)
        self.assertEqual(self._pack("a / b / c", intervals), {"a": 0, "b": 1, "c": 2})

    def test_a_track_is_above_those_listed_before_it_that_it_overlaps(
        self,
    ) -> None:
        """b overlaps a, and c overlaps b but not a: each is on the lowest
        index above those listed before it that it overlaps, so c is on
        a's if it comes before b."""
        intervals = {"a": (0, 1000), "b": (500, 3000), "c": (2000, 4000)}
        self.assertEqual(self._pack("a b c", intervals), {"a": 0, "b": 1, "c": 2})
        self.assertEqual(self._pack("a c b", intervals), {"a": 0, "c": 0, "b": 1})

    def test_a_track_is_above_those_whose_straps_meet_its_own(self) -> None:
        """a's and b's tracks keep the space of "m2" apart, but a's strap
        from below, at its right end, and b's from above, at its left end,
        are nearer than the clearance: b's track is above a's, as a PDK
        whose straps meet beside the tracks would need."""
        space = self.routing.track_space
        intervals = {"a": (0, 1000), "b": (1000 + space, 3000)}
        lower, upper = {"a": [990]}, {"b": [1010 + space]}
        self.assertLess(20 + space, self.routing.clearance)
        self.assertEqual(self._pack("a b", intervals), {"a": 0, "b": 0})
        self.assertEqual(self._pack("a b", intervals, lower, upper), {"a": 0, "b": 1})

    def test_mirror_images_and_twins_share_an_index(self) -> None:
        """p and q are mirror images whose tracks don't overlap, and so are
        x and out, twins, which the library pairs as mirror images: each
        pair shares the index of the first of it, though r, listed between
        p and q, overlaps neither and shares it too."""
        image = {"p": "q", "q": "p", "x": "out", "out": "x"}
        intervals = {
            "p": (-5000, -3000),
            "r": (-1000, 1000),
            "q": (3000, 5000),
            "x": (-5000, -2000),
            "out": (2000, 5000),
        }
        self.assertEqual(
            self._pack("p r q x out", intervals, image=image),
            {"p": 0, "r": 0, "q": 0, "x": 1, "out": 1},
        )

    def test_mirror_images_that_overlap_are_packed_apart(self) -> None:
        image = {"p": "q", "q": "p"}
        intervals = {"p": (-2000, 500), "q": (-500, 2000)}
        self.assertEqual(self._pack("p q", intervals, image=image), {"p": 0, "q": 1})

    def test_a_track_between_mates_that_overlaps_the_later_is_above_both(
        self,
    ) -> None:
        """r, listed between p and q, overlaps q only: it goes above both,
        as q counts as listed where p is."""
        image = {"p": "q", "q": "p"}
        intervals = {"p": (-5000, -3000), "r": (2000, 4000), "q": (3000, 5000)}
        self.assertEqual(
            self._pack("p r q", intervals, image=image), {"p": 0, "q": 0, "r": 1}
        )

    def test_a_track_between_mates_whose_straps_meet_the_later_is_above_both(
        self,
    ) -> None:
        """r, listed between p and q, overlaps neither, but its straps from
        above meet q's from below: it goes above both."""
        image = {"p": "q", "q": "p"}
        space = self.routing.track_space
        intervals = {
            "p": (-5000, -3000),
            "r": (1000, 3000 - space),
            "q": (3000, 5000),
        }
        lower, upper = {"q": [3010]}, {"r": [2990 - space]}
        self.assertEqual(
            self._pack("p r q", intervals, image=image), {"p": 0, "q": 0, "r": 0}
        )
        self.assertEqual(
            self._pack("p r q", intervals, lower, upper, image),
            {"p": 0, "q": 0, "r": 1},
        )

    def test_a_listed_twin_without_a_track_is_skipped(self) -> None:
        """out is listed, but has no track in the channel (its twin's
        image doesn't reach its column there)."""
        image = {"x": "out", "out": "x"}
        intervals = {"x": (-5000, -2000), "a": (-1000, 1000)}
        self.assertEqual(
            self._pack("x out / a", intervals, image=image), {"x": 0, "a": 1}
        )

    def test_a_channel_without_tracks_has_no_indices(self) -> None:
        channel = pack_tracks((), {}, {}, {}, {}, self.routing)
        self.assertEqual((channel.tracks, channel.count), ([], 0))
        channel = pack_tracks(((),), {}, {}, {}, {}, self.routing)
        self.assertEqual((channel.tracks, channel.count), ([], 0))

    def test_segments_are_packed_by_their_parts(self) -> None:
        """q's left side is the mirror image of qb's right one."""
        spans = {
            Seg("q", "L"): (-5000, -1000),
            Seg("qb", "R"): (1000, 5000),
            Seg("q", "R"): (500, 4000),
        }
        mated = mates(spans, {"q": "qb", "qb": "q"})
        channel = pack_tracks(
            (segs("q(L) q(R) qb(R)"),), spans, {}, {}, mated, self.routing
        )
        self.assertEqual(
            {t.seg: t.index for t in channel.tracks},
            {Seg("q", "L"): 0, Seg("qb", "R"): 0, Seg("q", "R"): 1},
        )


def _assign_tracks(
    channel: int,
    intervals: dict[Seg, tuple[int, int]],
    lower: Mapping[Seg, list[int]],
    upper: Mapping[Seg, list[int]],
    mated: Mapping[Seg, Seg],
    routing: Dimensions,
    tiers: Mapping[Seg, int] | None = None,
) -> PackedChannel:
    """The rows engine's `channels.assign_tracks` as it was before the
    engine was split, with the mirror images as a mapping: what the
    generator's order, packed by the library, must give."""
    spacing = routing.track_space

    def overlap(a: tuple[int, int], b: tuple[int, int]) -> bool:
        return a[0] < b[1] + spacing and b[0] < a[1] + spacing

    def tier(unit: tuple[Seg, ...]) -> int:
        return max((tiers or {}).get(seg, 1) for seg in unit)

    units: list[tuple[Seg, ...]] = []
    done: set[Seg] = set()
    for seg in sorted(intervals):
        if seg in done:
            continue
        other = mated.get(seg, seg)
        unit = (
            (seg,)
            if other == seg
            or other not in intervals
            or overlap(intervals[seg], intervals[other])
            else tuple(sorted((seg, other)))
        )
        units.append(unit)
        done.update(unit)
    unit_of = {seg: unit for unit in units for seg in unit}
    must_be_below: dict[tuple[Seg, ...], set[tuple[Seg, ...]]] = defaultdict(set)
    for a, xs in lower.items():
        for b, ys in upper.items():
            if unit_of[a] != unit_of[b] and any(
                abs(x - y) < routing.clearance for x in xs for y in ys
            ):
                must_be_below[unit_of[b]].add(unit_of[a])
    above: dict[tuple[Seg, ...], set[tuple[Seg, ...]]] = defaultdict(set)
    for unit, below in must_be_below.items():
        for other in below:
            above[other].add(unit)

    def rank(unit: tuple[Seg, ...]) -> tuple[int, int]:
        seen, stack = {unit}, [unit]
        while stack:
            for other in above[stack.pop()] - seen:
                seen.add(other)
                stack.append(other)
        return min(tier(u) for u in seen), tier(unit)

    ranks = {unit: rank(unit) for unit in units}
    assigned: dict[tuple[Seg, ...], int] = {}
    index = 0
    remaining = list(units)
    while remaining:
        ready = [u for u in remaining if all(p in assigned for p in must_be_below[u])]
        if ready:
            lowest = min(ranks[u] for u in ready)
            ready = [u for u in ready if ranks[u] == lowest]
        if not ready:
            names = ", ".join(
                "/".join(str(seg) for seg in u)
                for u in _on_cycles(remaining, must_be_below)
            )
            raise RowsError(
                f"channel {channel}: the straps of {names} cross each other's "
                "tracks whichever way they are ordered"
            )
        ready.sort(key=lambda u: min(intervals[seg][0] for seg in u))
        taken: list[tuple[int, int]] = []
        for unit in ready:
            spans = [intervals[seg] for seg in unit]
            if any(overlap(s, t) for s in spans for t in taken):
                continue
            taken.extend(spans)
            assigned[unit] = index
            remaining.remove(unit)
        index += 1
    result = PackedChannel()
    for unit, i in assigned.items():
        for seg in unit:
            x0, x1 = intervals[seg]
            result.tracks.append(Track(seg, x0, x1, i))
    result.count = max(assigned.values(), default=-1) + 1
    return result


def _on_cycles(
    units: Sequence[tuple[Seg, ...]],
    below: Mapping[tuple[Seg, ...], set[tuple[Seg, ...]]],
) -> list[tuple[Seg, ...]]:
    """`channels._on_cycles` as it was before the engine was split."""
    found: list[tuple[Seg, ...]] = []
    for unit in units:
        seen: set[tuple[Seg, ...]] = set()
        stack = list(below.get(unit, ()))
        while stack:
            other = stack.pop()
            if other == unit:
                found.append(unit)
                break
            if other not in seen:
                seen.add(other)
                stack.extend(below.get(other, ()))
    return found


def _random_channel(
    rng: random.Random, routing: Dimensions
) -> tuple[
    dict[Seg, tuple[int, int]],
    dict[Seg, list[int]],
    dict[Seg, list[int]],
    dict[str, str],
    dict[Seg, int],
]:
    """A channel of up to two pairs of mirror images, left of the axis and
    right of it, or sometimes reaching across it, so that the two overlap,
    and up to four nets that are their own images, anywhere; sometimes
    also a net whose image is in another channel, the sides of two nets
    that cross the axis, and twins, whose tracks aren't mirror images.
    Each segment has up to two straps from below and two from above, as
    far inside its track as `routing` puts them, so that the straps of
    mirror images whose tracks keep the space of "m2" apart never meet.
    Most of the nets that are their own images, and sometimes the twins
    (both of one), are of tier 0 or 2, as `routing` puts lost nets'."""
    half = max(routing.via1_m2.width, routing.via2_m2.width) // 2
    keep = -(-routing.track_space // 2)

    def span(x0: int, x1: int) -> tuple[int, int]:
        start = rng.randrange(x0, x1 - 2 * half)
        return start, rng.randrange(start + 2 * half, x1 + 1)

    intervals: dict[Seg, tuple[int, int]] = {}
    image: dict[str, str] = {}
    for k in range(rng.randint(0, 2)):
        x0, x1 = span(-4000, 2000 if rng.random() < 0.3 else -keep)
        intervals[Seg(f"p{k}")], intervals[Seg(f"q{k}")] = (x0, x1), (-x1, -x0)
        image[f"p{k}"], image[f"q{k}"] = f"q{k}", f"p{k}"
    for k in range(rng.randint(1, 4)):
        intervals[Seg(f"n{k}")] = span(-4000, 4000)
    if rng.random() < 0.3:
        intervals[Seg("m")] = span(-4000, -keep)
        image["m"], image["mb"] = "mb", "m"
    if rng.random() < 0.3:
        for side, other in (
            (Seg("s", "L"), Seg("sb", "R")),
            (Seg("s", "R"), Seg("sb", "L")),
        ):
            x0, x1 = span(-4000, -keep)
            if side.part == "R":
                x0, x1 = -x1, -x0
            intervals[side], intervals[other] = (x0, x1), (-x1, -x0)
        image["s"], image["sb"] = "sb", "s"
    if rng.random() < 0.3:
        intervals[Seg("t")] = span(-4000, 4000)
        intervals[Seg("tb")] = span(-4000, 4000)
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
    tiers: dict[Seg, int] = {}
    for seg in intervals:
        if seg.net.startswith("n") and rng.random() < 0.7:
            tiers[seg] = rng.choice((0, 2))
    if Seg("t") in intervals and rng.random() < 0.5:
        tiers[Seg("t")] = tiers[Seg("tb")] = rng.choice((0, 2))
    return intervals, lower, upper, image, tiers


def _check(
    test: unittest.TestCase,
    intervals: dict[Seg, tuple[int, int]],
    lower: Mapping[Seg, list[int]],
    upper: Mapping[Seg, list[int]],
    image: Mapping[str, str],
    routing: Dimensions,
    tiers: Mapping[Seg, int],
) -> None:
    """Checks the tracks that the generator's order, packed, puts the
    channel's segments on against what it promises: each segment has one
    track, over its interval; mirror images that keep the space of "m2"
    apart share an index; where a strap from below and one of another
    segment from above are closer than the clearance, the track of the one
    from below is the lower; tracks on one index keep the space of "m2"
    apart, and are of one tier (`tiers`, the middle one, 1, for segments
    not in it); a track is below one of a lower tier only if the straps
    put it below a track of that tier or lower, directly or through
    others; and no index is empty. If there is no such order, it must
    raise, and name the segments whose straps cross each other's tracks
    (those of units that would have to be above themselves), not those
    only above them."""
    mated = mates(intervals, image)
    space = routing.track_space

    def apart(a: Seg, b: Seg) -> bool:
        (a0, a1), (b0, b1) = intervals[a], intervals[b]
        return a1 + space <= b0 or b1 + space <= a0

    # The segments that share an index, by the first of them: mirror
    # images that keep the space of "m2" apart.
    unit = {
        seg: min(seg, mated.get(seg, seg))
        if mated.get(seg, seg) in intervals and apart(seg, mated.get(seg, seg))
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

    def reach(u: Seg) -> set[Seg]:
        """The units whose tracks u's must be below, directly or through
        others."""
        seen: set[Seg] = set()
        stack = list(above[u])
        while stack:
            v = stack.pop()
            if v not in seen:
                seen.add(v)
                stack.extend(above[v])
        return seen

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
            _ordered(1, intervals, lower, upper, image, routing, tiers)
        named = str(caught.exception).split("straps of ")[1].split(" cross ")[0]
        crossing = {seg for seg in intervals if unit[seg] in reach(unit[seg])}
        test.assertEqual(
            set(named.replace("/", ", ").split(", ")),
            {str(seg) for seg in crossing},
        )
        return
    channel = _ordered(1, intervals, lower, upper, image, routing, tiers)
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
    # A unit's tier, as the generator takes it: its segments' highest.
    tier = {
        u: max(tiers.get(seg, 1) for seg in intervals if unit[seg] == u)
        for u in set(unit.values())
    }
    for a in tier:
        for b in tier:
            if index[a] == index[b]:
                test.assertEqual(tier[a], tier[b], (a, b))
            elif index[a] < index[b] and tier[a] > tier[b]:
                test.assertTrue(any(tier[c] <= tier[b] for c in reach(a)), (a, b))
    test.assertEqual(set(index.values()), set(range(channel.count)))


if __name__ == "__main__":
    unittest.main()
