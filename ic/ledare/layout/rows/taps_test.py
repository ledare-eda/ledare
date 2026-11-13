"""Tests the tap rows that reach a transistor row, and the check, once the
rows are placed, that each is within the PDK's latch-up distance of its
taps, as the sign-off check measures it (`taps`, which calls
ic/ledare/layout/taps/taps.py)."""

from __future__ import annotations

import dataclasses
import math
import random
import unittest
from collections.abc import Collection, Mapping, Sequence
from unittest import mock

import numpy as np

from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout.devices import mos
from ic.ledare.layout.rows import building, native, stacking, taps, testing
from ic.ledare.layout.rows.declarations import RowsError, row, tap
from ic.ledare.layout.rows.planning import Row
from ic.ledare.layout.taps import taps as distance
from ic.ledare.layout.tech import Tech, TechError
from ic.ledare.pdk import pdk_pb2


def _placed(
    tech: Tech, rows: Sequence[native.Native], gaps: Sequence[int], width: int = 0
) -> native.NativeRows:
    """The inverter's rows placed at `gaps`, MN's fingers `width` wide where
    it states one."""
    devices = testing.inverter(tech.pdk)
    if width:
        devices["MN"].finger_width_nm = width
    return native.place(tech, rows, devices, gaps=gaps)


def _devices(tech: Tech, width: int) -> dict[str, circuit_pb2.Mosfet]:
    """The inverter's transistors, MN's fingers `width` wide."""
    devices = testing.inverter(tech.pdk)
    devices["MN"].finger_width_nm = width
    return devices


def _measured(tech: Tech, placed: native.NativeRows, name: str) -> distance.Measured:
    """Row `name`'s tap distance in the placed rows, as the sign-off check
    measures it in a cell of their shapes."""
    (r,) = [r for r in placed.rows if r.declaration.name == name]
    distances = distance.Distances(distance.Drawing.of(placed.shapes))
    return distance.measure(tech, distances, r.active, "core")


def _held(
    tech: Tech,
    rows: Sequence[native.Native],
    devices: Mapping[str, circuit_pb2.Mosfet],
    gaps: Sequence[int],
) -> tuple[list[taps.Held], list[mos.Row], distance.Drawing]:
    """How native placement holds `rows` placed at `gaps` (`check_distances`),
    with the rows that it checks, bottom up, and their drawing."""
    found: list[tuple[list[taps.Held], list[mos.Row], distance.Drawing]] = []

    def recording(
        tech: Tech,
        planned: Sequence[Row],
        placed: Sequence[mos.Row],
        drawn: distance.Drawing,
        breaks: Collection[int] = (),
    ) -> list[taps.Held]:
        held = taps.check_distances(tech, planned, placed, drawn, breaks)
        found.append((held, list(placed), drawn))
        return held

    with mock.patch.object(native, "check_distances", recording):
        native.place(tech, rows, devices, gaps=gaps)
    (only,) = found
    return only


def _from(drawn: distance.Drawing, tap_row: mos.Row) -> distance.Distances:
    """The distances in `drawn` to the contacts of `tap_row` alone."""
    contacts = tuple(s.rect for s in tap_row.shapes if s.layer == "contact")
    return distance.Distances(dataclasses.replace(drawn, contacts=contacts))


class DistanceTest(unittest.TestCase):
    """Once the rows are placed: each transistor row's furthest point from
    its taps' contacts, around wells, is within what the PDK allows at its
    space to an n-well."""

    def test_a_tap_reaches_as_far_as_the_pdk_allows(self) -> None:
        """The rows allow a row as far from its tap as the sign-off check
        does, to within a grid step, whether the tap is below the row or
        above it, and a grid step more is refused."""
        for name in testing.PDKS:
            tech = testing.tech(name)
            for rows, line in (
                ((row("MN", name="n", sd="up"), tap("vss", name="t")), "MN"),
                ((tap("vss", name="t"), row("MN", name="n", sd="down")), "MN"),
            ):
                with self.subTest(name=name, rows=line):
                    low, high = 0, 40_000
                    while high - low > tech.grid:
                        gap = tech.snap_down((low + high) // 2)
                        if gap in (low, high):
                            break
                        try:
                            _placed(tech, rows, (gap,))
                            low = gap
                        except RowsError:
                            high = gap
                    measured = _measured(tech, _placed(tech, rows, (low,)), "n")
                    self.assertLessEqual(measured.furthest.distance, measured.limit)
                    self.assertGreater(
                        measured.furthest.distance, measured.limit - 3 * tech.grid
                    )
                    with self.assertRaisesRegex(
                        RowsError,
                        rf"allows {measured.limit / 1000:g} um( \(.*\))?\. Add a "
                        r'`tap\("vss"\)` row nearer',
                    ):
                        _placed(tech, rows, (low + tech.grid,))

    def test_taps_on_both_sides_hold_a_row_together(self) -> None:
        """A row between two tap rows, each too far to hold it alone, is
        held by both: its furthest point is between them, nearer than the
        far edge is to either, and it is the two tap rows that may move
        apart by what is left."""
        tech = testing.tech("sky130A")
        rows = (
            tap("vss", name="above"),
            row("MN", name="n", sd="up"),
            tap("vss", name="below"),
        )
        limit = tech.tap_distance("core", lambda _: math.inf)
        # sky130A's 6 um. A row 7 um tall, each tap row as near as the rules
        # let it, the rows at their least, as the reaches measure them: more
        # than 6 um from its far edge, and less from the line between them.
        placed = _placed(tech, rows, (0, 0), width=7000)
        measured = _measured(tech, placed, "n")
        self.assertLessEqual(measured.furthest.distance, limit)
        above, n, below = placed.rows
        self.assertGreater(above.active.y0 - n.active.y0, limit)
        self.assertGreater(n.active.y1 - below.active.y1, limit)
        (reach,) = placed.reaches
        self.assertEqual((reach.lower, reach.upper), ("below", "above"))
        self.assertIn("of tap rows below and above", reach.reason)
        self.assertGreaterEqual(reach.most, above.offset - below.offset)
        assert n.tap_distance is not None
        self.assertEqual(n.tap_distance.taps, ("below", "above"))
        self.assertEqual(n.tap_distance.furthest, measured.furthest)
        self.assertEqual(n.tap_distance.limit, limit)
        self.assertIn(n.tap_distance.describe(), placed.description)
        self.assertIn("held by tap rows below and above", placed.description)

    def test_two_tap_rows_may_move_apart_by_what_is_left_of_twice_it(self) -> None:
        """The two tap rows that hold a row together may move apart by the
        more of L - t - F and 2(L - t) - S, L its distance, t the module's
        tolerance, F its furthest point's distance from both together and S
        the greatest sum of a point's distances to each, so that each keeps
        its distance, measured again, within L - t: for this row between
        them, the second, and placed that much further apart, however the
        gaps either side of it share it, the row is within L, as the module
        measures it."""
        tech = testing.tech("sky130A")
        rows = (
            tap("vss", name="above"),
            row("MN", name="n", sd="up"),
            tap("vss", name="below"),
        )
        limit = tech.tap_distance("core", lambda _: math.inf)
        # A row 7 um tall, the rows at their least, as the reaches measure
        # them (taps_on_both_sides_hold_a_row_together).
        held, placed, drawn = _held(tech, rows, _devices(tech, 7000), (0, 0))
        (h,) = held
        below, n, above = placed
        far = distance.Distances(drawn).furthest(n.active).distance
        summed = distance.widest_sum(
            _from(drawn, below), _from(drawn, above), n.active
        ).distance
        assert h.both is not None and h.summed is not None
        self.assertEqual((h.both.distance, h.summed.distance), (far, summed))
        t = distance.TOLERANCE_NM
        slack = math.floor(2 * (limit - t) - summed)
        self.assertGreater(slack, math.floor(limit - t - far))
        (reach,) = _placed(tech, rows, (0, 0), width=7000).reaches
        self.assertEqual(reach.most, above.active.y0 - below.active.y0 + slack)
        for share in (0, slack // 2, slack):
            with self.subTest(share=share):
                wider = _placed(tech, rows, (share, slack - share), width=7000)
                self.assertLessEqual(
                    _measured(tech, wider, "n").furthest.distance, limit
                )

    def test_a_row_held_together_at_one_step_and_alone_at_the_next(self) -> None:
        """A row 7 um tall between two tap rows, the rows at their least,
        below a PMOS row, on sky130A's rules varied to allow 6 um and 9 um
        where n-diffusion stands far enough from an n-well: at 6 um neither
        tap row holds it alone and the two together do, at 9 um the nearer
        alone, with the PMOS row's well that far from its diffusion. Each
        step is an option of the solve's (`NativeRows.stepped`), and the
        reaches have what both hold: the rows that both steps' reaches span
        at most the larger slack further apart than at their least."""
        rows = (
            tap("vdd", name="power"),
            row("MP", name="p", sd="down"),
            tap("vss", name="above"),
            row("MN", name="n", sd="up"),
            tap("vss", name="below"),
        )
        flat = _placed(testing.tech("sky130A"), rows, (0, 0, 0, 0), width=7000)
        spaces = distance.Distances(distance.Drawing.of(flat.shapes))
        step = math.ceil(spaces.well_space(flat.rows[3].active, 50_000)) + 500

        def change(descriptor: pdk_pb2.Pdk) -> None:
            rules = descriptor.signoff.tap_distance.limits.rules
            del rules[:]
            rule = rules.add(device_class="core", well_space_within_nm=50_000)
            rule.steps.add(distance_nm=6000)
            rule.steps.add(well_space_nm=step, distance_nm=9000)

        placed = _placed(
            testing.varied("sky130A", change=change), rows, (0,) * 4, width=7000
        )
        (stepped,) = [s for s in placed.stepped if s.row == "n"]
        low, high = stepped.steps
        self.assertEqual((low.limit, high.limit), (6000, 9000))
        self.assertEqual((low.reach.lower, low.reach.upper), ("below", "above"))
        self.assertIn("of tap rows below and above", low.reach.reason)
        self.assertEqual(low.apart, ())
        self.assertIn(
            (high.reach.lower, high.reach.upper), (("below", "n"), ("n", "above"))
        )
        self.assertIn("of tap row ", high.reach.reason)
        self.assertTrue(high.apart)
        self.assertTrue(all(a.least > 0 for a in high.apart))
        offset = {r.declaration.name: r.offset for r in placed.rows}
        lower, upper = high.reach.lower, high.reach.upper
        slack = max(
            r.most - (offset[r.upper] - offset[r.lower])
            for r in (low.reach, high.reach)
        )
        self.assertIn(
            native.Reach(
                lower,
                upper,
                offset[upper] - offset[lower] + slack,
                f"row n within its latch-up distance at every step of it: {lower} "
                f"and {upper} at most {slack / 1000:g} um further apart than at "
                "their least",
            ),
            placed.reaches,
        )

    def test_equally_near_tap_rows_hold_a_row_by_the_lower(self) -> None:
        """Where a row's two tap rows each hold it alone, as near, the lower
        holds it at every step, whatever the rows are called: here the
        lower, "z", which names would order after the upper, "a"
        (decisions/rows.md, "As a lowering spreads the rows, ...")."""
        near = distance.Furthest(3000.0, 0.0, 0.0)
        held = taps.Held(1, 6000, (0, 2), (near, near), None, None, near)
        (hold,) = taps.holds([held])
        self.assertEqual((hold.lower, hold.upper, hold.taps), (0, 1, (0,)))
        steps = taps._steps(
            1, [(6000, ()), (9000, ((50_000, 1000),))], (0, 2), (near, near), None, None
        )
        self.assertEqual([s.hold.taps for s in steps], [(0,), (0,)])
        (reach,) = native._reaches(
            testing.tech("sky130A"), [hold], [0, 2000, 4000], ["z", "row", "a"]
        )
        self.assertEqual((reach.lower, reach.upper), ("z", "row"))

    def test_description_measures_both_taps_independently_of_the_limit(self) -> None:
        """The same symmetric geometry reports the same joint distance
        whether neither tap holds alone or each does. Its feasibility
        holds still use the one-sided or two-sided rule respectively."""
        rows = (
            tap("vss", name="above"),
            row("MN", name="n", sd="up"),
            tap("vss", name="below"),
        )
        tech = testing.tech("sky130A")
        _, cells, _ = _held(tech, rows, _devices(tech, 5000), (2000, 2000))
        below, n, above = cells
        lower_gap = n.active.y0 - below.active.y1
        upper_gap = above.active.y0 - n.active.y1
        # Compensate for the gate heads below the diffusion, so that both
        # tap rows stand equally far from the diffusion's nearer edge.
        gaps = (
            2000 + max(0, lower_gap - upper_gap),
            2000 + max(0, upper_gap - lower_gap),
        )
        measured: list[distance.Furthest] = []
        for limit in (6000, 10_000):
            with self.subTest(limit=limit):

                def change(descriptor: pdk_pb2.Pdk) -> None:
                    for rule in descriptor.signoff.tap_distance.limits.rules:
                        for step in rule.steps:
                            step.distance_nm = limit

                varied = testing.varied("sky130A", change=change)
                devices = _devices(varied, 5000)
                held, cells, drawn = _held(varied, rows, devices, gaps)
                (h,) = held
                below, n, above = cells
                self.assertEqual(
                    n.active.y0 - below.active.y1,
                    above.active.y0 - n.active.y1,
                )
                self.assertEqual(h.alone[0].distance, h.alone[1].distance)
                expected = distance.Distances(drawn).furthest(n.active)
                self.assertEqual(h.actual, expected)
                measured.append(expected)
                (hold,) = taps.holds(held)
                if limit == 6000:
                    self.assertTrue(all(f.distance > limit for f in h.alone))
                    self.assertIs(h.actual, h.both)
                    self.assertEqual(hold.taps, h.sides)
                else:
                    self.assertTrue(all(f.distance <= limit for f in h.alone))
                    self.assertIsNone(h.both)
                    self.assertIsNone(h.summed)
                    self.assertLess(h.actual.distance, h.furthest.distance)
                    self.assertEqual(hold.taps, (h.sides[0],))
                # Two single-tap solves and exactly one joint solve, even
                # when feasibility already needed the joint measurement; and
                # none with every gap at its least, which the reaches read
                # (`taps.limits`), as the rows placed above were measured so
                # already (`native._least_limits`).
                with mock.patch.object(
                    distance.Distances,
                    "furthest",
                    autospec=True,
                    side_effect=distance.Distances.furthest,
                ) as solve:
                    placed = native.place(varied, rows, devices, gaps=gaps)
                    self.assertEqual(solve.call_count, 3)
                    description = placed.rows[1].tap_distance
                    assert description is not None
                    self.assertEqual(description.furthest, expected)
                    self.assertEqual(description.limit, limit)
                    self.assertEqual(description.taps, ("below", "above"))
                    self.assertIn(description.describe(), placed.description)
                    self.assertEqual(solve.call_count, 3)
        self.assertEqual(measured[0], measured[1])

    def test_widened_gaps_lengthen_a_distance_to_a_tap_row_by_no_more(self) -> None:
        """The premise of `holds`: placed again with its gaps widened, as a
        lowering places the rows, each point of a row's diffusion is no
        further from each tap row that holds it than it was and the gaps
        between them widened. The rows move up whole, and the wells are
        drawn again over the same runs of rows, from edge to edge of the
        rows, so that a well that spans a widened gap stretches. Random
        widenings, seeded, of rows held by tap rows either side of them and
        on one side, in a well and outside wells, with wells beyond them."""
        pictures = (
            # A PMOS row between well taps, in one well, and NMOS rows
            # between substrate taps, the well beyond the upper one.
            ("tap vdd\nM3 | M4\ntap vdd\ntap vss\nM1 | M2\nM5 | M5\ntap vss", False),
            # An NMOS row above a PMOS row, whose well runs down to its tap
            # below it, and NMOS rows below that, each above a substrate tap,
            # the well between them and the upper tap row. (Without the tap
            # between them, the upper of the two is beyond sky130A's 6 um
            # once the gaps widen.)
            (
                "tap vss\nM6 | M7\nM3 | M4\ntap vdd\nM1 | M2\ntap vss\nM5 | M5\n"
                "tap vss",
                True,
            ),
        )
        rng = random.Random("widened gaps")
        stretched = False
        regions: set[bool] = set()
        for name in testing.PDKS:
            tech = testing.tech(name)
            for picture, cascoded in pictures:
                rows = testing.rows_of(picture, "up")
                devices = testing.mirror_load(tech.pdk, cascoded=cascoded)
                before = _held(tech, rows, devices, (0,) * (len(rows) - 1))
                for k in range(4):
                    gaps = [
                        rng.randrange(0, 3000, tech.grid) for _ in range(len(rows) - 1)
                    ]
                    after = _held(tech, rows, devices, gaps)
                    stretched |= any(
                        b.height != a.height
                        for b, a in zip(before[2].wells, after[2].wells, strict=True)
                    )
                    _, placed, drawn = before
                    for h in before[0]:
                        regions.add(
                            distance.Distances(drawn).in_well(placed[h.row].active)
                        )
                        for j in h.sides:
                            with self.subTest(
                                name=name, picture=picture, k=k, row=h.row, tap=j
                            ):
                                self._lengthened_by_no_more(before, after, h.row, j)
        self.assertTrue(stretched)
        self.assertEqual(regions, {False, True})

    def _lengthened_by_no_more(
        self,
        before: tuple[list[taps.Held], list[mos.Row], distance.Drawing],
        after: tuple[list[taps.Held], list[mos.Row], distance.Drawing],
        i: int,
        j: int,
    ) -> None:
        """Each of a grid of the points of row `i`'s diffusion is no further
        `after` from tap row `j`'s contacts than `before` and the gaps
        between the two rows widened."""
        (_, rows, drawn), (_, moved, wider) = before, after
        active, there = rows[i].active, moved[i].active
        self.assertEqual((there.x0, there.x1), (active.x0, active.x1))
        widened = abs((there.y0 - moved[j].active.y0) - (active.y0 - rows[j].active.y0))
        xs = np.linspace(active.x0, active.x1, 41)
        ys = np.linspace(active.y0, active.y1, 9)
        px, py = (a.ravel() for a in np.meshgrid(xs, ys))
        was = _from(drawn, rows[j]).at(active, px, py)
        now = _from(wider, moved[j]).at(there, px, py + (there.y0 - active.y0))
        self.assertTrue(np.isfinite(was).all())
        self.assertLessEqual(float((now - was).max()), widened + 1e-6)

    def test_a_well_within_1_um_holds_gf180_to_15_um(self) -> None:
        """On gf180mcuD, an NMOS row 17 um from its tap is allowed with a
        PMOS row's well 2 um from its diffusion, by DF.13 and DF.14's 20 um,
        and refused with the well at the rows' least space, under 1 um,
        where LU.3 and LU.4 allow 15 um."""
        tech = testing.tech("gf180mcuD")

        def rows(gap: int) -> tuple[tuple[native.Native, ...], tuple[int, ...]]:
            declared = (
                tap("vdd", name="power"),
                row("MP", name="p", sd="down"),
                row("MN", name="n", sd="up"),
                tap("vss", name="ground"),
            )
            return declared, (0, gap, 15_500)

        declared, gaps = rows(2000)
        placed = _placed(tech, declared, gaps)
        measured = _measured(tech, placed, "n")
        assert measured.well_space is not None
        self.assertGreater(measured.well_space, 1000)
        self.assertEqual(measured.limit, 20_000)
        self.assertGreater(measured.furthest.distance, 15_000)
        declared, gaps = rows(0)
        with self.assertRaisesRegex(
            RowsError,
            r"gf180mcuD allows 15 um \(n-well 0\.\d\d um from n-diffusion\)",
        ):
            _placed(tech, declared, gaps)

    def test_the_tap_rows_that_reach_a_row(self) -> None:
        """MN's tap below reaches it, and the one above doesn't, beyond the
        PMOS row's well."""
        tech = testing.tech("sky130A")
        rows, _ = testing.planned(
            "tap vss\nMP\ntap vdd\nMN\ntap vss", testing.inverter(tech.pdk)
        )
        drawn = building.upright(tech, rows)
        self.assertEqual(taps.reaching(rows, drawn, 1, "vss"), [0])
        self.assertEqual(taps.reaching(rows, drawn, 3, "vdd"), [2])

    def test_a_pdk_that_gives_no_latch_up_distance_is_refused(self) -> None:
        """Rather than allowing any distance: the rows draw their taps by
        the figure."""

        def unlimited(descriptor: pdk_pb2.Pdk) -> None:
            descriptor.signoff.tap_distance.unchecked.reason = "a test's"

        tech = testing.varied("sky130A", change=unlimited)
        rows, _ = testing.planned("MN\ntap vss", testing.inverter(tech.pdk))
        drawn: list[mos.Row] = building.upright(tech, rows)
        offsets = stacking.native_offsets(tech, drawn, [0])
        drawn = [building.shifted(r, 0, y) for r, y in zip(drawn, offsets, strict=True)]
        with self.assertRaisesRegex(
            TechError, "tap distance .* is answered as unchecked"
        ):
            taps.check_distances(tech, rows, drawn, taps.drawing(tech, drawn))


if __name__ == "__main__":
    unittest.main()
