# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests the resistor current check's program (resistor_currents_report.rs)
as a sweep runs it, through resistor_currents_program.py, of readings
built in process: a block under test whose top names no module of it. The
check's reports of its fixtures are resistor_currents_fixtures_test.rs's
(resistor_currents_fixtures.py), its measuring on plain data
resistor_currents_tests.rs's."""

from __future__ import annotations

import unittest
from collections.abc import Sequence
from typing import Any

from ledare.pdk import testing as pdk_testing
from ledare.signoff import pool, pool_readings
from ledare.signoff.electromigration.at import At
from ledare.signoff.electromigration.entering import Measured
from ledare.signoff.flat_devices import flat_devices
from ledare.signoff.testing import loaded_spec
from ledare.spec.conditions import Condition
from ledare.spec.spec import Spec
from ledare.toolbox.signoff.resistor_currents import resistor_currents_program

GF180 = pdk_testing.load("gf180mcuD")


def _made_up(
    spec: Spec[Any, Any], conditions: Sequence[Condition]
) -> dict[At, Measured]:
    """0.3 mA through every resistor, at each DC state and condition."""
    resistors = [
        flat
        for flat, _, device in flat_devices(spec.dut)
        if device.WhichOneof("kind") == "pdk_resistor"
    ]
    return {
        At("midway", condition.describe()): {
            flat: {"a": 3e-4, "b": -3e-4, "body": 0.0} for flat in resistors
        }
        for condition in conditions
    }


class ProgramTest(unittest.TestCase):
    def test_a_block_under_test_without_its_top_module(self) -> None:
        """A block under test whose top names no module of it raises the
        bare StopIteration of `Block.module`'s `next` through the program,
        as flat_devices.py's `flat_devices` does: resistor_currents_tests.rs
        holds the crate's, of a file's readings; this, the program's, end
        to end."""
        spec = loaded_spec(GF180)
        readings = pool_readings.of_spec(
            spec, "//t", "gf180mcuD", "resistor_currents", currents=_made_up
        )
        readings.message.dut.top = "absent"
        with self.assertRaises(StopIteration) as raised:
            resistor_currents_program.measure(
                pool.Given(
                    target="//t",
                    pdk=GF180,
                    package=spec.dut.package,
                    cell=None,
                    readings=readings,
                    answers=None,
                )
            )
        self.assertEqual(raised.exception.args, ())


if __name__ == "__main__":
    unittest.main()
