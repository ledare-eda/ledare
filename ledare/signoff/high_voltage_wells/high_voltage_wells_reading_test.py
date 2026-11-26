"""Tests high_voltage_wells_reading.py, the high-voltage wells' test's
verdict, on reports made up for it: the target's opt-out, a net whose wells
fall short of the rule, listed or not, and an entry that is stale or names
no net that a well is on."""

from __future__ import annotations

import unittest

from ledare import listing
from ledare.pdk import high_voltage_well_rule_pb2
from ledare.quantity.quantity import Quantity, QuantityError
from ledare.signoff.high_voltage_wells import (
    high_voltage_wells_reading,
    high_voltage_wells_report_pb2,
)

TARGET = "//t:block"

_Finding = high_voltage_wells_report_pb2.WellFinding


def _report() -> high_voltage_wells_report_pb2.HighVoltageWellsReport:
    """A block on sky130A with a 5 V well without the marker, and a 1.8 V
    one."""
    return high_voltage_wells_report_pb2.HighVoltageWellsReport(
        cell="block",
        pdk="sky130A",
        well_count=2,
        declared=["the DC state typical"],
        no_activity="biased at DC",
        rule=high_voltage_well_rule_pb2.HighVoltageWellRule(
            well="nwell",
            above=Quantity(value=1.8, unit="V"),
            marker="hvi",
            supply_scale=1.0,
        ),
        source="SkyWater's periphery rules",
        conditions="tt, 90 °C, vdd 1.8 V",
        states=["typical"],
        wells=[
            _Finding(
                item="vhigh",
                wells=1,
                volts=5.0,
                above_v=1.8,
                high=True,
                falls_short=True,
                x_um=1.5,
                y_um=2.0,
                state="typical",
                condition="tt",
            ),
            _Finding(
                item="vdd",
                wells=2,
                volts=1.8,
                above_v=1.8,
                state="typical",
                condition="tt",
            ),
        ],
    )


class JudgeTest(unittest.TestCase):
    def test_a_net_that_falls_short_unlisted(self) -> None:
        (problem,) = high_voltage_wells_reading.judge(_report(), TARGET, "", {})
        self.assertEqual(
            problem,
            "vhigh's wells are above 1.8 V without hvi over them, which "
            "known_violations doesn't list on sky130A: vhigh, 1 well (0 marked), "
            "5 V, above 1.8 V; typical at tt; unmarked at (1.5, 2) um",
        )

    def test_listed_and_stale(self) -> None:
        report = _report()
        self.assertEqual(
            high_voltage_wells_reading.judge(
                report, TARGET, "", {"vhigh": listing.Entry("a test", None)}
            ),
            [],
        )
        self.assertEqual(report.wells[0].known, "a test")
        problems = high_voltage_wells_reading.judge(
            _report(),
            TARGET,
            "",
            {
                "vhigh": listing.Entry("a test", None),
                "vdd": listing.Entry("stale", None),
                "nowhere": listing.Entry("names nothing", None),
            },
        )
        self.assertEqual(
            problems,
            [
                "known_violations lists nowhere, which no well that the check "
                "measures is on in block on sky130A",
                "known_violations lists vdd, which no longer falls short: vdd, 2 "
                "wells (0 marked), 1.8 V, within 1.8 V; typical at tt; remove it "
                "from the list",
            ],
        )

    def test_the_opt_out(self) -> None:
        """The shared verdict on the opt-out
        (signoff/pool_reading_test.py), by the
        check's key and what it reads."""
        (refused,) = high_voltage_wells_reading.judge(_report(), TARGET, "logic", {})
        self.assertIn(
            "unchecked names electromigration ('logic'), which the "
            "high_voltage_wells check follows, but its spec declares the DC "
            "state typical, at which the high_voltage_wells check reads its "
            "wells' nets",
            refused,
        )


class SurrogateTest(unittest.TestCase):
    """A str that the test's Python gives crosses to the binding as its
    code points, a lone surrogate among them, so that none raises in
    crossing and each reaches the words as the Python's did."""

    def test_an_opt_out_and_an_entry(self) -> None:
        report = _report()
        report.well_count = 0
        del report.wells[:]
        self.assertEqual(
            high_voltage_wells_reading.judge(
                report, TARGET, "\ud800", {"n\udc80": listing.Entry("\ud800", None)}
            ),
            [
                "the target lists n\udc80 for high_voltage_wells, but block has no "
                "n-well on sky130A: remove it"
            ],
        )
        (refused,) = high_voltage_wells_reading.judge(_report(), TARGET, "\ud800", {})
        self.assertIn("unchecked names electromigration ('\\ud800')", refused)


class SummaryTest(unittest.TestCase):
    def test_a_rule_s_voltage_that_doesnt_convert(self) -> None:
        """quantity.py's own refusal, with its own context: a ValueError,
        suppressed, of a unit of another dimension, and none of a quantity
        without its value."""
        report = _report()
        report.rule.above.unit = "A"
        with self.assertRaises(QuantityError) as raised:
            high_voltage_wells_reading.summary(report)
        self.assertIsInstance(raised.exception.__context__, ValueError)
        self.assertTrue(raised.exception.__suppress_context__)
        report.rule.above.ClearField("value")
        with self.assertRaises(QuantityError) as raised:
            high_voltage_wells_reading.summary(report)
        self.assertEqual(str(raised.exception), "a quantity without its value")
        self.assertIsNone(raised.exception.__context__)
        self.assertFalse(raised.exception.__suppress_context__)

    def test_what_it_says(self) -> None:
        lines = high_voltage_wells_reading.summary(_report()).splitlines()
        self.assertEqual(
            lines[0],
            "High-voltage wells of block on sky130A, held to SkyWater's periphery "
            "rules: every nwell on a net above 1.8 V covered by hvi",
        )
        self.assertIn("  1 net short", lines)
        self.assertIn(
            "  At the DC states typical, at tt, 90 °C, vdd 1.8 V, each net's highest:",
            lines,
        )

    def test_an_activitys_time_into_its_period(self) -> None:
        report = _report()
        report.activities.append("toggling")
        report.wells[1].state = "toggling"
        report.wells[1].time_s = 2.5e-9
        lines = high_voltage_wells_reading.summary(report).splitlines()
        self.assertIn(
            "  At the DC states typical and over the periods of the activities "
            "toggling, at tt, 90 °C, vdd 1.8 V, each net's highest:",
            lines,
        )
        self.assertIn(
            "    vdd, 2 wells (0 marked), 1.8 V, within 1.8 V; toggling at tt, "
            "2.5 ns into its period",
            lines,
        )
        del report.states[:]
        lines = high_voltage_wells_reading.summary(report).splitlines()
        self.assertIn(
            "  Over the periods of the activities toggling, at tt, 90 °C, vdd "
            "1.8 V, each net's highest:",
            lines,
        )


if __name__ == "__main__":
    unittest.main()
