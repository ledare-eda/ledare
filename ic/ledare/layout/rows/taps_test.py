"""Tests the tap rows that reach a transistor row, and the check, once the
rows are placed, that the nearest of them is within the PDK's latch-up
distance (`taps`)."""

from __future__ import annotations

import re
import unittest
from collections.abc import Sequence

from ic.ledare.layout import mos
from ic.ledare.layout.rows import building, taps, testing
from ic.ledare.layout.rows.declarations import RowsError
from ic.ledare.layout.tech import Tech, TechError
from ic.ledare.pdk import pdk_pb2


def _moved(row: mos.Row, y: int) -> mos.Row:
    """`row` moved up to put the middle of its diffusion at y."""
    return building.shifted(row, 0, y - row.active.cy)


def _apart(drawn: Sequence[mos.Row], far: int) -> list[mos.Row]:
    """A transistor row and a tap row, drawn bottom up, placed with the
    middle of the tap's diffusion `far` from the far edge of the
    transistors'."""
    lower, upper = drawn
    if lower.kind in ("ptap", "ntap"):
        dy = lower.active.cy + far - upper.active.y1
        return [lower, building.shifted(upper, 0, dy)]
    return [lower, _moved(upper, lower.active.y0 + far)]


def _too_far(tech: Tech, line: int, far: int) -> str:
    """The error for line `line`'s transistors, `far` from their nearest
    `tap("vss")` row."""
    limit = tech.tap_distance("core")
    return re.escape(
        f'line {line}: the nearest `tap("vss")` row is {far / 1000:g} um away; '
        f"{tech.name} allows {limit / 1000:g} um. Add a tap row nearer."
    )


class DistanceTest(unittest.TestCase):
    """Once the rows are placed: the nearest tap that reaches a row is
    within the PDK's latch-up distance of all its diffusion."""

    def test_a_tap_reaches_as_far_as_the_pdk_allows(self) -> None:
        """From the middle of the tap to the far edge of the row's
        diffusion, the PDK's limit is allowed and a grid step more isn't,
        whether the tap is below the row or above it."""
        for name in testing.PDKS:
            tech = testing.tech(name)
            limit = tech.tap_distance("core")
            devices = testing.inverter(tech.pdk)
            for picture, line in (("MN\ntap vss", 1), ("tap vss\nMN", 2)):
                with self.subTest(name=name, picture=picture):
                    rows, _ = testing.planned(picture, devices)
                    drawn = building.upright(tech, rows)
                    taps.check_distances(tech, rows, _apart(drawn, limit))
                    far = limit + tech.grid
                    with self.assertRaisesRegex(RowsError, _too_far(tech, line, far)):
                        taps.check_distances(tech, rows, _apart(drawn, far))

    def test_the_nearest_tap_that_reaches_counts(self) -> None:
        """MN's tap below is too far, and the one above, nearer, is beyond
        the PMOS row's well; with taps that reach above and below, the
        nearer may be on either side."""
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                limit = tech.tap_distance("core")
                far = limit + tech.grid
                devices = testing.inverter(tech.pdk)
                rows, _ = testing.planned("tap vss\nMP\ntap vdd\nMN\ntap vss", devices)
                # Bottom up; MN stays where it is drawn, from y = 0.
                below, mn, ntap, mp, above = building.upright(tech, rows)
                top = mn.active.y1
                placed = [
                    _moved(below, top - far),
                    mn,
                    _moved(ntap, top + 1000),
                    _moved(mp, top + 3000),
                    _moved(above, top + 5000),
                ]
                with self.assertRaisesRegex(RowsError, _too_far(tech, 4, far)):
                    taps.check_distances(tech, rows, placed)
                # The tap rows that reach MN: the one below, and not the one
                # above, beyond the PMOS row's well.
                self.assertEqual(taps.reaching(rows, placed, 1, "vss"), [far])
                rows, _ = testing.planned("tap vss\nMN\ntap vss", devices)
                below, mn, above = building.upright(tech, rows)
                for under, over in ((limit, far), (far, limit)):
                    placed = [
                        _moved(below, mn.active.y1 - under),
                        mn,
                        _moved(above, mn.active.y0 + over),
                    ]
                    taps.check_distances(tech, rows, placed)

    def test_a_pdk_that_gives_no_latch_up_distance_is_refused(self) -> None:
        """Rather than allowing any distance: the rows draw their taps by
        the figure."""

        def unlimited(descriptor: pdk_pb2.Pdk) -> None:
            descriptor.signoff.tap_distance.unchecked.reason = "a test's"

        tech = testing.varied("sky130A", change=unlimited)
        rows, _ = testing.planned("MN\ntap vss", testing.inverter(tech.pdk))
        tap, mn = building.upright(tech, rows)
        with self.assertRaisesRegex(
            TechError, "answers the tap distance .* as unchecked"
        ):
            taps.check_distances(tech, rows, [tap, building.shifted(mn, 0, 1_000_000)])


if __name__ == "__main__":
    unittest.main()
