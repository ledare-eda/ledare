"""Tests where cuts fit within the shapes that a cut lands on
(cut_room.py): as many as fit, centred, where the lowering draws a
contact's via, and two wherever the redundant cuts' check finds room for
two, on GF180MCU's via1: 0.26 um, 0.26 um apart, enclosed by m1 by 0 on
its sides and 0.06 at its ends, and by m2 by 0.01 and 0.06; and refused
where cuts at a pitch that isn't positive would stand on each other."""

from __future__ import annotations

import random
import unittest
from collections.abc import Callable

from ic.ledare.layout.errors import LayoutError
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.routing.lowering import cut_room
from ic.ledare.layout.routing.lowering.cut_room import Enclosures
from ic.ledare.layout.tech import Tech
from ic.ledare.pdk import pdk as pdk_lib

TECH = Tech(pdk_lib.load("gf180mcuD"))
VIA1 = TECH.cut("via1")
SIZE, SPACE = VIA1.size_nm, VIA1.space_nm
PITCH = SIZE + SPACE
ENCLOSURES = Enclosures(
    below=(TECH.enclosure("m1", "via1").sides, TECH.enclosure("m1", "via1").ends),
    above=(TECH.enclosure("m2", "via1").sides, TECH.enclosure("m2", "via1").ends),
)
assert ENCLOSURES == Enclosures(below=(0, 60), above=(10, 60))

# A matched gate's head on gf180mcuD, 0.46 um of m1, and an m2 track of
# its least width running along it, within its height.
HEAD_HEIGHT = 460
TRACK = Rect(-20_000, 90, 20_000, 370)


def _places(
    lows: list[Rect],
    highs: list[Rect],
    others: list[Rect] | None = None,
    origin: Rect | None = None,
) -> list[tuple[int, int]]:
    """The places of cuts within `lows` and `highs`, replacing the single
    cut `origin`, by default centred on the first low across and the first
    high along, on the grid."""
    return cut_room.places(
        lows,
        highs,
        others or [],
        SIZE,
        SPACE,
        ENCLOSURES,
        TECH.grid,
        origin
        or Rect.centered(
            lows[0].cx // TECH.grid * TECH.grid,
            highs[0].cy // TECH.grid * TECH.grid,
            SIZE,
            SIZE,
        ),
        array_space=VIA1.array_space_nm,
        array_cuts=VIA1.array_cuts,
    )


def _fits(lows: list[Rect], highs: list[Rect], others: list[Rect]) -> bool:
    return cut_room.fits(lows, highs, others, SIZE, SPACE, ENCLOSURES)


class PlacesTest(unittest.TestCase):
    def test_a_head_and_a_track_along_it_hold_as_many_as_fit_centred(self) -> None:
        """A head 1.4 um wide holds three cuts under the track along it,
        centred in it, the track's sides enclosing them across."""
        head = Rect(-700, 0, 700, HEAD_HEIGHT)
        found = _places([head], [TRACK])
        self.assertEqual(found, [(-650, 100), (-130, 100), (390, 100)])

    def test_what_stands_off_the_grid_is_refused(self) -> None:
        """A shape or the single cut off the grid, or the cut's size, is a
        LayoutError, a refusal of the request's geometry, in the words that
        the Rust's `Refused` gives too."""
        head = Rect(-700, 0, 700, HEAD_HEIGHT)
        origin = Rect(-130, 100, -130 + SIZE, 100 + SIZE)
        for lows, size, words in (
            (
                [Rect(1, 0, 1000, 460)],
                SIZE,
                "(0.001, 0)-(1, 0.46) um is off the 5 nm grid",
            ),
            ([head], SIZE + 2, "the cut or its bounds are off the 5 nm grid"),
        ):
            with self.subTest(words=words):
                with self.assertRaises(LayoutError) as raised:
                    cut_room.places(
                        lows, [TRACK], [], size, SPACE, ENCLOSURES, TECH.grid, origin
                    )
                self.assertEqual(str(raised.exception), words)

    def test_room_for_one_is_none(self) -> None:
        """A head a grid step short of two cuts and their space holds one,
        which is no place: the single cut stays where it is."""
        head = Rect(0, 0, 2 * SIZE + SPACE - TECH.grid, HEAD_HEIGHT)
        self.assertEqual(_places([head], [TRACK]), [])
        self.assertEqual(len(_places([head.grown(TECH.grid, 0)], [TRACK])), 2)

    def test_none_fits_across_shapes_that_don_t_overlap(self) -> None:
        self.assertEqual(
            _places([Rect(0, 0, 2000, HEAD_HEIGHT)], [Rect(3000, 90, 6000, 370)]), []
        )

    def test_a_cut_near_takes_its_places(self) -> None:
        """Another cut beside the head, nearer than the space to its last
        place, leaves the places that it doesn't stand near."""
        head = Rect(-700, 0, 700, HEAD_HEIGHT)
        other = Rect(700 + 100, 100, 700 + 100 + SIZE, 100 + SIZE)
        found = _places([head], [TRACK], [other])
        self.assertEqual(len(found), 2)
        for x, _ in found:
            self.assertGreaterEqual(other.x0 - (x + SIZE), SPACE)

    def test_mirror_images_hold_mirror_images(self) -> None:
        """A head and its mirror image about x = 0, each under its single
        cut's mirror image, hold mirror images, with an even slack."""
        head = Rect(1000, 0, 3000, HEAD_HEIGHT)
        self._mirrored(head, Rect(1200, 100, 1200 + SIZE, 100 + SIZE), 4)

    def test_mirror_images_hold_mirror_images_with_an_odd_slack(self) -> None:
        """A head 1.995 um long leaves an odd number of grid steps of slack
        about its four cuts, which the centring rounds towards the single
        cut that they replace, so its mirror image rounds the other way:
        the cuts are mirror images still, not a grid step apart."""
        head = Rect(1000, 0, 2995, HEAD_HEIGHT)
        slack = head.width - SIZE - 3 * PITCH
        self.assertEqual((slack // TECH.grid) % 2, 1)
        self._mirrored(head, Rect(1200, 100, 1200 + SIZE, 100 + SIZE), 4)

    def _mirrored(self, head: Rect, single: Rect, count: int) -> None:
        def mirror(r: Rect) -> Rect:
            return Rect(-r.x1, r.y0, -r.x0, r.y1)

        found = _places([head], [TRACK], origin=single)
        self.assertEqual(len(found), count)
        self.assertEqual(
            sorted((-x - SIZE, y) for x, y in found),
            sorted(_places([mirror(head)], [TRACK], origin=mirror(single))),
        )

    def test_an_array_keeps_the_array_space(self) -> None:
        """Wide shapes that hold four cuts each way keep them V1.2b's 0.36 um
        apart, which fits fewer than 0.26 would."""
        side = 4 * SIZE + 3 * SPACE + 2 * 60
        wide = Rect(0, 0, side, side)
        found = _places([wide], [wide])
        self.assertEqual(len(found), 9)
        xs = sorted({x for x, _ in found})
        self.assertEqual(xs[1] - xs[0], SIZE + VIA1.array_space_nm)

    def test_a_place_beyond_the_range_of_the_head_and_the_track(self) -> None:
        """A via at its track's end, whose pad on m2 encloses its cut where
        the track alone doesn't: its place and one in the head under the
        track, a pitch away, are two, where the head and the track hold one
        alone."""
        cut = Rect(0, 100, SIZE, 100 + SIZE)
        pad = Rect(-60, 90, SIZE + 60, 370)
        track = Rect(-20_000, 90, SIZE + 10, 370)
        head = Rect(-SPACE - SIZE - 40, 0, SIZE + 60, HEAD_HEIGHT)
        found = _places([head], [track, pad], origin=cut)
        self.assertEqual(len(found), 2)
        self.assertIn((cut.x0, cut.y0), found)
        self.assertEqual(_places([head], [track], origin=cut), [])

    def test_two_wherever_fits_finds_room_for_two(self) -> None:
        """On shapes made up at random, some big enough for arrays of 4 x 4
        cuts or more, the places are two or more exactly where `fits` finds
        room for two, so that the lowering draws two wherever the redundant
        cuts' check would, on the shapes that both see; each is on the
        grid, within one of the shapes below and one above that overlap by
        their enclosures, and the space from the others and from each other,
        the array's where the places are an array."""
        rng = random.Random(0)

        def rect(scale: int) -> Rect:
            x, y = rng.randrange(0, 2000, 5), rng.randrange(0, 2000, 5)
            return Rect(
                x, y, x + rng.randrange(5, scale, 5), y + rng.randrange(5, scale, 5)
            )

        def cut() -> Rect:
            x, y = rng.randrange(0, 2000, 5), rng.randrange(0, 2000, 5)
            return Rect(x, y, x + SIZE, y + SIZE)

        agreed = {True: 0, False: 0}
        arrays = 0
        for case in range(600):
            scale = 4000 if case % 3 == 0 else 1600
            lows = [rect(scale) for _ in range(rng.randrange(1, 4))]
            highs = [rect(scale) for _ in range(rng.randrange(1, 4))]
            others = [cut() for _ in range(rng.randrange(0, 4))]
            found = _places(lows, highs, others, origin=cut())
            fits = _fits(lows, highs, others)
            self.assertEqual(len(found) >= 2, fits, (lows, highs, others, found))
            agreed[fits] += 1
            within = cut_room.ranges(lows, highs, SIZE, ENCLOSURES)
            array = cut_room.is_array(found, VIA1.array_cuts)
            arrays += array
            apart = VIA1.array_space_nm if array else SPACE
            for i, (x, y) in enumerate(found):
                self.assertEqual((x % TECH.grid, y % TECH.grid), (0, 0))
                self.assertTrue(
                    any(x0 <= x <= x1 and y0 <= y <= y1 for x0, y0, x1, y1 in within),
                    ((x, y), lows, highs),
                )
                self.assertTrue(cut_room.clear((x, y), others, SIZE, SPACE))
                rest = [Rect(u, v, u + SIZE, v + SIZE) for u, v in found[i + 1 :]]
                self.assertTrue(cut_room.clear((x, y), rest, SIZE, apart))
        # Both outcomes are tested, many times, and arrays too.
        self.assertGreater(min(agreed.values()), 50, agreed)
        self.assertGreater(arrays, 10)


# Cases that reviews of !310 found off their mirror images, each shapes
# below, shapes above, the single cut that their cuts replace and other
# cuts. Two ranges of one pair of shapes that tied, a grid step apart:
# a head, its track and the single cut.
TIED_RANGES = (
    [Rect(2920, 0, 3155, 260)],
    [Rect(2920, 0, 3185, 260)],
    Rect(2960, 0, 2960 + SIZE, SIZE),
    [],
)
# And two other cuts whose centroid is on the axis between two places but
# which aren't mirror images, when the ranking summed their distances.
CENTRED_OTHERS = (
    [Rect(-400, -300, 400, 300)],
    [Rect(-500, -310, 500, 310)],
    Rect(-730, -130, -470, 130),
    [Rect(-1200, -30, -940, 230), Rect(-900, -230, -640, 30)],
)

# And a configuration symmetric about the diagonal y = x, whose places
# that tie on every distance aren't mirror images about x or y.
DIAGONAL = (
    [Rect(185, 20, 1695, 515), Rect(20, 185, 515, 1695)],
    [Rect(180, 5, 1695, 545), Rect(5, 180, 545, 1695)],
    Rect(-170, -170, 90, 90),
    [],
)

# How many cases the mirror test draws: the review found 3 of 20,000 such
# cases off their mirror images before ties between ranges were broken by
# what mirrors.
MIRROR_CASES = 20_000

# How many it draws of each of five symmetries: about the single cut's
# diagonal, a quarter turn, about its vertical, about its horizontal, and
# about both. A configuration symmetric about the diagonal must still give
# a mirror image of its places in its mirror image, and one that is its own
# mirror image must give places that are their own mirror images too,
# except where no two such places fit (`EXCEPTIONS`).
SYMMETRIC_CASES = 200

# At most one in this many configurations that are their own mirror images
# may have no fill of two that is its own mirror image too, the claim's one
# exception. It bounds this test's cases, 47 of 801 when it was set:
# tighter configurations than these reach more than one in ten, so it
# isn't a bound of the rule's.
EXCEPTIONS = 10

_Case = tuple[list[Rect], list[Rect], Rect, list[Rect]]


def _mirrored(r: Rect, axis: int) -> Rect:
    """``r``'s mirror image about x = 0 (``axis`` 0), else about y = 0."""
    if axis == 0:
        return Rect(-r.x1, r.y0, -r.x0, r.y1)
    return Rect(r.x0, -r.y1, r.x1, -r.y0)


def _length(rng: random.Random) -> int:
    """A random length along a shape, on the grid."""
    return rng.randrange(SIZE, 5 * PITCH, TECH.grid)


def _width(rng: random.Random) -> int:
    """A random width across a shape, on the grid."""
    return rng.randrange(SIZE, 2 * PITCH, TECH.grid)


def _near(rng: random.Random, r: Rect, dx: int, dy: int) -> Rect:
    """A random shape whose corner is within ``dx`` and ``dy`` of ``r``'s."""
    grid = TECH.grid
    x0 = r.x0 + rng.randrange(-dx, dx, grid)
    y0 = r.y0 + rng.randrange(-dy, dy, grid)
    return Rect(x0, y0, x0 + _length(rng), y0 + _width(rng))


def _case(rng: random.Random, i: int) -> _Case:
    """A random case: a head, with a second below it in a third of the
    cases, a track along it, with a second above it in another third, the
    single cut on the head and up to two other cuts near it."""
    grid = TECH.grid
    x, y = rng.randrange(0, 2000, grid), rng.randrange(0, 2000, grid)
    low = Rect(x, y, x + _length(rng), y + _width(rng))
    lows = [low] + ([_near(rng, low, PITCH, PITCH)] if i % 3 == 1 else [])
    highs = [_near(rng, low, PITCH, 60)]
    highs += [_near(rng, highs[0], PITCH, PITCH)] if i % 3 == 2 else []
    ox = rng.randrange(low.x0, low.x1, grid)
    oy = rng.randrange(low.y0, low.y1, grid)
    others = [
        Rect(u, v, u + SIZE, v + SIZE)
        for u, v in (
            (
                rng.randrange(low.x0 - PITCH, low.x1 + PITCH, grid),
                rng.randrange(low.y0 - PITCH, low.y1 + PITCH, grid),
            )
            for _ in range(rng.randrange(0, 3))
        )
    ]
    return lows, highs, Rect(ox, oy, ox + SIZE, oy + SIZE), others


def _diagonal(r: Rect) -> Rect:
    """``r``'s mirror image about the diagonal through the origin."""
    return Rect(r.y0, r.x0, r.y1, r.x1)


def _symmetric(rng: random.Random, i: int) -> _Case:
    """Shapes and other cuts about a single cut, with their images
    about the diagonal through its centre, turned a quarter about
    it three times, or mirrored about its vertical, its horizontal
    or both, by turns."""
    grid = TECH.grid
    d = rng.randrange(-PITCH, 2 * PITCH, grid)
    origin = Rect(d, d, d + SIZE, d + SIZE)
    bar = _near(rng, origin, 2 * PITCH, PITCH)
    track = Rect(bar.x0 - 10, bar.y0 - 10, bar.x1 + 10, bar.y1 + 10)
    u = rng.randrange(-2 * PITCH, 3 * PITCH, grid)
    v = rng.randrange(-2 * PITCH, 3 * PITCH, grid)
    other = Rect(u, v, u + SIZE, v + SIZE)
    # Twice the single cut's centre, (c, c).
    c = 2 * d + SIZE

    def turn(r: Rect) -> Rect:
        return Rect(c - r.y1, r.x0, c - r.y0, r.x1)

    def across(r: Rect) -> Rect:
        return Rect(c - r.x1, r.y0, c - r.x0, r.y1)

    def along(r: Rect) -> Rect:
        return Rect(r.x0, c - r.y1, r.x1, c - r.y0)

    def half(r: Rect) -> Rect:
        return turn(turn(r))

    def three(r: Rect) -> Rect:
        return turn(half(r))

    def both(r: Rect) -> Rect:
        return across(along(r))

    kinds: list[list[Callable[[Rect], Rect]]] = [
        [_diagonal],
        [turn, half, three],
        [across],
        [along],
        [across, along, both],
    ]
    images = kinds[i % 5]

    def all_of(r: Rect) -> list[Rect]:
        return [r, *(image(r) for image in images)]

    return all_of(bar), all_of(track), origin, all_of(other)


def _own_images(case: _Case) -> list[tuple[int | None, int | None]]:
    """The mirror images about the single cut's centre, twice its
    coordinates about its vertical, its horizontal or both, under
    which the configuration is its own image."""
    lows, highs, origin, others = case
    cx, cy = origin.x0 + origin.x1, origin.y0 + origin.y1

    def flipped(r: Rect, fx: int | None, fy: int | None) -> Rect:
        x0, x1 = (fx - r.x1, fx - r.x0) if fx is not None else (r.x0, r.x1)
        y0, y1 = (fy - r.y1, fy - r.y0) if fy is not None else (r.y0, r.y1)
        return Rect(x0, y0, x1, y1)

    def seen(rs: list[Rect]) -> list[tuple[int, int, int, int]]:
        return sorted((r.x0, r.y0, r.x1, r.y1) for r in rs)

    return [
        (fx, fy)
        for fx, fy in ((cx, None), (None, cy), (cx, cy))
        if all(
            seen([flipped(r, fx, fy) for r in rs]) == seen(rs)
            for rs in (lows, highs, others)
        )
    ]


class MirrorTest(unittest.TestCase):
    def test_mirror_images_of_random_heads_hold_mirror_images(self) -> None:
        """Heads, tracks along them, the single cut that their cuts replace
        and other cuts near, made up at random on the grid, a third of the
        cases with two shapes below and a third with two above, and cases
        symmetric about the diagonal through the single cut or turned a
        quarter about it, and their mirror images about x = 0 and about
        y = 0: the places are mirror images too, the reviewed cases among
        them."""
        rng = random.Random(1)
        cases = [TIED_RANGES, CENTRED_OTHERS, DIAGONAL]
        cases += [_case(rng, i) for i in range(MIRROR_CASES)]
        cases += [_symmetric(rng, i) for i in range(5 * SYMMETRIC_CASES)]
        placed = exceptions = selves = 0
        for lows, highs, origin, others in cases:
            found = _places(lows, highs, others, origin)
            placed += len(found) >= 2
            # The places are two or more exactly where `fits` finds room
            # for two, whatever the configuration's symmetry.
            self.assertEqual(
                len(found) >= 2,
                _fits(lows, highs, others),
                (lows, highs, origin, others, found),
            )
            own = _own_images((lows, highs, origin, others))
            selves += bool(own)
            have = set(found)
            if not all(
                (
                    fx - x - SIZE if fx is not None else x,
                    fy - y - SIZE if fy is not None else y,
                )
                in have
                for x, y in found
                for fx, fy in own
            ):
                # Its own mirror image, with no fill of two that is too:
                # the claim's one exception.
                exceptions += 1
                continue
            for axis in (0, 1):
                image = _places(
                    [_mirrored(r, axis) for r in lows],
                    [_mirrored(r, axis) for r in highs],
                    [_mirrored(o, axis) for o in others],
                    _mirrored(origin, axis),
                )
                expected = sorted(
                    (-p[0] - SIZE, p[1]) if axis == 0 else (p[0], -p[1] - SIZE)
                    for p in found
                )
                self.assertEqual(
                    sorted(image), expected, (lows, highs, origin, others, axis)
                )
        # Most cases fill, so the test reads the fills' tie-breaks; and few
        # of the configurations that are their own mirror images have no
        # fill of two that is too.
        self.assertGreater(placed, MIRROR_CASES // 4, placed)
        self.assertLess(exceptions, selves // EXCEPTIONS, (exceptions, selves))

    def test_the_reviewed_cases_fill(self) -> None:
        """The reviewed cases each fill two cuts or more, on gf180mcuD's
        via1, so the mirror test reads their ties."""
        for lows, highs, origin, others in (CENTRED_OTHERS, DIAGONAL):
            self.assertGreaterEqual(len(_places(lows, highs, others, origin)), 2)


class PitchTest(unittest.TestCase):
    """Cuts whose pitch, their size and the space between them, isn't
    positive stand on each other: refused where `places` would place them,
    as it divides a range by a pitch of 0 (`_centred`) or would take a place
    that the cuts that it took leave free, again and again (`_outward`,
    `_paired`), and placed where it is positive, and none where nothing
    fits, whatever the pitch."""

    def test_a_pitch_of_0_or_below_is_refused_where_cuts_would_be_placed(self) -> None:
        head = [Rect(0, 0, 400, 460)]
        origin = Rect(70, 100, 330, 360)

        def at(space: int) -> list[tuple[int, int]]:
            return cut_room.places(
                head, [TRACK], [], SIZE, space, ENCLOSURES, TECH.grid, origin
            )

        for space, pitch in ((-260, "0"), (-265, "-0.005"), (-1000, "-0.74")):
            with self.subTest(space=space):
                with self.assertRaisesRegex(
                    LayoutError,
                    rf"^cuts 0\.26 um wide and {space / 1000:g} um apart, whose "
                    rf"pitch, {pitch} um, isn't positive, stand on each other where "
                    "the lowering places as many as fit$",
                ):
                    at(space)
        self.assertEqual(at(-255), [(5 * k, 100) for k in range(29)])
        self.assertEqual(at(-200), [(10, 100), (70, 100), (130, 100)])
        nothing = cut_room.places(
            [Rect(0, 0, 200, 200)],
            [TRACK],
            [],
            SIZE,
            -1000,
            ENCLOSURES,
            TECH.grid,
            Rect(0, 0, SIZE, SIZE),
        )
        self.assertEqual(nothing, [])

    def test_an_arrays_pitch_of_0_or_below_is_refused_too(self) -> None:
        square = [Rect(0, 0, 1900, 1900)]
        origin = Rect(820, 820, 1080, 1080)
        for array_space in (-260, -265):
            with self.subTest(array_space=array_space):
                with self.assertRaisesRegex(LayoutError, "isn't positive"):
                    cut_room.places(
                        square,
                        square,
                        [],
                        SIZE,
                        SPACE,
                        ENCLOSURES,
                        TECH.grid,
                        origin,
                        array_space=array_space,
                        array_cuts=VIA1.array_cuts,
                    )

    def test_a_pair_at_a_pitch_of_0_or_below_is_refused(self) -> None:
        within = [(0, 0, 1040, 200)]
        rank = cut_room._ranking(Rect(520, 0, 780, 260), within, SIZE, [], [])
        flip = [cut_room._Flip(1300, None, SIZE)]
        for space in (-260, -300):
            with self.subTest(space=space):
                with self.assertRaisesRegex(LayoutError, "isn't positive"):
                    cut_room._paired(within, [], SIZE, space, TECH.grid, rank, flip)
        self.assertEqual(
            cut_room._paired(within, [], SIZE, SPACE, TECH.grid, rank, flip),
            [(0, 0), (520, 0), (1040, 0)],
        )


if __name__ == "__main__":
    unittest.main()
