# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests the high-voltage wells' program (high_voltage_wells_report.rs) as
a sweep and a test run it, through programs.py and
high_voltage_wells_program.py: the cells of another top than the circuit's
refused, the PDK's sign-off file loaded before the cells are asked for, and
an uncovered use's error in the check's own words. The check's reports of
the cells that Ledare draws and of the readings of a target, made up or
simulated in process, are high_voltage_wells_fixtures_test.rs's, of the
fixtures that the build writes (high_voltage_wells_fixtures.py); its
measuring on plain data is the crate's own tests'
(high_voltage_wells_tests.rs)."""

from __future__ import annotations

import unittest
import unittest.mock
from collections.abc import Sequence
from typing import Any

from ledare import units
from ledare.circuit import circuit_pb2
from ledare.layout.cell import Cell
from ledare.layout.geometry import Rect
from ledare.pdk import answers_files
from ledare.pdk import signoff as signoff_lib
from ledare.pdk import testing as pdk_testing
from ledare.pdk.pdk import PdkError
from ledare.signoff import pool, pool_readings, programs
from ledare.signoff.electromigration.inverters import inverter_layout, inverter_spec
from ledare.signoff.electromigration.shapes import ElectromigrationError
from ledare.signoff.high_voltage_wells import high_voltage_wells_report_pb2
from ledare.signoff.readings import Readings, VoltageReadings
from ledare.signoff.readings_pb2 import PoolReadings
from ledare.spec.conditions import Condition
from ledare.spec.spec import Spec
from ledare.toolbox.signoff import config_files
from ledare.toolbox.signoff.high_voltage_wells import high_voltage_wells_program

SKY130 = pdk_testing.load("sky130A")


def _run(
    cells: bytes, circuit: bytes, readings: bytes
) -> high_voltage_wells_report_pb2.HighVoltageWellsReport:
    """The report that the action's program writes of `cells`, `circuit`
    and `readings` on sky130A, run as the action runs it (programs.py)."""
    found = programs.run(
        high_voltage_wells_program.PROGRAM,
        [
            "report",
            "--cells={cells}",
            "--circuit={circuit}",
            "--pdk=sky130A",
            "--descriptor={descriptor}",
            f"--config={config_files.high_voltage_wells('sky130A')}",
            "--block=//t",
            "--readings={readings}",
            f"--pool-answers={answers_files.path('sky130A', 'pool')}",
            "--report={report}",
        ],
        {
            "cells": cells,
            "circuit": circuit,
            "descriptor": SKY130.descriptor.SerializeToString(),
            "readings": readings,
        },
        ["report"],
    )
    return high_voltage_wells_report_pb2.HighVoltageWellsReport.FromString(
        found["report"]
    )


class MainTest(unittest.TestCase):
    def test_the_cells_of_another_top(self) -> None:
        """Cells of another top than the circuit's are refused, as pool.py's
        `_cells` refused them, before the readings are read."""
        cell = Cell("t")
        cell.add("nwell", Rect(0, 0, 1000, 1000), "a")
        package = circuit_pb2.Package(top="t")
        library = cell.library("sky130A")
        library.top = "other"
        with self.assertRaisesRegex(
            ValueError, r"/cells has the cells of other, not of t$"
        ):
            _run(library.SerializeToString(), package.SerializeToString(), b"\xff")

    def test_the_sign_off_file_before_the_cells(self) -> None:
        """A sweep's measure loads the PDK's sign-off file before it asks
        for the cells, as the Python's `measure` loaded its answer first:
        its refusal, not the missing cells'."""
        package = circuit_pb2.Package(top="t")
        given = pool.Given("//t", SKY130, package, None, Readings(PoolReadings()), None)
        refusal = PdkError("the sign-off file is refused")
        with (
            unittest.mock.patch.object(signoff_lib, "load", side_effect=refusal),
            self.assertRaisesRegex(PdkError, "the sign-off file is refused"),
        ):
            high_voltage_wells_program.measure(given)

    def test_an_uncovered_use_in_the_checks_own_words(self) -> None:
        """A sweep's report, of what reading the pool raised that no source
        covers the use at a temperature: the check's error in its own words,
        which only the action's names a declined column in, of a number that
        `float` refuses too; the rest of the report as the check's Python
        wrote it, the inverter's one well counted and nothing measured."""
        drawn = inverter_layout.draw(units.um(2), SKY130)
        cell, package = drawn.cell, drawn.schematic.package
        words = "no source covers sky130A at . °C"

        def raising(
            spec: Spec[Any, Any], conditions: Sequence[Condition]
        ) -> VoltageReadings:
            raise ElectromigrationError(words)

        spec = inverter_spec(celsius=90, pdk=SKY130, scales=(0.9, 1.0, 1.083))
        readings = pool_readings.of_spec(
            spec, "//t", "sky130A", "high_voltage_wells", voltages=raising
        )
        given = pool.Given("//t", SKY130, package, cell, readings, None)
        found = high_voltage_wells_program.measure(given)
        answer = signoff_lib.load(SKY130).high_voltage_wells
        expected = high_voltage_wells_report_pb2.HighVoltageWellsReport(
            cell=package.top,
            pdk="sky130A",
            declared=["the DC state midway"],
            no_activity="the inverter held midway, biased at DC",
            error=words,
            rule=answer.limits,
            source=answer.source,
            conditions=(
                "tt, ff, ss, fs and sf, passives tt, ll, hh, hl and lh, 90 °C, "
                "vdd 1.8 V"
            ),
            states=["midway"],
            well_count=1,
        )
        self.assertEqual(found, expected)


if __name__ == "__main__":
    unittest.main()
