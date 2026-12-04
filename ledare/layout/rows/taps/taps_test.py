# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests the tap distance (taps.py) on fixtures drawn with Ledare's API on
both PDKs: taps as the rows draw them (recorded from `mos.tap_row`),
n-type diffusion under its implant, and n-wells, each from the PDK's rules.
A brute force over a fine grid of each diffusion's points checks the search
for the furthest. The arithmetic that another language is held to bit for
bit, its lengths' form and the order of its ties, is taps_tests.rs's,
beside the Rust that computes it, and so are the tests that compare a
search with each point's exact distance, which only the crate computes:
the greatest sum of a point's distances to two tap rows (`widest_sum`)
against a brute force, and what widening a gap, as a lowering widens the
rows', does to a point's distance."""

from __future__ import annotations

import math
import unittest
from collections.abc import Sequence

import numpy as np

from ledare.layout.cell import Shape
from ledare.layout.geometry import Rect
from ledare.layout.rows.taps import taps
from ledare.layout.tech import Tech
from ledare.pdk import testing as pdk_testing

PDKS = ("gf180mcuD", "sky130A")


# The tap rows that the cases draw, as the rows draw them: generated once
# from `mos.tap_row`, the Python wrapper of the crate `devices`' `tap_row`
# since deleted, as it drew each row from x0 to x1 on net "b", its
# diffusion's bottom at 0. By PDK, each layer of a row in the order that it
# drew them, with the bottom and the top of its shapes and, for a layer of
# cuts, their pitch; each spans the row from x0 to x1 but the cuts, squares
# as wide as they are tall.
_LAYERS: dict[str, tuple[tuple[str, int, int, int | None], ...]] = {
    "gf180mcuD": (
        ("tap", 0, 360, None),
        ("contact", 70, 290, 470),
        ("m1", -10, 370, None),
    ),
    "sky130A": (
        ("tap", 0, 170, None),
        ("contact", 0, 170, 340),
        ("li", 0, 170, None),
        ("mcon", 0, 170, 360),
        ("m1", -75, 245, None),
    ),
}

# Each row's cuts, by PDK, kind, x0 and x1, on each layer of cuts in
# `_LAYERS`' order: the first's left edge and how many.
_CUTS: dict[tuple[str, str, int, int], tuple[tuple[int, int], ...]] = {
    ("gf180mcuD", "ntap", 500, 4500): ((745, 8),),
    ("gf180mcuD", "ntap", 1000, 9000): ((1130, 17),),
    ("gf180mcuD", "ptap", 0, 2000): ((185, 4),),
    ("gf180mcuD", "ptap", 0, 4000): ((245, 8),),
    ("gf180mcuD", "ptap", 0, 5000): ((275, 10),),
    ("gf180mcuD", "ptap", 0, 6000): ((70, 13),),
    ("gf180mcuD", "ptap", 1000, 9000): ((1130, 17),),
    ("sky130A", "ntap", 500, 4500): ((715, 11), (615, 11)),
    ("sky130A", "ntap", 500, 5500): ((705, 14), (575, 14)),
    ("sky130A", "ntap", 1000, 9000): ((1175, 23), (1135, 22)),
    ("sky130A", "ntap", 7500, 9500): ((7735, 5), (7695, 5)),
    ("sky130A", "ptap", 0, 2000): ((235, 5), (195, 5)),
    ("sky130A", "ptap", 0, 4000): ((215, 11), (115, 11)),
    ("sky130A", "ptap", 0, 5000): ((205, 14), (75, 14)),
    ("sky130A", "ptap", 0, 6000): ((195, 17), (215, 16)),
    ("sky130A", "ptap", 1000, 9000): ((1175, 23), (1135, 22)),
}


def _tap(tech: Tech, kind: str, x0: int, x1: int, y: int) -> list[Shape]:
    """A tap row of `kind`, "ptap" or "ntap", from x0 to x1, its diffusion's
    bottom at y, with its contacts, its metal and its implant, as the rows
    draw it (`_LAYERS`, `_CUTS`)."""
    cuts = iter(_CUTS[(tech.name, kind, x0, x1)])
    shapes = []
    for layer, bottom, top, pitch in _LAYERS[tech.name]:
        if pitch is None:
            shapes.append(Shape(layer, Rect(x0, y + bottom, x1, y + top), "b"))
            continue
        first, count = next(cuts)
        for i in range(count):
            left = first + i * pitch
            rect = Rect(left, y + bottom, left + top - bottom, y + top)
            shapes.append(Shape(layer, rect, "b"))
    implant = "pplus" if kind == "ptap" else "nplus"
    return [*shapes, Shape(implant, shapes[0].rect.grown(200))]


def _within() -> int:
    """gf180mcuD's reach of LU.3 and LU.4's space to an n-well, 50 um."""
    descriptor = pdk_testing.load("gf180mcuD").descriptor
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
                tech = Tech(pdk_testing.load(name))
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
                tech = Tech(pdk_testing.load(name))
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
                tech = Tech(pdk_testing.load(name))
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
                tech = Tech(pdk_testing.load(name))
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
        tech = Tech(pdk_testing.load("sky130A"))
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
        self.assertIsNotNone(distances.region(run))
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
                tech = Tech(pdk_testing.load(name))
                well = Rect(0, 0, 10_000, 10_000)
                ntap = _tap(tech, "ntap", 1000, 9000, 1000)
                ptap = _tap(tech, "ptap", 1000, 9000, 11_000)
                run = Rect(1000, 8000, 9000, 9000)
                shapes = [Shape("nwell", well), Shape("diff", run, "d"), *ntap, *ptap]
                distances = taps.Distances(taps.Drawing.of(shapes))
                self.assertIsNotNone(distances.region(run))
                found = distances.furthest(run)
                brute, slack = _brute(run, _contacts(ntap), step=20)
                self.assertGreaterEqual(found.distance, brute - taps.TOLERANCE_NM)
                self.assertLessEqual(found.distance, brute + slack + taps.TOLERANCE_NM)
                alone = taps.Distances(taps.Drawing.of([Shape("nwell", well), *ptap]))
                self.assertEqual(alone.furthest(run).distance, math.inf)

    def test_each_measure_carries_the_search_s_tolerance(self) -> None:
        """A slack derived from a measure leaves out the tolerance that it
        carries (rows/taps.rs's `holds`), so each that the module gives
        carries the search's, through the extension: a reached diffusion's,
        an unreached one's and a sum's."""
        contact = Rect(0, 0, 200, 200)
        run = Rect(1000, 0, 21_000, 500)
        reached = taps.Distances(taps.Drawing((), (contact,), ()))
        unreached = taps.Distances(taps.Drawing((), (), ()))
        for found in (
            reached.furthest(run),
            unreached.furthest(run),
            taps.widest_sum(reached, reached, run),
        ):
            with self.subTest(found):
                self.assertEqual(found.tolerance, taps.TOLERANCE_NM)


def _alone(drawing: taps.Drawing, contacts: Sequence[Rect]) -> taps.Distances:
    """The distances in `drawing` to `contacts` alone."""
    return taps.Distances(taps.Drawing(drawing.wells, tuple(contacts), drawing.ncomp))


class WidestSumTest(unittest.TestCase):
    """The greatest sum of a point's distances to two tap rows' contacts,
    around n-wells, which says how far apart the two may move and still
    hold a row between them (rows/taps.rs)."""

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

    def test_a_tap_row_that_reaches_no_point_leaves_no_sum(self) -> None:
        """Where either tap row's contacts are in another region, the sum is
        infinite, as the furthest point's distance is."""
        tech = Tech(pdk_testing.load("sky130A"))
        ptap = _tap(tech, "ptap", 0, 6000, 0)
        ntap = _tap(tech, "ntap", 500, 5500, 9000)
        well = Shape("nwell", Rect(0, 8500, 6000, 11_000))
        run = Rect(500, 3000, 4500, 6000)
        drawing = taps.Drawing.of([*ptap, *ntap, *_ndiff(run), well])
        found = taps.widest_sum(
            _alone(drawing, _contacts(ptap)), _alone(drawing, _contacts(ntap)), run
        )
        self.assertEqual(found.distance, math.inf)


class WellSpaceTest(unittest.TestCase):
    """Find y for LU.3 and LU.4 within a 50 µm search radius."""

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
        steps; the distances that gf180mcuD's and sky130A's rules allow at
        them are the crate's (taps_tests.rs, `limit`)."""
        for space in (900, 1100, 1900, 2100):
            with self.subTest(space=space):
                y, _, _ = self._y(space)
                self.assertEqual(y, space)

    def test_any_pair_within_50_um_counts(self) -> None:
        """The least space of any n-type diffusion within 50 um to a well,
        not only the run's own; one further away doesn't count, and with
        none, y is infinite, which the last step holds (taps_tests.rs)."""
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

    def test_only_n_type_diffusion_outside_wells_counts(self) -> None:
        """P-type diffusion beside a well, as a substrate tap is, sets no
        y; nor does n-type diffusion in a well, as a well tap is."""
        tech = Tech(pdk_testing.load("sky130A"))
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
        tech = Tech(pdk_testing.load("gf180mcuD"))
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


if __name__ == "__main__":
    unittest.main()
