"""Tests of what the checks that read the electromigration check's pool
beside it measure from (pool.py's `Given`), and of the limits that they
find a use's temperature covered by (`planned_limits`)."""

from __future__ import annotations

import argparse
import dataclasses
import unittest

from ic.ledare.layout.signoff.pool import Given, planned_limits
from ic.ledare.layout.tech import Tech, TechError
from ic.ledare.pdk import pdk as pdk_lib

# sky130A's column at 125 °C, Ledare's estimate, which the pool's planning
# reads, and its m1's figure there, 0.374 of the 90 °C one, 2.8 mA per um.
_COLUMN = "estimated_electromigration_at_125c"
_M1_AT_90 = 2.8


class GivenTest(unittest.TestCase):
    def test_no_field_has_a_default(self) -> None:
        """What makes both that make a `Given`, a check's command line and a
        sweep, give every field: ty refuses a call that leaves out a field
        without a default."""
        for found in dataclasses.fields(Given):
            with self.subTest(field=found.name):
                self.assertIs(found.default, dataclasses.MISSING)
                self.assertIs(found.default_factory, dataclasses.MISSING)


class PlannedLimitsTest(unittest.TestCase):
    """sky130A's limits as a check's `report` command takes them, by its
    arguments, as the pool's planning does: Ledare's column at 125 °C, the
    block's own derating in its place, or none, where the block declines
    it."""

    def test_the_column_as_the_arguments_give_it(self) -> None:
        pdk = pdk_lib.load("sky130A")
        for overridden, share in (([], 0.374), ([f"{_COLUMN}|0.5"], 0.5)):
            with self.subTest(overridden=overridden):
                args = argparse.Namespace(
                    declined_estimate=[], estimate_override=overridden
                )
                tech = Tech(planned_limits(args, pdk).pdk)
                self.assertAlmostEqual(tech.current_limit("m1", 125), share * _M1_AT_90)
        args = argparse.Namespace(declined_estimate=[_COLUMN], estimate_override=[])
        covered = planned_limits(args, pdk)
        self.assertEqual(covered.declined, {_COLUMN: (125.0,)})
        with self.assertRaisesRegex(TechError, "no source covers sky130A at 125 °C"):
            Tech(covered.pdk).limit_column(125)


if __name__ == "__main__":
    unittest.main()
