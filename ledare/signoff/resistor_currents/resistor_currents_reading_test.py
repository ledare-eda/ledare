"""Tests resistor_currents_reading.py, the resistor current test's verdict,
on reports made up for it: the target's opt-out, a resistor over its
figure, listed or not, and an entry that is stale or names nothing
measured."""

from __future__ import annotations

import unittest

from ledare import listing
from ledare.pdk import pdk_pb2
from ledare.signoff.resistor_currents import (
    resistor_currents_reading,
    resistor_currents_report_pb2,
)

TARGET = "//t:block"

_Finding = resistor_currents_report_pb2.ResistorCurrentFinding


def _report() -> resistor_currents_report_pb2.ResistorCurrentsReport:
    """A block on sky130A with one load over its figure and one within it,
    and a transient's peak, unchecked."""
    condition = "fs, passives ll, 90 °C, vdd 1.949 V"
    return resistor_currents_report_pb2.ResistorCurrentsReport(
        cell="block",
        pdk="sky130A",
        resistor_count=2,
        declared=["the DC state steered"],
        no_activity="biased at DC",
        kind=pdk_pb2.VoltageFigures.MODEL_VALIDITY,
        source="SkyWater's device details",
        conditions="tt, 90 °C, vdd 1.949 V",
        states=["steered"],
        resistors=[
            _Finding(
                item="R1",
                device_class="poly_high",
                width_um=0.7,
                ma=0.406,
                ma_per_um=0.58,
                limit_ma_per_um=0.5,
                ratio=1.16,
                over=True,
                state="steered",
                condition=condition,
            ),
            _Finding(
                item="X1:R2",
                device_class="poly_high",
                width_um=0.35,
                ma=0.1225,
                ma_per_um=0.35,
                limit_ma_per_um=0.5,
                ratio=0.7,
                state="steered",
                condition=condition,
            ),
        ],
    )


def _entry(at_most: float | None, why: str = "why") -> listing.Entry:
    return listing.Entry(why, at_most)


class JudgeTest(unittest.TestCase):
    def test_a_resistor_over_its_figure_that_isnt_listed(self) -> None:
        (problem,) = resistor_currents_reading.judge(_report(), TARGET, "", {})
        self.assertTrue(
            problem.startswith(
                "R1 is over its figure, which known_violations doesn't list on "
                "sky130A: R1, 580 uA/um (406 uA in 0.7 um), 1.16 of 500 uA/um; "
                "steered at fs"
            ),
            problem,
        )

    def test_listed_and_accepted(self) -> None:
        report = _report()
        self.assertEqual(
            resistor_currents_reading.judge(
                report, TARGET, "", {"R1": _entry(1.2, "steered")}
            ),
            [],
        )
        self.assertEqual(
            (report.resistors[0].known, report.resistors[0].at_most), ("steered", 1.2)
        )

    def test_listed_beyond_what_it_accepts(self) -> None:
        (problem,) = resistor_currents_reading.judge(
            _report(), TARGET, "", {"R1": _entry(1.1)}
        )
        self.assertTrue(
            problem.startswith(
                "R1 is 1.16 of its figure, more than the 1.1 that known_violations "
                "accepts"
            ),
            problem,
        )

    def test_stale_entries(self) -> None:
        problems = resistor_currents_reading.judge(
            _report(),
            TARGET,
            "",
            {"R1": _entry(1.2), "X1:R2": _entry(1.2), "R9": _entry(1.2)},
        )
        self.assertEqual(
            problems,
            [
                "known_violations lists R9, which the resistor current check "
                "doesn't measure at a DC state in block on sky130A",
                "known_violations lists X1:R2, which is 0.7 of its figure: remove "
                "it from the list",
            ],
        )

    def test_the_opt_out(self) -> None:
        """The shared verdict on the opt-out
        (signoff/pool_reading_test.py), by the
        check's key and what it reads."""
        (refused,) = resistor_currents_reading.judge(_report(), TARGET, "logic", {})
        self.assertIn(
            "unchecked names electromigration ('logic'), which the "
            "resistor_currents check follows, but its spec declares the DC "
            "state steered, at which the resistor_currents check reads its "
            "resistors' currents",
            refused,
        )

    def test_an_error_fails_it(self) -> None:
        report = _report()
        report.error = "//t:block on sky130A: its requirements don't set lifetime"
        self.assertEqual(
            resistor_currents_reading.judge(report, TARGET, "", {}), [report.error]
        )


class SurrogateTest(unittest.TestCase):
    """A str that the test's Python gives crosses to the binding as its
    code points, a lone surrogate among them, so that none raises in
    crossing: a check that is neither of the two is a KeyError of itself,
    as `NAMES[check]` raised it."""

    def test_a_check_that_is_neither(self) -> None:
        with self.assertRaises(KeyError) as raised:
            resistor_currents_reading.summary(_report(), "\ud800")
        self.assertEqual(raised.exception.args, ("\ud800",))
        report = _report()
        report.resistor_count = 0
        del report.resistors[:]
        self.assertEqual(
            resistor_currents_reading.judge(
                report, TARGET, "\ud800", {"R\udc80": listing.Entry("\ud800", None)}
            ),
            [
                "the target lists R\udc80 for resistor_currents, but block has no "
                "resistor on sky130A: remove it"
            ],
        )


class SummaryTest(unittest.TestCase):
    def test_what_it_says(self) -> None:
        report = _report()
        report.activities.append("cycling")
        report.transients_unchecked = "no figure holds them"
        report.transients.append(
            _Finding(
                item="R1",
                ma_per_um=0.9,
                state="cycling",
                condition="tt",
                unchecked="no figure holds them",
            )
        )
        lines = resistor_currents_reading.summary(report).splitlines()
        self.assertEqual(
            lines[0],
            "Resistor currents of block on sky130A, held to SkyWater's device "
            "details (model validity, not a limit for a resistor's life)",
        )
        self.assertIn("  1 resistor over their figures", lines)
        self.assertEqual(lines[-2], "    R1, 900 uA/um; cycling at tt")
        self.assertEqual(lines[-1], "    unchecked: no figure holds them")


if __name__ == "__main__":
    unittest.main()
