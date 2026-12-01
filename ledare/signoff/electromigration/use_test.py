# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests use.py: what a spec declares that the check reads, the conditions
of its use, in words, and a PDK that gives no limits to hold them to."""

from __future__ import annotations

import unittest

from ledare.layout.tech import Tech
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import pdk_pb2
from ledare.signoff.electromigration.shapes import ElectromigrationError
from ledare.signoff.electromigration.testing import (
    GF180,
    TECH,
    BiasedSpec,
    IdleSpec,
    LogicSpec,
    inverter_spec,
)
from ledare.signoff.electromigration.use import conditions_of, declared
from ledare.signoff.readings import described


class ConditionsTest(unittest.TestCase):
    """What the check simulates, and at which conditions, without
    simulating."""

    def test_what_a_spec_declares(self) -> None:
        self.assertEqual(declared(BiasedSpec), ["the DC state midway"])
        self.assertEqual(declared(LogicSpec), ["the activity cycling"])
        self.assertEqual(declared(IdleSpec), [])
        self.assertEqual(declared(None), [])

    def test_the_conditions_in_words(self) -> None:
        """Each of their corners, passive corners, temperatures and supplies
        once, in their order."""
        conditions = conditions_of(
            inverter_spec(celsius=85, scales=(0.8, 1.2)), TECH, "//t:inverter"
        )
        self.assertEqual(
            described(conditions),
            "tt, ff, ss, fs and sf, passives tt, ll, hh, hl and lh, 85 °C, "
            "vdd 2.64 and 3.96 V",
        )
        self.assertEqual(
            described(conditions[:1]), "tt, passives tt, 85 °C, vdd 2.64 V"
        )

    def test_a_pdk_without_limits(self) -> None:
        bare = pdk_pb2.Pdk()
        bare.CopyFrom(GF180.descriptor)
        bare.signoff.electromigration.limits.ClearField("columns")
        with self.assertRaisesRegex(
            ElectromigrationError,
            "//t:inverter on gf180mcuD: gf180mcuD's descriptor gives no "
            "electromigration limits",
        ):
            conditions_of(inverter_spec(), Tech(pdk_lib.Pdk(bare)), "//t:inverter")


if __name__ == "__main__":
    unittest.main()
