# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests limits.py: the PDK's limits filled from estimates of Ledare's own,
which cover a use or don't, as a block takes them; and an uncovered use's
error, which names the decline that left it uncovered."""

from __future__ import annotations

import unittest

from ledare.layout.tech import Tech, TechError
from ledare.pdk import check_estimates
from ledare.quantity.quantity import value_in
from ledare.signoff.electromigration.limits import (
    derating,
    estimate_overrides,
    limits_of,
    uncovered,
)
from ledare.signoff.electromigration.testing import (
    GF180,
    TECH,
    estimated_column,
    estimated_plate,
    inverter_spec,
)
from ledare.signoff.electromigration.use import conditions_of


def _limit(
    tech: Tech, layer: str, celsius: float, figure: str = "unidirectional"
) -> float:
    """`layer`'s `figure` of a current limit at `celsius`, in mA per um of a
    wire's width or per cut: of its one entry, on no conductor below, in
    the column that covers `celsius` (`Tech.limit_column`), as the crate
    `tech` reads it (ledare/layout/model/tech_tests.rs); none of a layer
    that the limits mark unlimited, which the crate refuses."""
    assert layer not in tech.unlimited, f"{layer} is unlimited"
    (limit,) = [
        found
        for found in tech.limit_column(celsius).limits
        if found.layer == layer and not found.below
    ]
    return value_in(getattr(limit, figure), "mA" if tech.is_cut(layer) else "mA/um")


class LimitsTest(unittest.TestCase):
    """The PDK's limits filled from estimates of Ledare's own, as the pool's
    planning and its checks fill them (`limits_of`): a column above the
    PDK's hottest covers a use there, unless the block declines it, and is
    the block's own derating where it gives one."""

    def setUp(self) -> None:
        self.column = estimated_column()
        self.plate = estimated_plate()

    def test_a_column_covers_a_use_above_the_hottest(self) -> None:
        with self.assertRaisesRegex(TechError, "no source covers gf180mcuD at 150 °C"):
            conditions_of(inverter_spec(celsius=150), TECH, "//t:inverter")
        found = limits_of(GF180, [self.column], [self.plate])
        tech = Tech(found.pdk)
        conditions = conditions_of(inverter_spec(celsius=150), tech, "//t:inverter")
        self.assertEqual({c.temperature_c for c in conditions}, {150})
        self.assertEqual(value_in(tech.limit_column(150).temperature, "degC"), 150)
        self.assertAlmostEqual(_limit(tech, "m1", 150), 0.5 * 0.67)
        self.assertAlmostEqual(_limit(tech, "capm", 150), 0.4)
        self.assertAlmostEqual(_limit(tech, "capm", 90), 0.8)
        self.assertNotIn("capm", tech.unlimited)
        self.assertEqual(found.deratings, {"estimated_column": 0.5})
        self.assertEqual(derating(GF180, self.column), 0.5)
        self.assertEqual(
            sorted(f.figure for f in found.filled.of(check_estimates.ELECTROMIGRATION)),
            ["110 °C: capm", "125 °C: capm", "150 °C", "150 °C: capm", "85 °C: capm"],
        )
        # The PDK's own, untouched.
        self.assertEqual(found.pdk.descriptor.layout, GF180.descriptor.layout)
        self.assertIn("capm", Tech(GF180).unlimited)

    def test_a_declined_column_covers_nothing(self) -> None:
        """A use above the hottest fails as where no source covers it; the
        check's figures alone still fill the PDK's columns."""
        found = limits_of(
            GF180, [self.column], [self.plate], declined=["estimated_column"]
        )
        tech = Tech(found.pdk)
        with self.assertRaisesRegex(
            TechError, "no source covers gf180mcuD at 150 °C"
        ) as raised:
            conditions_of(inverter_spec(celsius=150), tech, "//t:inverter")
        self.assertAlmostEqual(_limit(tech, "capm", 125), 0.6)
        self.assertEqual(found.deratings, {})
        self.assertEqual(found.declined, {"estimated_column": (150.0,)})
        # The error names the decline that left the use uncovered, as the
        # check's report says it; not one above the declined column, nor
        # where no limits are given.
        error = str(raised.exception)
        self.assertEqual(
            uncovered(error, found),
            f"{error}; the target declines estimated_column, Ledare's estimate "
            "of the limits above the PDK's hottest, which would cover it",
        )
        with self.assertRaises(TechError) as hotter:
            conditions_of(inverter_spec(celsius=175), tech, "//t:inverter")
        self.assertEqual(uncovered(str(hotter.exception), found), str(hotter.exception))
        self.assertEqual(uncovered(error, None), error)
        self.assertEqual(
            uncovered(error, limits_of(GF180, [self.column], [self.plate])), error
        )

    def test_an_overridden_column_is_the_blocks_derating(self) -> None:
        """Every figure of the column, the block's share of the hottest's;
        Ledare's derating stays what the report names."""
        found = limits_of(
            GF180, [self.column], overrides=estimate_overrides(["estimated_column|0.4"])
        )
        tech = Tech(found.pdk)
        self.assertAlmostEqual(_limit(tech, "m1", 150), 0.4 * 0.67)
        self.assertAlmostEqual(_limit(tech, "via1", 150, "bidirectional"), 0.4 * 0.28)
        self.assertEqual(found.deratings, {"estimated_column": 0.5})

    def test_a_derating_holds_nothing_above_the_hottests_figures(self) -> None:
        """A block's derating above 1 would hold the column above the
        PDK's hottest more loosely than the hottest: the merge refuses
        it."""
        with self.assertRaisesRegex(check_estimates.FillError, "looser than its"):
            limits_of(GF180, [self.column], overrides={"estimated_column": 1.5})
        found = limits_of(GF180, [self.column], overrides={"estimated_column": 1.0})
        self.assertAlmostEqual(_limit(Tech(found.pdk), "m1", 150), 0.67)

    def test_what_a_block_takes_is_of_what_the_planning_reads(self) -> None:
        for declined, overrides in (
            (["estimated_plate"], {}),
            ([], {"estimated_other": 0.4}),
            (["estimated_column"], {"estimated_column": 0.4}),
            ([], {"estimated_column": 0.0}),
        ):
            with self.subTest(declined=declined, overrides=overrides):
                with self.assertRaises(ValueError):
                    limits_of(GF180, [self.column], [self.plate], declined, overrides)
        with self.assertRaisesRegex(ValueError, "isn't <estimate>"):
            estimate_overrides(["estimated_column"])


if __name__ == "__main__":
    unittest.main()
