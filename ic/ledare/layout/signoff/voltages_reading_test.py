"""Tests voltages_reading.py, the voltage test's verdict, on reports made
up for it: the target's opt-out, an item over its figure, listed or not,
an entry that is stale or names nothing measured, and the activities'
items, reported and not judged yet."""

from __future__ import annotations

import unittest

from ic.ledare import listing
from ic.ledare.layout.signoff import voltages_reading, voltages_report_pb2
from ic.ledare.pdk import pdk_pb2

TARGET = "//t:block"


def _report() -> voltages_report_pb2.VoltagesReport:
    """A block on sky130A whose use's supply is within its core class's
    figures, with one gate over its figure, and its gate to body
    unchecked."""
    return voltages_report_pb2.VoltagesReport(
        cell="block",
        pdk="sky130A",
        declared=["the DC state typical"],
        no_activity="biased at DC",
        kind=pdk_pb2.VoltageFigures.MODEL_VALIDITY,
        source="SkyWater's device details",
        conditions="tt, 90 °C, vdd 1.949 V",
        supply_v=1.9494,
        states=["typical"],
        supplies=[
            voltages_report_pb2.VoltageFinding(
                item="core: supply",
                device="core",
                device_class="core",
                quantity="supply",
                volts=1.9494,
                limit_v=1.95,
                ratio=0.9997,
                bound=["V_GS"],
            )
        ],
        terminals=[
            voltages_report_pb2.VoltageFinding(
                item="M1: V_GS",
                device="M1",
                quantity="V_GS",
                volts=2.1,
                limit_v=1.95,
                ratio=2.1 / 1.95,
                over=True,
                state="typical",
                condition="tt, 90 °C, vdd 1.949 V",
            ),
            voltages_report_pb2.VoltageFinding(
                item="M1: V_DS",
                device="M1",
                quantity="V_DS",
                volts=1.0,
                limit_v=1.95,
                ratio=1 / 1.95,
            ),
            voltages_report_pb2.VoltageFinding(
                item="M1: V_GB",
                device="M1",
                quantity="V_GB",
                volts=1.9,
                unchecked="SkyWater's ranges give none",
            ),
        ],
    )


def _entry(at_most: float | None, why: str = "why") -> listing.Entry:
    return listing.Entry(why, at_most)


def _switching() -> voltages_report_pb2.VoltagesReport:
    """The block of `_report`, which also switches: over its activity's
    period its gate is within its figure, its drain over it, an item that
    the DC state holds within, and an item that only the activity has."""
    report = _report()
    report.activities.append("cycling")
    for item, volts in (("M1: V_GS", 1.9), ("M1: V_DS", 2.2), ("M2: V_DS", 2.0)):
        device, _, quantity = item.partition(": ")
        report.transients.append(
            voltages_report_pb2.VoltageFinding(
                item=item,
                device=device,
                quantity=quantity,
                volts=volts,
                limit_v=1.95,
                ratio=volts / 1.95,
                over=volts > 1.95,
                state="cycling",
                condition="ss, 90 °C, vdd 1.949 V",
                time_s=0.25e-9,
            )
        )
    return report


class JudgeTest(unittest.TestCase):
    def test_an_item_over_its_figure_that_isnt_listed(self) -> None:
        (problem,) = voltages_reading.judge(_report(), TARGET, "", {})
        self.assertTrue(
            problem.startswith(
                "M1: V_GS is over its figure, which known_violations doesn't list "
                "on sky130A: M1: V_GS, 2.1 V, 1.08 of 1.95 V; typical at tt"
            ),
            problem,
        )

    def test_listed_and_accepted(self) -> None:
        report = _report()
        self.assertEqual(
            voltages_reading.judge(
                report, TARGET, "", {"M1: V_GS": _entry(1.1, "a switch")}
            ),
            [],
        )
        self.assertEqual(
            (report.terminals[0].known, report.terminals[0].at_most), ("a switch", 1.1)
        )

    def test_listed_beyond_what_it_accepts(self) -> None:
        (problem,) = voltages_reading.judge(
            _report(), TARGET, "", {"M1: V_GS": _entry(1.05)}
        )
        self.assertTrue(
            problem.startswith(
                "M1: V_GS is 1.08 of its figure, more than the 1.05 that "
                "known_violations accepts"
            ),
            problem,
        )

    def test_stale_entries(self) -> None:
        """An entry within its figure, one that no figure holds, and one that
        names nothing measured."""
        problems = voltages_reading.judge(
            _report(),
            TARGET,
            "",
            {
                "M1: V_GS": _entry(1.1),
                "M1: V_DS": _entry(1.1),
                "M1: V_GB": _entry(1.1),
                "M9: V_GS": _entry(1.1),
            },
        )
        self.assertEqual(
            problems,
            [
                "known_violations lists M1: V_DS, which is 0.513 of its figure: "
                "remove it from the list",
                "known_violations lists M1: V_GB, which no figure holds: "
                "SkyWater's ranges give none",
                "known_violations lists M9: V_GS, which the voltage check doesn't "
                "measure in block on sky130A",
            ],
        )

    def test_the_opt_out(self) -> None:
        """Required where nothing is declared, refused where something is,
        and then every entry stale."""
        (refused,) = voltages_reading.judge(_report(), TARGET, "nothing to read", {})
        self.assertIn("but its spec declares the DC state typical", refused)
        bare = voltages_report_pb2.VoltagesReport(
            cell="block",
            pdk="sky130A",
            no_operating_point="clocked",
            no_activity="idle",
            unchecked="its spec declares no DC state and no activity: clocked; idle",
        )
        (required,) = voltages_reading.judge(bare, TARGET, "", {})
        self.assertIn(
            "no_operating_point='clocked', no_activity='idle'), so the voltage "
            "check has nothing to read",
            required,
        )
        self.assertEqual(voltages_reading.judge(bare, TARGET, "a test block", {}), [])
        self.assertEqual(bare.unchecked, "a test block")
        self.assertEqual(
            voltages_reading.judge(
                bare, TARGET, "a test block", {"M1: V_GS": _entry(2)}
            ),
            [
                "known_violations lists M1: V_GS, which the check doesn't measure "
                "on sky130A: a test block"
            ],
        )
        nospec = voltages_report_pb2.VoltagesReport(cell="block", pdk="sky130A")
        (problem,) = voltages_reading.judge(nospec, TARGET, "", {})
        self.assertTrue(problem.startswith("//t:block has no spec"), problem)

    def test_an_error_fails_it(self) -> None:
        report = _report()
        report.error = "//t:block on sky130A: its requirements don't set lifetime"
        self.assertEqual(voltages_reading.judge(report, TARGET, "", {}), [report.error])

    def test_the_arguments(self) -> None:
        self.assertEqual(
            voltages_reading.known(["voltages|M1: V_GS|1.2|a switch"]),
            {"M1: V_GS": listing.Entry("a switch", 1.2)},
        )
        self.assertEqual(voltages_reading.opted_out(["voltages|no spec"]), "no spec")
        self.assertEqual(voltages_reading.opted_out([]), "")
        with self.assertRaisesRegex(ValueError, "which this test doesn't read"):
            voltages_reading.known(["electromigration|vdd: m1|1.2|why"])


class TransientsTest(unittest.TestCase):
    """The activities' items, which the test reports and doesn't judge
    until their count goes to the user (signoff.md, step 7)."""

    def test_not_judged_yet(self) -> None:
        """The DC state's item fails as before; the activity's two items
        over their figures don't, listed or not."""
        self.assertIn("step 7", voltages_reading.TRANSIENTS_UNJUDGED)
        problems = voltages_reading.judge(_switching(), TARGET, "", {})
        self.assertEqual(len(problems), 1)
        self.assertTrue(problems[0].startswith("M1: V_GS is over its figure"))

    def test_an_entry_of_what_only_an_activity_puts_over(self) -> None:
        """An entry that only the activity's period would hold, whether the
        DC state measures it within or not at all, says that the test
        doesn't judge it yet."""
        problems = voltages_reading.judge(
            _switching(),
            TARGET,
            "",
            {"M1: V_GS": _entry(1.1), "M1: V_DS": _entry(1.2), "M2: V_DS": _entry(1.1)},
        )
        self.assertEqual(
            problems,
            [
                "known_violations lists M1: V_DS, which the voltage check measures "
                "over the activities' periods of block on sky130A, and which there "
                f"is {voltages_reading.TRANSIENTS_UNJUDGED}",
                "known_violations lists M2: V_DS, which the voltage check measures "
                "over the activities' periods of block on sky130A, and which there "
                f"is {voltages_reading.TRANSIENTS_UNJUDGED}",
            ],
        )

    def test_judged_once_the_user_decides(self) -> None:
        """With the activities judged, as step 7b makes them, an item is
        held by its worst at the DC states or over the periods: the drain,
        within at DC, over in the activity, fails unlisted, and passes
        listed, every finding of a listed item marked, at DC too."""
        problems = voltages_reading.known_problems(
            _switching(), {"M1: V_GS": _entry(1.1)}, unjudged=""
        )
        self.assertEqual(
            [p.split(",")[0] for p in problems],
            ["M1: V_DS is over its figure", "M2: V_DS is over its figure"],
        )
        report = _switching()
        listed = {
            "M1: V_GS": _entry(1.1),
            "M1: V_DS": _entry(1.2),
            "M2: V_DS": _entry(1.1),
        }
        self.assertEqual(
            voltages_reading.known_problems(report, listed, unjudged=""), []
        )
        self.assertEqual(
            [(f.item, f.known) for f in report.transients if f.item == "M1: V_DS"],
            [("M1: V_DS", "why")],
        )
        self.assertEqual(
            [(f.item, f.known) for f in report.terminals if f.item == "M1: V_DS"],
            [("M1: V_DS", "why")],
        )


class SummaryTest(unittest.TestCase):
    def test_what_it_says(self) -> None:
        report = _switching()
        lines = voltages_reading.summary(report).splitlines()
        self.assertEqual(
            lines[0],
            "Voltages of block on sky130A, held to SkyWater's device details "
            "(model validity, not limits for a device's life)",
        )
        self.assertEqual(
            lines[1], "  At the use's highest supply, 1.949 V, each class:"
        )
        self.assertEqual(lines[2], "    core: supply, 1.949 V, 1 of 1.95 V (its V_GS)")
        self.assertIn("  1 item over their figures", lines)
        over = lines.index(
            "  Over the periods of the activities cycling, at tt, 90 °C, vdd "
            "1.949 V, the worst of each quantity:"
        )
        self.assertEqual(
            lines[over + 1 :],
            [
                "    M1: V_GS, 1.9 V, 0.974 of 1.95 V; cycling at ss, 90 °C, vdd "
                "1.949 V, 0.25 ns into its period",
                "    M1: V_DS, 2.2 V, 1.13 of 1.95 V; cycling at ss, 90 °C, vdd "
                "1.949 V, 0.25 ns into its period",
                f"  2 items over their figures, {voltages_reading.TRANSIENTS_UNJUDGED}",
                "    M1: V_DS, 2.2 V, 1.13 of 1.95 V; cycling at ss, 90 °C, vdd "
                "1.949 V, 0.25 ns into its period",
                "    M2: V_DS, 2 V, 1.03 of 1.95 V; cycling at ss, 90 °C, vdd "
                "1.949 V, 0.25 ns into its period",
            ],
        )
        unchecked = voltages_report_pb2.VoltagesReport(
            cell="block", pdk="sky130A", unchecked="no spec"
        )
        self.assertEqual(
            voltages_reading.summary(unchecked),
            "Voltages of block on sky130A: unchecked: no spec",
        )


if __name__ == "__main__":
    unittest.main()
