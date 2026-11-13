"""Tests the tap distance (taps.py) on fixtures drawn with Ledare's API on
both PDKs: taps as the rows and `substrate_tap` draw them (`mos.tap_row`),
n-type diffusion under its implant, and n-wells, each from the PDK's rules.
A brute force over a fine grid of each diffusion's points checks the search
for the furthest, and for the greatest sum of a point's distances to two
tap rows (`widest_sum`); and drawings whose gaps are widened, as a lowering
widens the rows', what that does to a point's distance."""

from __future__ import annotations

import math
import unittest
from collections.abc import Sequence
from fractions import Fraction

import numpy as np

from ic.ledare.layout import mos
from ic.ledare.layout.cell import Shape
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.taps import taps
from ic.ledare.layout.tech import Tech
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.pdk import pdk_pb2

PDKS = ("gf180mcuD", "sky130A")


def _tap(tech: Tech, kind: str, x0: int, x1: int, y: int) -> list[Shape]:
    """A tap row of `kind`, "ptap" or "ntap", from x0 to x1, its diffusion's
    bottom at y, with its contacts and its implant, as the rows and
    `substrate_tap` draw it."""
    row = mos.tap_row(tech, kind, "b", x0, x1)
    dy = y - row.active.y0
    implant = "pplus" if kind == "ptap" else "nplus"
    return [
        *(Shape(s.layer, s.rect.moved(0, dy), s.net) for s in row.shapes),
        Shape(implant, row.active.moved(0, dy).grown(200)),
    ]


def _within() -> int:
    """gf180mcuD's reach of LU.3 and LU.4's space to an n-well, 50 um."""
    descriptor = pdk_lib.load("gf180mcuD").descriptor
    (rule,) = [
        r for r in descriptor.signoff.tap_distance.limits.rules if len(r.steps) > 1
    ]
    return rule.well_space_within_nm


def _contacts(shapes: Sequence[Shape]) -> list[Rect]:
    return [s.rect for s in shapes if s.layer == "contact"]


def _ndiff(rect: Rect) -> list[Shape]:
    """N-type diffusion: `diff` under `nplus`."""
    return [Shape("diff", rect, "d"), Shape("nplus", rect.grown(200))]


def _brute(
    diffusion: Rect, contacts: Sequence[Rect], step: int = 10
) -> tuple[float, float]:
    """The furthest of a grid of `diffusion`'s points, `step` apart, from
    the nearest of `contacts`, straight, and how much further a point
    between them can be: the grid's half diagonal."""
    xs = np.arange(diffusion.x0, diffusion.x1 + 1, step, dtype=float)
    ys = np.arange(diffusion.y0, diffusion.y1 + 1, step, dtype=float)
    px, py = (a.ravel() for a in np.meshgrid(xs, ys))
    c = np.array([(r.x0, r.y0, r.x1, r.y1) for r in contacts], dtype=float)
    dx = np.maximum(
        0, np.maximum(c[None, :, 0] - px[:, None], px[:, None] - c[None, :, 2])
    )
    dy = np.maximum(
        0, np.maximum(c[None, :, 1] - py[:, None], py[:, None] - c[None, :, 3])
    )
    return float(np.hypot(dx, dy).min(axis=1).max()), step / math.sqrt(2)


class FurthestTest(unittest.TestCase):
    """The furthest point of a diffusion from its region's taps' contacts,
    around n-wells."""

    def test_a_long_run_with_one_end_near_its_tap_is_its_far_end(self) -> None:
        """A run 20 um long whose tap stands by its left end: its furthest
        point is its far right corner, about 20 um away, where its nearest
        is a micron, which DF.13 and DF.14 bound as their deck codes them."""
        for name in PDKS:
            with self.subTest(name):
                tech = Tech(pdk_lib.load(name))
                tap = _tap(tech, "ptap", 0, 2000, 0)
                top = max(s.rect.y1 for s in tap if s.layer == "tap")
                run = Rect(0, top + 1000, 20_000, top + 1000 + tech.width("diff"))
                distances = taps.Distances(taps.Drawing.of([*tap, *_ndiff(run)]))
                found = distances.furthest(run)
                last = max(_contacts(tap), key=lambda c: c.x1)
                far = math.hypot(run.x1 - last.x1, run.y1 - last.y1)
                self.assertAlmostEqual(found.distance, far, delta=taps.TOLERANCE_NM)
                self.assertEqual((found.x, found.y), (run.x1, run.y1))
                nearest = min(run.y0 - c.y1 for c in _contacts(tap))
                self.assertLess(nearest, 1100)
                self.assertGreater(found.distance, 18_000)

    def test_between_taps_the_furthest_point_is_inside(self) -> None:
        """A run between two tap rows is furthest along a line between them,
        not at an edge, and no point is further than the search says: a
        brute force over a 10 nm grid agrees within the grid's reach."""
        for name in PDKS:
            with self.subTest(name):
                tech = Tech(pdk_lib.load(name))
                below = _tap(tech, "ptap", 0, 6000, 0)
                above = _tap(tech, "ptap", 0, 6000, 7000)
                run = Rect(500, 2500, 5500, 4500)
                drawing = taps.Drawing.of([*below, *above, *_ndiff(run)])
                found = taps.Distances(drawing).furthest(run)
                brute, slack = _brute(run, drawing.contacts)
                self.assertGreaterEqual(found.distance, brute - taps.TOLERANCE_NM)
                self.assertLessEqual(found.distance, brute + slack + taps.TOLERANCE_NM)
                self.assertTrue(run.y0 < found.y < run.y1, found)

    def test_a_path_goes_around_a_well(self) -> None:
        """An n-well between a run and its tap: the path goes around its
        nearer end, from the run's furthest corner to the well's corners and
        on to the tap's contact, not straight through it."""
        for name in PDKS:
            with self.subTest(name):
                tech = Tech(pdk_lib.load(name))
                tap = _tap(tech, "ptap", 0, 4000, 0)
                top = max(s.rect.y1 for s in tap)
                well = Rect(-5000, top + 1000, 30_000, top + 4000)
                run = Rect(0, well.y1 + 1000, 4000, well.y1 + 2000)
                drawing = taps.Drawing.of([*tap, *_ndiff(run), Shape("nwell", well)])
                found = taps.Distances(drawing).furthest(run)
                first = min(_contacts(tap), key=lambda c: c.x0)
                around = (
                    math.hypot(run.x1 - well.x0, run.y1 - well.y1)
                    + well.height
                    + math.hypot(first.x0 - well.x0, well.y0 - first.y1)
                )
                self.assertAlmostEqual(found.distance, around, delta=taps.TOLERANCE_NM)
                self.assertEqual((found.x, found.y), (run.x1, run.y1))
                straight = run.y1 - max(c.y1 for c in _contacts(tap))
                self.assertGreater(found.distance, straight + 9000)

    def test_no_path_runs_between_wells_that_touch(self) -> None:
        """Two n-wells side by side, touching along an edge, are one: the
        path goes around their union's nearer end, as around one well, not
        along the edge that they share."""
        for name in PDKS:
            with self.subTest(name):
                tech = Tech(pdk_lib.load(name))
                tap = _tap(tech, "ptap", 0, 4000, 0)
                top = max(s.rect.y1 for s in tap)
                whole = Rect(-5000, top + 1000, 30_000, top + 4000)
                halves = [
                    Rect(whole.x0, whole.y0, 2000, whole.y1),
                    Rect(2000, whole.y0, whole.x1, whole.y1),
                ]
                run = Rect(0, whole.y1 + 1000, 4000, whole.y1 + 2000)
                found = [
                    taps.Distances(
                        taps.Drawing.of(
                            [*tap, *_ndiff(run), *(Shape("nwell", w) for w in wells)]
                        )
                    ).furthest(run)
                    for wells in ([whole], halves)
                ]
                self.assertAlmostEqual(
                    found[1].distance, found[0].distance, delta=taps.TOLERANCE_NM
                )

    def test_a_path_in_a_well_of_two_shapes_bends_at_its_inner_corner(
        self,
    ) -> None:
        """In an L-shaped n-well, of two shapes that overlap, a PMOS run in
        one arm reaches the tap in the other around the L's inner corner,
        the one point where a path in it can bend."""
        tech = Tech(pdk_lib.load("sky130A"))
        arm = Rect(0, 0, 10_000, 3000)
        leg = Rect(7000, 0, 10_000, 12_000)
        run = Rect(500, 1000, 2500, 2000)
        tap = _tap(tech, "ntap", 7500, 9500, 11_000)
        shapes = [
            Shape("nwell", arm),
            Shape("nwell", leg),
            Shape("diff", run, "s"),
            *tap,
        ]
        distances = taps.Distances(taps.Drawing.of(shapes))
        self.assertTrue(distances.in_well(run))
        found = distances.furthest(run)
        corner = (leg.x0, arm.y1)
        contact = min(
            _contacts(tap), key=lambda c: math.hypot(c.x0 - corner[0], c.y0 - corner[1])
        )
        on = math.hypot(
            max(contact.x0 - corner[0], 0, corner[0] - contact.x1),
            max(contact.y0 - corner[1], 0, corner[1] - contact.y1),
        )
        around = math.hypot(corner[0] - run.x0, corner[1] - run.y0) + on
        self.assertAlmostEqual(found.distance, around, delta=taps.TOLERANCE_NM)
        self.assertEqual((found.x, found.y), (run.x0, run.y0))

    def test_a_well_s_diffusion_reaches_its_own_well_s_taps(self) -> None:
        """A PMOS run in an n-well reaches the well's taps, not a substrate
        tap beside it, and one in a well without a tap reaches none."""
        for name in PDKS:
            with self.subTest(name):
                tech = Tech(pdk_lib.load(name))
                well = Rect(0, 0, 10_000, 10_000)
                ntap = _tap(tech, "ntap", 1000, 9000, 1000)
                ptap = _tap(tech, "ptap", 1000, 9000, 11_000)
                run = Rect(1000, 8000, 9000, 9000)
                shapes = [Shape("nwell", well), Shape("diff", run, "d"), *ntap, *ptap]
                distances = taps.Distances(taps.Drawing.of(shapes))
                self.assertTrue(distances.in_well(run))
                found = distances.furthest(run)
                brute, slack = _brute(run, _contacts(ntap), step=20)
                self.assertGreaterEqual(found.distance, brute - taps.TOLERANCE_NM)
                self.assertLessEqual(found.distance, brute + slack + taps.TOLERANCE_NM)
                alone = taps.Distances(taps.Drawing.of([Shape("nwell", well), *ptap]))
                self.assertEqual(alone.furthest(run).distance, math.inf)


def _grid(diffusion: Rect, step: int) -> tuple[np.ndarray, np.ndarray]:
    """A grid of `diffusion`'s points, `step` apart, its edges among them."""
    xs = np.arange(diffusion.x0, diffusion.x1 + 1, step, dtype=float)
    ys = np.arange(diffusion.y0, diffusion.y1 + 1, step, dtype=float)
    px, py = np.meshgrid(xs, ys)
    return px.ravel(), py.ravel()


def _alone(drawing: taps.Drawing, contacts: Sequence[Rect]) -> taps.Distances:
    """The distances in `drawing` to `contacts` alone."""
    return taps.Distances(taps.Drawing(drawing.wells, tuple(contacts), drawing.ncomp))


class WidestSumTest(unittest.TestCase):
    """The greatest sum of a point's distances to two tap rows' contacts,
    around n-wells, which says how far apart the two may move and still
    hold a row between them (rows/taps.py)."""

    def test_between_straight_tap_rows_every_sum_is_their_distance(self) -> None:
        """Between two straight runs of contact, each longer than the run of
        diffusion, a point's distances to the two add up to the space
        between them wherever it is: that is the sum."""
        below, above = Rect(-1000, 0, 7000, 200), Rect(-1000, 9000, 7000, 9200)
        run = Rect(0, 2000, 6000, 7000)
        drawing = taps.Drawing((), (below, above), ())
        found = taps.widest_sum(_alone(drawing, [below]), _alone(drawing, [above]), run)
        space = above.y0 - below.y1
        self.assertGreaterEqual(found.distance, space)
        self.assertLessEqual(found.distance, space + taps.TOLERANCE_NM)

    def test_no_point_sums_to_more(self) -> None:
        """Tap rows of contacts, as the rows draw them, either side of a run
        and a well beside it that some paths go around: a brute force over a
        20 nm grid of the run's points, of their exact distances, agrees
        with the search within the grid's reach, twice its half diagonal, as
        each of the two distances changes by no more than a point moves."""
        for name in PDKS:
            with self.subTest(name):
                tech = Tech(pdk_lib.load(name))
                below = _tap(tech, "ptap", 0, 6000, 0)
                above = _tap(tech, "ptap", 0, 6000, 9000)
                run = Rect(500, 3000, 4500, 6000)
                well = Shape("nwell", Rect(4800, 2500, 9000, 7000))
                drawing = taps.Drawing.of([*below, *above, *_ndiff(run), well])
                a = _alone(drawing, _contacts(below))
                b = _alone(drawing, _contacts(above))
                found = taps.widest_sum(a, b, run)
                px, py = _grid(run, 20)
                sums = a.at(run, px, py) + b.at(run, px, py)
                brute = float(sums.max())
                self.assertGreaterEqual(found.distance, brute)
                self.assertLessEqual(
                    found.distance, brute + 2 * 10 * math.sqrt(2) + taps.TOLERANCE_NM
                )
                self.assertTrue(run.x0 <= found.x <= run.x1, found)
                self.assertTrue(run.y0 <= found.y <= run.y1, found)
                x, y = np.array([found.x]), np.array([found.y])
                there = a.at(run, x, y) + b.at(run, x, y)
                self.assertGreaterEqual(
                    float(there[0]), found.distance - taps.TOLERANCE_NM
                )

    def test_a_tap_row_that_reaches_no_point_leaves_no_sum(self) -> None:
        """Where either tap row's contacts are in another region, the sum is
        infinite, as the furthest point's distance is."""
        tech = Tech(pdk_lib.load("sky130A"))
        ptap = _tap(tech, "ptap", 0, 6000, 0)
        ntap = _tap(tech, "ntap", 500, 5500, 9000)
        well = Shape("nwell", Rect(0, 8500, 6000, 11_000))
        run = Rect(500, 3000, 4500, 6000)
        drawing = taps.Drawing.of([*ptap, *ntap, *_ndiff(run), well])
        found = taps.widest_sum(
            _alone(drawing, _contacts(ptap)), _alone(drawing, _contacts(ntap)), run
        )
        self.assertEqual(found.distance, math.inf)


def _widened(drawing: taps.Drawing, at: int, by: int) -> taps.Drawing:
    """`drawing` with the gap at y = `at` widened by `by`, as a lowering
    places rows further apart: what is above it moves up, and a well
    across it stretches."""

    def moved(rect: Rect) -> Rect:
        if rect.y0 >= at:
            return rect.moved(0, by)
        if rect.y1 > at:
            return Rect(rect.x0, rect.y0, rect.x1, rect.y1 + by)
        return rect

    return taps.Drawing(
        tuple(moved(w) for w in drawing.wells),
        tuple(moved(c) for c in drawing.contacts),
        tuple(moved(n) for n in drawing.ncomp),
    )


class WidenedTest(unittest.TestCase):
    """What widening a gap does to a point's distance to a tap's contacts:
    the premise of the rows' reach (rows/taps.py, `holds`), that it grows
    by no more than the gaps between the two widen, which holds of a
    shortest path that crosses each of those gaps once, as the rows' wells
    let a path do; and of one that a well sends over and back across a
    gap, which they don't, it fails."""

    def _grown(self, drawing: taps.Drawing, run: Rect, at: int, by: int) -> np.ndarray:
        """How much further each of a 50 nm grid of `run`'s points is from
        the contacts with the gap at `at` widened by `by`, the run below it
        or above it."""
        px, py = _grid(run, 50)
        was = taps.Distances(drawing).at(run, px, py)
        moved = run.moved(0, by) if run.y0 >= at else run
        now = taps.Distances(_widened(drawing, at, by)).at(
            moved, px, py + (moved.y0 - run.y0)
        )
        self.assertTrue(np.isfinite(was).all())
        return now - was

    def test_a_path_that_crosses_a_widened_gap_once_grows_by_no_more(self) -> None:
        """A run above its tap's contacts, an L-shaped well between them,
        whose ends and the top of whose leg the paths go around, and a well
        beside them across the gaps: widened anywhere between the run and
        its tap, through the L's leg, which stretches, or above it or below
        it, each point's distance grows by no more than the widening, and
        shrinks nowhere; widened above the run, beyond it from its tap, not
        at all."""
        contacts = tuple(Rect(x, 0, x + 200, 200) for x in range(0, 10_000, 500))
        wells = (
            Rect(-1000, 3000, 5000, 4000),
            Rect(4000, 3000, 5000, 6000),
            Rect(8000, 4500, 9000, 7500),
        )
        run = Rect(2000, 8000, 6000, 9000)
        drawing = taps.Drawing(wells, contacts, ())
        for at in (2000, 5000, 7000, 9500):
            for by in (500, 3000):
                with self.subTest(at=at, by=by):
                    grown = self._grown(drawing, run, at, by)
                    self.assertLessEqual(
                        float(grown.max()), (by if at < run.y0 else 0) + 1e-6
                    )
                    self.assertGreaterEqual(float(grown.min()), -1e-6)

    def test_a_well_that_a_path_crosses_a_widened_gap_over_and_back_breaks_it(
        self,
    ) -> None:
        """A run whose path to its tap's contacts climbs over the arm of an
        L-shaped well beside it and back down: widened above the run, beyond
        it from its tap, through the arm, the gap stretches the arm, and
        each point's distance grows, by up to nearly twice the widening,
        though nothing between the run and its tap moved. The rows' wells,
        from edge to edge of the rows, send no path so; a cell's other wells
        are the sign-off test's, which measures the finished cell."""
        contact = Rect(3000, 0, 3200, 200)
        wells = (Rect(-50_000, 1000, 2000, 2000), Rect(1000, 1000, 2000, 6000))
        run = Rect(-3000, 3000, 0, 4000)
        drawing = taps.Drawing(wells, (contact,), ())
        by = 1000
        grown = self._grown(drawing, run, 5000, by)
        self.assertGreater(float(grown.min()), 0)
        self.assertGreater(float(grown.max()), 1.8 * by)
        self.assertLessEqual(float(grown.max()), 2 * by + 1e-6)


class WellSpaceTest(unittest.TestCase):
    """y, "Minimum NWELL to (NCOMP outside Nwell) space", within 50 um, and
    the distance that the PDK's rules allow at it."""

    def _y(self, space: int) -> tuple[float, Rect, taps.Distances]:
        """An NMOS run `space` from an n-well's edge, and a PMOS run in the
        well: y of each."""
        run = Rect(0, 0, 5000, 1000)
        well = Rect(-1000, run.y1 + space, 6000, run.y1 + space + 5000)
        pmos = Rect(0, well.y0 + 1000, 5000, well.y0 + 2000)
        shapes = [*_ndiff(run), Shape("nwell", well), Shape("diff", pmos, "s")]
        distances = taps.Distances(taps.Drawing.of(shapes))
        within = _within()
        self.assertEqual(
            distances.well_space(pmos, within), distances.well_space(run, within)
        )
        return distances.well_space(run, within), run, distances

    def test_runs_on_each_side_of_1_and_2_um(self) -> None:
        """y is the run's space to the well, on each side of LU.3 and LU.4's
        steps; gf180mcuD's core devices take 15 um below 1 um and DF.13 and
        DF.14's 20 um above, and LU's table alone 15, 30 and 50 um, as
        `limit` asks the space of the rule within its reach."""
        gf180 = pdk_lib.load("gf180mcuD")
        tech = Tech(gf180)
        descriptor = pdk_pb2.Pdk()
        descriptor.CopyFrom(gf180.descriptor)
        rules = descriptor.signoff.tap_distance.limits.rules
        # LU.3 and LU.4 alone: the rule of several steps.
        lu = [r for r in rules if r.device_class == "core" and len(r.steps) > 1]
        self.assertEqual(len(lu), 1)
        kept = pdk_pb2.TapRule()
        kept.CopyFrom(lu[0])
        del rules[:]
        rules.append(kept)
        alone = Tech(pdk_lib.Pdk(descriptor))
        for space, both, table in (
            (900, 15_000, 15_000),
            (1100, 20_000, 30_000),
            (1900, 20_000, 30_000),
            (2100, 20_000, 50_000),
        ):
            with self.subTest(space=space):
                y, run, distances = self._y(space)
                self.assertEqual(y, space)
                self.assertEqual(
                    taps.limit(tech, distances, run, "core"), (both, y, _within())
                )
                self.assertEqual(
                    taps.limit(alone, distances, run, "core"), (table, y, _within())
                )
        # sky130A's rules are flat, and ask no space.
        _, run, distances = self._y(900)
        sky130 = Tech(pdk_lib.load("sky130A"))
        self.assertEqual(
            taps.limit(sky130, distances, run, "core"), (6_000, None, None)
        )

    def test_any_pair_within_50_um_counts(self) -> None:
        """The least space of any n-type diffusion within 50 um to a well,
        not only the run's own; one further away doesn't count, and with
        none, y is infinite, which the last step holds."""
        _, run, _ = self._y(5000)
        near = Rect(40_000, 0, 41_000, 1000)
        far = Rect(60_000, 0, 61_000, 1000)
        for other, expected in ((near, 500.0), (far, 5000.0)):
            with self.subTest(other=str(other)):
                well = Rect(other.x0, other.y1 + 500, other.x1, other.y1 + 3000)
                shapes = [
                    *_ndiff(run),
                    Shape("nwell", Rect(-1000, run.y1 + 5000, 6000, run.y1 + 10_000)),
                    *_ndiff(other),
                    Shape("nwell", well),
                ]
                distances = taps.Distances(taps.Drawing.of(shapes))
                self.assertEqual(distances.well_space(run, _within()), expected)
        lonely = taps.Distances(taps.Drawing.of(_ndiff(run)))
        self.assertEqual(lonely.well_space(run, _within()), math.inf)
        tech = Tech(pdk_lib.load("gf180mcuD"))
        allowed, space, _ = taps.limit(tech, lonely, run, "core")
        self.assertEqual((allowed, space), (20_000, math.inf))

    def test_only_n_type_diffusion_outside_wells_counts(self) -> None:
        """P-type diffusion beside a well, as a substrate tap is, sets no
        y; nor does n-type diffusion in a well, as a well tap is."""
        tech = Tech(pdk_lib.load("sky130A"))
        well = Rect(0, 2000, 5000, 6000)
        ptap = _tap(tech, "ptap", 0, 5000, 0)
        ntap = _tap(tech, "ntap", 500, 4500, 3000)
        shapes = [
            Shape("nwell", well),
            *ptap,
            Shape("pplus", Rect(-500, -500, 5500, 1800)),
            *ntap,
            Shape("nplus", Rect(0, 2500, 5000, 5000)),
        ]
        drawing = taps.Drawing.of(shapes)
        self.assertEqual(drawing.ncomp, ())
        self.assertEqual(
            len(drawing.contacts), len(_contacts(ptap)) + len(_contacts(ntap))
        )

    def test_a_tap_counts_by_its_implant(self) -> None:
        """A substrate tap is p-type outside wells, a well tap n-type in
        one: a tap of the other implant there, or of none, is no tap of
        the region, and its contacts count for nothing."""
        tech = Tech(pdk_lib.load("gf180mcuD"))
        well = Shape("nwell", Rect(0, 2000, 5000, 6000))
        ptap, ntap = _tap(tech, "ptap", 0, 5000, 0), _tap(tech, "ntap", 500, 4500, 3000)
        bare = [s for s in ptap if s.layer != "pplus"]
        cases = (
            ([well, *ptap, *ntap], len(_contacts(ptap)) + len(_contacts(ntap))),
            ([well, *bare], 0),
            ([*(Shape("nplus", s.rect) if s.layer == "pplus" else s for s in ptap)], 0),
            (
                [
                    *(
                        Shape("pplus", s.rect) if s.layer == "nplus" else s
                        for s in ntap
                    ),
                    well,
                ],
                0,
            ),
        )
        for shapes, contacts in cases:
            with self.subTest(
                contacts=contacts, layers=sorted({s.layer for s in shapes})
            ):
                self.assertEqual(len(taps.Drawing.of(shapes).contacts), contacts)


class ArithmeticTest(unittest.TestCase):
    """The tap distance's arithmetic, which another language is held to
    bit for bit (decisions/rows.md, "The placement computes as another
    language can, ..."): its lengths' form, and the order of its ties."""

    def test_a_length_is_the_root_of_the_sum_of_the_squares(self) -> None:
        """Each square, their sum and its root rounded once each, in that
        order: a hypot rounds each of these otherwise. The first two's
        squares and sums are exact; the third's are not."""
        dx = np.array([12692.0, 1539.25, 11565.849044799805])
        dy = np.array([11837.0, 3357.25, 3763.0882720947266])
        x, y = float(dx[2]), float(dy[2])
        self.assertNotEqual(
            Fraction(x * x + y * y), Fraction(x) ** 2 + Fraction(y) ** 2
        )
        self.assertEqual(
            taps._length(dx, dy).tolist(),
            [17355.155804544076, 3693.2936689356293, 12162.63530122783],
        )

    def test_paired_takes_the_nearest_targets_ties_by_index(self) -> None:
        """Three contacts as far from the cell's furthest corner and a
        nearer fourth, listed last, of which `_paired` takes three: the
        nearer and the first two of the tied, by index. Paired with a
        contact left of the cell, the first of the tied bounds the cell's
        sum least, so a selection that leaves it out (NumPy's
        `argpartition`) bounds it otherwise."""
        cell = Rect(-10, -10, 10, 10)
        right, bottom = Rect(99, -1, 101, 1), Rect(-1, -101, 1, -99)
        left, nearer = Rect(-101, -1, -99, 1), Rect(-91, -1, -89, 1)
        other = Rect(-21, -1, -19, 1)
        a, b = (
            taps._Targets.every(taps._Field(taps._Substrate([]), c)).near(
                cell, math.inf
            )
            for c in ([right, bottom, left, nearer], [other])
        )
        cells = np.array([[0.0, 0.0, 10.0, 10.0]])
        self.assertEqual(taps._PAIRED, 3)
        # The right contact's sum is greatest at the left corners.
        self.assertEqual(
            taps._paired(a, b, cells).tolist(),
            [math.sqrt(109 * 109 + 9 * 9) + math.sqrt(9 * 9 + 9 * 9)],
        )

    def test_rects_tied_at_a_segment_s_start_cover_it_in_either_order(
        self,
    ) -> None:
        """`_covered` sorts the stretches that the rects hold by their start,
        ties in the order listed; the order of a tie changes no answer."""
        px, py = np.array([0.0]), np.array([0.0])
        qx, qy = np.array([10.0]), np.array([0.0])
        short, whole, most = Rect(0, -1, 4, 1), Rect(0, -1, 10, 1), Rect(0, -1, 6, 1)
        for rects, covered in (
            ([short, whole], True),
            ([whole, short], True),
            ([short, most], False),
            ([most, short], False),
        ):
            with self.subTest(rects=rects):
                self.assertEqual(
                    taps._covered(px, py, qx, qy, rects).tolist(), [covered]
                )


if __name__ == "__main__":
    unittest.main()
