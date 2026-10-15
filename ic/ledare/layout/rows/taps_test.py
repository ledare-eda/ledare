"""Tests the checks that every transistor row has a tap of its bulk net that
reaches it, within the PDK's latch-up distance once the rows are placed, and
that rows share bulk nets as the substrate and the wells join them
(`taps`)."""

from __future__ import annotations

import copy
import re
import unittest
from collections.abc import Mapping, Sequence

from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout import mos
from ic.ledare.layout.rows import RowsError, building, taps, testing
from ic.ledare.layout.tech import Tech
from ic.ledare.pdk import pdk_pb2


def _transistors(tech: Tech, bulks: Mapping[str, str]) -> dict[str, circuit_pb2.Mosfet]:
    """The inverter's transistors (`testing.inverter`) under each name of
    `bulks`, with their sources on its bulk net: PMOS for the names that
    start with MP, NMOS for the others."""
    inverter = testing.inverter(tech.pdk)
    devices: dict[str, circuit_pb2.Mosfet] = {}
    for name, bulk in bulks.items():
        mosfet = copy.deepcopy(inverter["MP" if name.startswith("MP") else "MN"])
        mosfet.s = mosfet.b = bulk
        devices[name] = mosfet
    return devices


def _check_unplaced(
    tech: Tech, picture: str, devices: Mapping[str, circuit_pb2.Mosfet]
) -> None:
    """Checks the taps of `picture` as `draw` does before routing: its rows
    planned and drawn in their own coordinates, without distances."""
    rows, _ = testing.planned(picture, devices)
    taps.check_taps(tech, rows, testing.upright(tech, rows), distances=False)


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
    `tap vss` row."""
    limit = tech.rules.max_tap_distance_nm
    return re.escape(
        f"line {line}: the nearest `tap vss` row is {far / 1000:g} um away; "
        f"{tech.name} allows {limit / 1000:g} um. Add a tap row nearer."
    )


class ReachTest(unittest.TestCase):
    """Before the rows are placed: a tap of each row's bulk net that
    reaches it, in its well or outside wells as the row is."""

    def test_a_tap_doesnt_reach_across_a_well(self) -> None:
        """MN's substrate tap above the PMOS row's well doesn't reach it,
        but one below MN does."""
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                devices = testing.inverter(tech.pdk)
                picture = "tap vss\nMP\ntap vdd\nMN"
                rows, _ = testing.planned(picture + "\ntap vss", devices)
                taps.check_taps(
                    tech, rows, testing.upright(tech, rows), distances=False
                )
                rows, _ = testing.planned(picture, devices)
                with self.assertRaisesRegex(
                    RowsError,
                    "line 4: no `tap vss` row reaches these NMOS transistors' "
                    "bulk without crossing a well",
                ):
                    taps.check_taps(
                        tech, rows, testing.upright(tech, rows), distances=False
                    )

    def test_a_well_tap_reaches_only_through_its_well(self) -> None:
        """MP2 reaches the well tap above MP1 in their well, and MN the
        substrate tap below MN2; but a substrate tap between MP1 and MP2
        puts them in wells of their own, and MP2's has no tap, whether the
        well tap is above the rows or below them."""
        for name in testing.PDKS:
            tech = testing.tech(name)
            devices = _transistors(
                tech, {"MP1": "vdd", "MP2": "vdd", "MN": "vss", "MN2": "vss"}
            )
            with self.subTest(name):
                _check_unplaced(tech, "tap vdd\nMP1\nMP2\nMN\nMN2\ntap vss", devices)
            for picture, line in (
                ("tap vdd\nMP1\ntap vss\nMP2\nMN\ntap vss", 4),
                ("tap vss\nMN\nMP2\ntap vss\nMP1\ntap vdd", 3),
            ):
                with self.subTest(name, picture=picture):
                    with self.assertRaisesRegex(
                        RowsError,
                        f"line {line}: no `tap vdd` row reaches these PMOS "
                        "transistors' bulk in their well",
                    ):
                        _check_unplaced(tech, picture, devices)

    def test_every_transistor_row_needs_a_tap_of_its_bulk(self) -> None:
        tech = testing.tech("sky130A")
        devices = testing.inverter(tech.pdk)
        cases = {
            "MN\nMP\ntap vdd": (
                "line 1: no `tap vss` row reaches these NMOS transistors' bulk "
                "without crossing a well"
            ),
            "MP\nMN\ntap vss": (
                "line 1: no `tap vdd` row reaches these PMOS transistors' bulk in "
                "their well"
            ),
        }
        for picture, message in cases.items():
            with self.subTest(picture):
                with self.assertRaisesRegex(RowsError, message):
                    _check_unplaced(tech, picture, devices)


class BulksTest(unittest.TestCase):
    """The rows' bulk nets: one for each row, for each run of rows in a
    well, and for all the rows outside wells, on the substrate."""

    def setUp(self) -> None:
        self.tech = testing.tech("sky130A")

    def test_a_rows_transistors_and_their_images_share_a_bulk(self) -> None:
        devices = testing.pair(self.tech.pdk)
        devices["M2"].b = "x"
        with self.assertRaisesRegex(
            RowsError,
            "line 1: the transistors of a row must share a bulk net, not vss, x",
        ):
            _check_unplaced(self.tech, "M1 | M2\nM0 | M0\ntap vss", devices)

    def test_the_rows_in_a_well_share_a_bulk(self) -> None:
        """Wells apart can be on different nets; in one, the error names the
        highest row whose bulk isn't the top one's."""
        devices = _transistors(
            self.tech, {"MP1": "vdd", "MP2": "s2", "MP3": "s2", "MN": "vss"}
        )
        _check_unplaced(
            self.tech, "tap vdd\nMP1\ntap vss\nMP2\ntap s2\nMN\ntap vss", devices
        )
        with self.assertRaisesRegex(
            RowsError,
            "line 3: the rows in a well must share a bulk net, not s2, vdd; put a "
            "row that isn't in a well between them",
        ):
            _check_unplaced(self.tech, "tap vdd\nMP1\nMP2\nMP3\ntap vss\nMN", devices)

    def test_a_well_at_the_bottom_is_a_well_of_its_own(self) -> None:
        """The well of the bottom rows, a well tap and MP, isn't the
        substrate's, though the top row is in a well too: the two wells
        and the substrate between them may each have a bulk net of their
        own."""
        devices = _transistors(self.tech, {"MP": "vdd", "MN": "vss", "MP2": "s2"})
        _check_unplaced(self.tech, "tap s2\nMP2\nMN\ntap vss\nMP\ntap vdd", devices)

    def test_the_rows_outside_wells_share_a_bulk_across_wells(self) -> None:
        """MN1 and MN2 are both on the substrate, though a well is between
        them."""
        devices = _transistors(self.tech, {"MN1": "vss", "MP": "vdd", "MN2": "s2"})
        with self.assertRaisesRegex(
            RowsError,
            "line 5: the rows outside wells are all on the substrate, so they "
            "must share a bulk net, not s2, vss",
        ):
            _check_unplaced(
                self.tech, "tap vss\nMN1\nMP\ntap vdd\nMN2\ntap s2", devices
            )


class DistanceTest(unittest.TestCase):
    """Once the rows are placed: the nearest tap that reaches a row is
    within the PDK's latch-up distance of all its diffusion."""

    def test_a_tap_reaches_as_far_as_the_pdk_allows(self) -> None:
        """From the middle of the tap to the far edge of the row's
        diffusion, the PDK's limit is allowed and a grid step more isn't,
        whether the tap is below the row or above it; before the rows are
        placed, distances aren't checked."""
        for name in testing.PDKS:
            tech = testing.tech(name)
            limit = tech.rules.max_tap_distance_nm
            devices = testing.inverter(tech.pdk)
            for picture, line in (("MN\ntap vss", 1), ("tap vss\nMN", 2)):
                with self.subTest(name=name, picture=picture):
                    rows, _ = testing.planned(picture, devices)
                    drawn = testing.upright(tech, rows)
                    taps.check_taps(tech, rows, _apart(drawn, limit))
                    far = limit + tech.grid
                    with self.assertRaisesRegex(RowsError, _too_far(tech, line, far)):
                        taps.check_taps(tech, rows, _apart(drawn, far))
                    taps.check_taps(tech, rows, _apart(drawn, far), distances=False)

    def test_the_nearest_tap_that_reaches_counts(self) -> None:
        """MN's tap below is too far, and the one above, nearer, is beyond
        the PMOS row's well; with taps that reach above and below, the
        nearer may be on either side."""
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                limit = tech.rules.max_tap_distance_nm
                far = limit + tech.grid
                devices = testing.inverter(tech.pdk)
                rows, _ = testing.planned("tap vss\nMP\ntap vdd\nMN\ntap vss", devices)
                # Bottom up; MN stays where it is drawn, from y = 0.
                below, mn, ntap, mp, above = testing.upright(tech, rows)
                top = mn.active.y1
                placed = [
                    _moved(below, top - far),
                    mn,
                    _moved(ntap, top + 1000),
                    _moved(mp, top + 3000),
                    _moved(above, top + 5000),
                ]
                with self.assertRaisesRegex(RowsError, _too_far(tech, 4, far)):
                    taps.check_taps(tech, rows, placed)
                rows, _ = testing.planned("tap vss\nMN\ntap vss", devices)
                below, mn, above = testing.upright(tech, rows)
                for under, over in ((limit, far), (far, limit)):
                    placed = [
                        _moved(below, mn.active.y1 - under),
                        mn,
                        _moved(above, mn.active.y0 + over),
                    ]
                    taps.check_taps(tech, rows, placed)

    def test_a_pdk_without_a_latch_up_distance_allows_any(self) -> None:
        def unlimited(rules: pdk_pb2.LayoutRules) -> None:
            rules.max_tap_distance_nm = 0

        tech = testing.varied("sky130A", change=unlimited)
        rows, _ = testing.planned("MN\ntap vss", testing.inverter(tech.pdk))
        tap, mn = testing.upright(tech, rows)
        taps.check_taps(tech, rows, [tap, building.shifted(mn, 0, 1_000_000)])


if __name__ == "__main__":
    unittest.main()
