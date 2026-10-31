"""Tests of what the checks that read the electromigration check's pool
beside it share of how they measure (pool_measuring.py), on one check's
report: what the spec declares, and why a check has nothing to measure.
Each check's own test holds that it passes its report and its answer."""

from __future__ import annotations

import unittest

from ic.ledare.layout.electromigration.testing import (
    BiasedSpec,
    IdleSpec,
    inverter_spec,
)
from ic.ledare.layout.signoff import pool_measuring, voltages_report_pb2
from ic.ledare.pdk import pdk_pb2, signoff_pb2


class UncheckedTest(unittest.TestCase):
    def test_why(self) -> None:
        """A block without a spec, a spec that declares nothing, which the
        report records, and a PDK that answers the hazard unchecked."""
        figures = signoff_pb2.ResistorCurrents(
            limits=signoff_pb2.ResistorCurrentFigures(), source="a source"
        )
        report = voltages_report_pb2.VoltagesReport()
        self.assertEqual(
            pool_measuring.unchecked(report, None, "sky130A", figures, "//t:a"),
            "//t:a has no spec",
        )
        idle = inverter_spec(cls=IdleSpec)
        pool_measuring.declare(report, type(idle))
        self.assertEqual(
            (list(report.declared), report.no_activity),
            ([], "a fixture whose input nothing drives"),
        )
        self.assertEqual(
            pool_measuring.unchecked(report, idle, "sky130A", figures, "//t:a"),
            "its spec declares no DC state and no activity: "
            f"{report.no_operating_point}; {report.no_activity}",
        )
        report.Clear()
        spec = inverter_spec(cls=BiasedSpec)
        pool_measuring.declare(report, type(spec))
        self.assertEqual(list(report.declared), ["the DC state midway"])
        self.assertEqual(
            pool_measuring.unchecked(report, spec, "sky130A", figures, "//t:a"), ""
        )
        unanswered = signoff_pb2.HighVoltageWells(
            unchecked=pdk_pb2.Unchecked(reason="it marks wells by their devices")
        )
        self.assertEqual(
            pool_measuring.unchecked(report, spec, "gf180mcuD", unanswered, "//t:a"),
            "gf180mcuD answers it unchecked: it marks wells by their devices",
        )


if __name__ == "__main__":
    unittest.main()
