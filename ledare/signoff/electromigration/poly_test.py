"""Tests poly.py's binding over the crate that measures a cell's poly
(`_poly`): what it reads, before it runs any code of its arguments; a
region's key that names no region, or of another kind; each state named by
the caller's own strings; and the descriptor's bytes that a `Tech` read.
What the crate measures of poly is its own tests' (poly_tests.rs, and of
cells drawn, poly_currents_tests.rs and check_tests.rs), which poly_test.py's
other cases moved to (proposals/layout_in_rust.md, step 16j); these go with
the binding."""

from __future__ import annotations

import dataclasses
import unittest
from typing import Any

from ledare.layout.cell import Cell
from ledare.layout.geometry import Rect
from ledare.layout.tech import Resistances, Tech, TechError
from ledare.pdk import pdk_pb2
from ledare.signoff.electromigration import _poly
from ledare.signoff.electromigration.at import At
from ledare.signoff.electromigration.entering import Entering
from ledare.signoff.electromigration.poly import measure_poly_entering
from ledare.signoff.electromigration.shapes import ElectromigrationError
from ledare.signoff.electromigration.testing import GF180, MA, TECH, TT, diffusion

# Poly's resistance per square, gf180mcuD's, as its sign-off file gives it
# (Magic's tech file).
POLY: dict[Resistances, float] = {"typical": 7.3, "high": 15.0, "low": 1.0}

# A DC state at the typical condition.
AT = At("midway", TT)


def _jumper(cell: Cell, x0: int, x1: int, width: int) -> None:
    """A run of poly of net a from `x0` to `x1`, `width` wide, at y 0, with
    a contact and an m1 pad over each end."""
    cell.add("poly", Rect(x0, 0, x1, width), "a")
    for x in (x0, x1 - 400):
        pad = Rect(x, 0, x + 400, max(width, 400))
        cell.add("poly", pad, "a")
        cell.add("contact", Rect.centered(pad.cx, pad.cy, 220, 220), "a")
        cell.add("m1", pad, "a")


def _beside() -> tuple[Cell, dict[At, Entering]]:
    """Poly beside an m1 wire of net a, each 0.4 um wide, joined at both
    ends by one contact, 9.6 um apart, and 1 mA into the wire's diffusion
    at its left end, out of its pin at its right."""
    cell = Cell("beside")
    _jumper(cell, 0, 10000, 400)
    region = diffusion(cell, "a", Rect(-2000, 0, -1000, 1000))
    cell.add("m1", Rect(-2000, 0, -1000, 1000), "a")
    cell.add("m1", Rect(-2000, 0, 12000, 400), "a")
    cell.pin("a", "m1", Rect(11000, 0, 12000, 400))
    cell.freeze()
    return cell, {AT: Entering({region: MA}, {region: MA})}


class BindingTest(unittest.TestCase):
    """What the crate's binding reads: every argument whole, of exact kinds,
    before it runs any code of theirs; a region's key that names no region
    passed over, as poly.py read each region's alone; and each state named
    by the caller's own strings."""

    def _jumper(self) -> tuple[Cell, int]:
        cell = Cell("jumper")
        _jumper(cell, 0, 4000, 180)
        region = diffusion(cell, "a", Rect(-2000, 0, -1000, 1000))
        cell.add("m1", Rect(-2000, 0, 400, 1000), "a")
        cell.pin("a", "m1", Rect(3600, 0, 4000, 400))
        cell.freeze()
        return cell, region

    def test_the_rules_are_those_that_tech_read(self) -> None:
        """A change to the descriptor after its `Tech` was made reaches no
        run: the binding reads the descriptor's bytes that `Tech` read
        (`Tech.descriptor_bytes`), though every limit is halved, its
        column's label made 135 °C, and every resistance, which splits
        the wire's current with the poly beside it, doubled after
        (measure_test.py's `RulesTest`, whose measuring went with
        measure.py; !1382's review)."""
        descriptor = pdk_pb2.Pdk()
        descriptor.CopyFrom(GF180.descriptor)
        tech = Tech(dataclasses.replace(GF180, descriptor=descriptor))
        cell, state = _beside()
        before = measure_poly_entering(cell, tech, state, POLY)
        self.assertNotEqual(before[0], [])
        rules = descriptor.signoff.electromigration.limits
        tech.limit_column(125).temperature.value = 135
        for column in rules.columns:
            for limit in column.limits:
                limit.unidirectional.value /= 2
        for resistance in rules.resistances:
            for corner in (resistance.typical, resistance.high, resistance.low):
                corner.value *= 2
        self.assertEqual(measure_poly_entering(cell, tech, state, POLY), before)

    def test_no_code_of_an_argument_runs_before_it_is_refused(self) -> None:
        """A sheet that converts itself to a float is refused for its kind,
        its conversion never run, beside a face of a shape that the cell
        doesn't have."""
        ran: list[str] = []

        class Sheet:
            def __float__(self) -> float:
                ran.append("sheet")
                return 1.0

        with self.assertRaises((TypeError, ValueError)):
            _poly.measure(
                [],
                [],
                [(0, 0, "poly", (0, 0, 1, 1))],
                ([], [], [], []),
                [],
                TECH.descriptor_bytes,
                [],
                (Sheet(), 1.0, 1.0),
                1.0,
                3.0,
                ElectromigrationError,
                TechError,
            )
        self.assertEqual(ran, [])

    def test_a_key_that_names_no_region_is_passed_over(self) -> None:
        """A key past 64 bits, which no region has, changes nothing."""
        cell, region = self._jumper()
        alone = {AT: Entering({region: MA}, {region: MA})}
        found = {AT: Entering({region: MA, 2**70: MA}, {region: MA})}
        self.assertEqual(
            measure_poly_entering(cell, TECH, found, POLY),
            measure_poly_entering(cell, TECH, alone, POLY),
        )

    def test_a_key_of_another_kind_is_refused(self) -> None:
        """A region's key that isn't an int, 100.0, which Python's dict
        reads as 100, is refused rather than passed over."""
        cell, region = self._jumper()
        amperes: dict[Any, float] = {float(region): MA}
        found = {AT: Entering(amperes, {region: MA})}
        with self.assertRaisesRegex(TypeError, "a region's key must be an int"):
            measure_poly_entering(cell, TECH, found, POLY)

    def test_a_state_is_named_by_the_caller_s_own_strings(self) -> None:
        """A state whose name isn't text, a lone surrogate, names its runs
        as given."""
        cell, region = self._jumper()
        at = At("\ud800", TT)
        runs, _ = measure_poly_entering(
            cell, TECH, {at: Entering({region: MA}, {region: MA})}, POLY
        )
        self.assertTrue(runs)
        self.assertTrue(all(run.at is at for run in runs))


if __name__ == "__main__":
    unittest.main()
