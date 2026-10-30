"""Tests the tap rows that reach a transistor row, and the check, once the
rows are placed, that each is within the PDK's latch-up distance of its
taps, as the sign-off check measures it (`taps`, which calls
ic/ledare/layout/signoff/taps.py)."""

from __future__ import annotations

import math
import unittest
from collections.abc import Sequence

from ic.ledare.layout import mos
from ic.ledare.layout.rows import building, native, taps, testing
from ic.ledare.layout.rows.declarations import RowsError, row, tap
from ic.ledare.layout.signoff import taps as distance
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


def _measured(tech: Tech, placed: native.NativeRows, name: str) -> distance.Measured:
    """Row `name`'s tap distance in the placed rows, as the sign-off check
    measures it in a cell of their shapes."""
    (r,) = [r for r in placed.rows if r.declaration.name == name]
    distances = distance.Distances(distance.Drawing.of(placed.shapes))
    return distance.measure(tech, distances, r.active, "core")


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
        # A row 8 um tall, each tap about 9 um from its nearer edge: 17 from
        # its far one, and 13 from the line between them.
        placed = _placed(tech, rows, (8000, 8000), width=8000)
        measured = _measured(tech, placed, "n")
        self.assertLessEqual(measured.furthest.distance, limit)
        above, n, below = placed.rows
        self.assertGreater(above.active.y0 - n.active.y0, limit)
        self.assertGreater(n.active.y1 - below.active.y1, limit)
        (reach,) = placed.reaches
        self.assertEqual((reach.lower, reach.upper), ("below", "above"))
        self.assertIn("of tap rows below and above", reach.reason)
        self.assertGreaterEqual(reach.most, above.offset - below.offset)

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
        with self.assertRaisesRegex(
            TechError, "answers the tap distance .* as unchecked"
        ):
            taps.check_distances(tech, rows, drawn, taps.drawing(tech, drawn))


if __name__ == "__main__":
    unittest.main()
