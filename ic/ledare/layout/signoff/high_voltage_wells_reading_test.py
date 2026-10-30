"""Tests high_voltage_wells_reading.py, the high-voltage wells' test's
verdict, on reports made up for it: the target's opt-out, a net whose wells
fall short of the rule, listed or not, and an entry that is stale or names
no net that a well is on."""

from __future__ import annotations

import unittest

from ic.ledare import listing, units_pb2
from ic.ledare.layout.signoff import (
    high_voltage_wells_reading,
    high_voltage_wells_report_pb2,
)
from ic.ledare.pdk import pdk_pb2

TARGET = "//t:block"

_Finding = high_voltage_wells_report_pb2.WellFinding


def _report() -> high_voltage_wells_report_pb2.HighVoltageWellsReport:
    """A block on sky130A with a 5 V well without the marker, and a 1.8 V
    one."""
    return high_voltage_wells_report_pb2.HighVoltageWellsReport(
        cell="block",
        pdk="sky130A",
        declared=["the DC state typical"],
        no_activity="biased at DC",
        rule=pdk_pb2.HighVoltageWellRule(
            well="nwell",
            above=units_pb2.Voltage(volts=1.8),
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
        (refused,) = high_voltage_wells_reading.judge(
            _report(), TARGET, "nothing to read", {}
        )
        self.assertIn("but its spec declares the DC state typical", refused)
        bare = high_voltage_wells_report_pb2.HighVoltageWellsReport(
            cell="block", pdk="sky130A"
        )
        (required,) = high_voltage_wells_reading.judge(bare, TARGET, "", {})
        self.assertTrue(required.startswith("//t:block has no spec"), required)
        self.assertEqual(high_voltage_wells_reading.judge(bare, TARGET, "why", {}), [])

    def test_the_arguments(self) -> None:
        self.assertEqual(
            high_voltage_wells_reading.known(["high_voltage_wells|vhigh||a test"]),
            {"vhigh": listing.Entry("a test", None)},
        )


class SummaryTest(unittest.TestCase):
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
