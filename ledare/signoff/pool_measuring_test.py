# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests of what the checks that read the electromigration check's pool
beside it share of how they measure (pool_measuring.py), on one check's
report: what the spec declares, and why a check has nothing to measure.
Each check's own test holds that it passes its report and its answer."""

from __future__ import annotations

import unittest
from typing import Any

from ledare.circuit import circuit_pb2
from ledare.pdk import pdk_pb2, signoff_pb2
from ledare.signoff import pool_measuring, pool_readings
from ledare.signoff.electromigration.testing import (
    BiasedSpec,
    IdleSpec,
    inverter_spec,
)
from ledare.signoff.readings import Readings, VoltageReadings
from ledare.signoff.voltages import voltages_report_pb2
from ledare.spec.spec import Spec


def _declared(spec: Spec[Any, Any]) -> Readings:
    """What `spec` declares and refuses, as a check's readings give it."""
    return pool_readings.of_spec(
        spec, "//t:a", spec.pdk.name, "voltages", voltages=_unread
    )


def _unread(spec: object, conditions: object) -> VoltageReadings:
    raise AssertionError("read the pool")


class UncheckedTest(unittest.TestCase):
    def test_why(self) -> None:
        """Of a block with what the check holds, a block without a spec, a
        spec that declares nothing, which the report records, and a PDK
        that answers the hazard unchecked."""
        figures = signoff_pb2.ResistorCurrents(
            limits=signoff_pb2.ResistorCurrentFigures(), source="a source"
        )
        report = voltages_report_pb2.VoltagesReport()
        self.assertEqual(
            pool_measuring.unchecked(report, False, "sky130A", figures, "//t:a", 1),
            "//t:a has no spec",
        )
        idle = inverter_spec(cls=IdleSpec)
        pool_measuring.declare(report, _declared(idle))
        self.assertEqual(
            (list(report.declared), report.no_activity),
            ([], "a fixture whose input nothing drives"),
        )
        self.assertEqual(
            pool_measuring.unchecked(report, True, "sky130A", figures, "//t:a", 1),
            "its spec declares no DC state and no activity: "
            f"{report.no_operating_point}; {report.no_activity}",
        )
        report.Clear()
        spec = inverter_spec(cls=BiasedSpec)
        pool_measuring.declare(report, _declared(spec))
        self.assertEqual(list(report.declared), ["the DC state midway"])
        self.assertEqual(
            pool_measuring.unchecked(report, True, "sky130A", figures, "//t:a", 1), ""
        )
        unanswered = signoff_pb2.HighVoltageWells(
            unchecked=pdk_pb2.Unchecked(reason="it marks wells by their devices")
        )
        self.assertEqual(
            pool_measuring.unchecked(report, True, "gf180mcuD", unanswered, "//t:a", 1),
            "gf180mcuD answers it unchecked: it marks wells by their devices",
        )
        # Which the report records, by which the test waives the opt-out.
        self.assertTrue(report.unanswered)

    def test_without_what_the_check_holds(self) -> None:
        """A block without what the check holds has nothing at risk, with a
        spec or without one: the PDK's answer alone says why the check has
        nothing to read."""
        figures = signoff_pb2.ResistorCurrents(
            limits=signoff_pb2.ResistorCurrentFigures(), source="a source"
        )
        report = voltages_report_pb2.VoltagesReport()
        self.assertEqual(
            pool_measuring.unchecked(report, False, "sky130A", figures, "//t:a", 0), ""
        )
        idle = inverter_spec(cls=IdleSpec)
        pool_measuring.declare(report, _declared(idle))
        self.assertEqual(
            pool_measuring.unchecked(report, True, "sky130A", figures, "//t:a", 0), ""
        )
        unanswered = signoff_pb2.HighVoltageWells(
            unchecked=pdk_pb2.Unchecked(reason="it marks wells by their devices")
        )
        self.assertEqual(
            pool_measuring.unchecked(
                report, False, "gf180mcuD", unanswered, "//t:a", 0
            ),
            "gf180mcuD answers it unchecked: it marks wells by their devices",
        )


class CountTest(unittest.TestCase):
    def test_every_level(self) -> None:
        """The devices of the kinds asked for, the top module's and each
        placed module's, as often as it is placed."""
        leaf = circuit_pb2.Module(
            name="leaf",
            netlist=circuit_pb2.Netlist(
                devices=[
                    circuit_pb2.Device(name="M1", mosfet=circuit_pb2.Mosfet()),
                    circuit_pb2.Device(
                        name="R1", pdk_resistor=circuit_pb2.PdkResistor()
                    ),
                ]
            ),
        )
        top = circuit_pb2.Module(
            name="top",
            netlist=circuit_pb2.Netlist(
                instances=[
                    circuit_pb2.Instance(name="X1", module="leaf"),
                    circuit_pb2.Instance(name="X2", module="leaf"),
                ],
                devices=[
                    circuit_pb2.Device(
                        name="C1", pdk_capacitor=circuit_pb2.PdkCapacitor()
                    )
                ],
            ),
        )
        package = circuit_pb2.Package(top="top", modules=[leaf, top])
        self.assertEqual(pool_measuring.count(package, ("mosfet",)), 2)
        self.assertEqual(pool_measuring.count(package, ("pdk_capacitor",)), 1)
        self.assertEqual(pool_measuring.count(package, ("pdk_diode",)), 0)
        self.assertEqual(
            pool_measuring.count(package, ("mosfet", "pdk_resistor", "pdk_capacitor")),
            5,
        )


if __name__ == "__main__":
    unittest.main()
