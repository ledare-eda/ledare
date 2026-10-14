"""Tests for conditions, expectations and running specs."""

from __future__ import annotations

import unittest

from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.proto import spec_report_pb2
from ic.ledare.proto.parameters_pb2 import NoParameters
from ic.ledare.schematic.schematic import Block, Netlist
from ic.ledare.spec import runner
from ic.ledare.spec.conditions import (
    Condition,
    corners,
    nominal,
    pvt,
    supplies,
    sweep,
    temperatures,
)
from ic.ledare.spec.spec import (
    Spec,
    expect,
    expect_true,
    params_type,
    record,
    spec,
)


def _sky130() -> pdk_lib.Pdk:
    return pdk_lib.load("sky130A")


def _empty_block() -> Block:
    netlist = Netlist()
    netlist.net("a")
    return netlist.build("empty", [])


class ConditionsTest(unittest.TestCase):
    def test_nominal(self) -> None:
        (condition,) = nominal.resolve(_sky130())
        self.assertEqual(condition.corner, "tt")
        self.assertEqual(condition.temperature_c, 27)
        self.assertAlmostEqual(condition.vdd, 1.8)

    def test_product(self) -> None:
        conditions = corners("ss", "ff") * temperatures(-40, 125) * supplies(0.9)
        resolved = list(conditions.resolve(_sky130()))
        self.assertEqual(len(resolved), 4)
        self.assertEqual(
            [(c.corner, c.temperature_c) for c in resolved],
            [("ss", -40), ("ss", 125), ("ff", -40), ("ff", 125)],
        )
        self.assertAlmostEqual(resolved[0].vdd, 1.62)

    def test_sweep_values(self) -> None:
        (low, high) = list(sweep("vcm", 0.5, 1.2).resolve(_sky130()))
        self.assertEqual((low["vcm"], high["vcm"]), (0.5, 1.2))
        with self.assertRaises(KeyError):
            low["other"]

    def test_pvt_size(self) -> None:
        self.assertEqual(len(pvt), 45)

    def test_unknown_corner(self) -> None:
        with self.assertRaises(ValueError):
            corners("typical")

    def test_describe(self) -> None:
        (condition,) = (corners("ss") * sweep("vcm", 0.9)).resolve(_sky130())
        self.assertEqual(condition.describe(), "ss, 27 °C, vdd 1.8 V, vcm=0.9")


class ExpectTest(unittest.TestCase):
    def test_margins(self) -> None:
        (condition,) = nominal.resolve(_sky130())
        recording = record("test_x", condition)
        self.assertTrue(expect(1.1, "a").at_least(1.0))
        self.assertFalse(expect(1.1, "b").at_most(1.0))
        self.assertTrue(expect(1.5, "c").between(1.0, 2.0))
        self.assertTrue(expect(1.04, "d").within_relative(1.0, 0.05))
        self.assertFalse(expect_true(False, "e"))
        by_label = {m.label: m for m in recording.measurements}
        self.assertAlmostEqual(by_label["a"].margin, 0.1)
        self.assertAlmostEqual(by_label["a"].relative_margin, 0.1)
        self.assertAlmostEqual(by_label["b"].margin, -0.1)
        self.assertAlmostEqual(by_label["c"].relative_margin, 1.0)
        self.assertAlmostEqual(by_label["d"].relative_margin, 0.2)
        self.assertFalse(by_label["e"].passed)
        self.assertEqual(by_label["a"].test, "test_x")
        self.assertEqual(by_label["a"].condition.corner, "tt")


class _ExampleSpec(Spec[NoParameters]):
    @spec(corners("ss", "tt", "ff"))
    def test_threshold(self, condition: Condition) -> None:
        value = {"ss": 0.4, "tt": 0.5, "ff": 0.7}[condition.corner]
        expect(value, "threshold", "V").at_most(0.6)

    @spec(supplies(0.9, 1.1))
    def test_raises(self, condition: Condition) -> None:
        if condition.supply_scale > 1:
            raise RuntimeError("simulation failed")
        expect(1.0, "ok").at_least(0)

    def helper(self) -> None:
        """Not a test: has no @spec."""


class ParamsTypeTest(unittest.TestCase):
    def test_declared_type(self) -> None:
        self.assertIs(params_type(_ExampleSpec), NoParameters)

    def test_inherited_declaration(self) -> None:
        class Derived(_ExampleSpec):
            pass

        self.assertIs(params_type(Derived), NoParameters)


class RunnerTest(unittest.TestCase):
    def _run(self) -> tuple[runner.SpecRun, spec_report_pb2.SpecReport]:
        report = spec_report_pb2.SpecReport()
        run = runner.SpecRun(
            _ExampleSpec(_empty_block(), _sky130(), NoParameters()), report
        )
        return run, report

    def test_finds_tests(self) -> None:
        run, _ = self._run()
        self.assertEqual(run.tests(), ["test_raises", "test_threshold"])

    def test_failures_and_report(self) -> None:
        run, report = self._run()
        failures = run.run_test("test_threshold")
        self.assertEqual(len(failures), 1)
        self.assertIn(
            "[ff, 27 °C, vdd 1.8 V] threshold = 0.7 V, limit <= 0.6", failures[0]
        )
        runner.summarize(report)
        (summary,) = report.expectations
        self.assertFalse(summary.passed)
        self.assertEqual((summary.evaluations, summary.failures), (3, 1))
        self.assertEqual(summary.worst.condition.corner, "ff")

    def test_nan_is_the_worst(self) -> None:
        report = spec_report_pb2.SpecReport()
        for value in (1.0, float("nan"), 0.5):
            report.measurements.add(
                test="t",
                label="x",
                value=value,
                relative_margin=value,
                passed=value > 0,
            )
        runner.summarize(report)
        self.assertNotEqual(report.expectations[0].worst.value, 1.0)
        self.assertNotEqual(report.expectations[0].worst.value, 0.5)

    def test_errors_are_failures(self) -> None:
        run, report = self._run()
        failures = run.run_test("test_raises")
        self.assertEqual(len(failures), 1)
        self.assertIn("simulation failed", failures[0])
        self.assertEqual(len(report.errors), 1)


if __name__ == "__main__":
    unittest.main()
