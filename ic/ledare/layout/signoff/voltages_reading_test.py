"""Tests voltages_reading.py, the voltage test's verdict, on reports made
up for it: the target's opt-out, an item over its figure, listed or not,
at a DC state or over an activity's period, an entry that is stale or
names nothing measured, and what the target would list."""

from __future__ import annotations

import unittest

from ic.ledare import listing
from ic.ledare.layout.signoff import voltages_reading, voltages_report_pb2
from ic.ledare.pdk import pdk_pb2
from ic.ledare.sim.simulator import STATIC_RELTOL, TRANSIENT_RELTOL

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
                "M1: V_GS is 1.077 of its figure, more than the 1.05 that "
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
                "known_violations lists M1: V_DS, which is 0.5128 of its figure: "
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
    """The activities' items, judged as the DC states' are: an item by its
    worst at either."""

    def test_judged(self) -> None:
        """The drain, within at DC and over in the activity, fails unlisted,
        as does an item that only the activity has."""
        problems = voltages_reading.judge(
            _switching(), TARGET, "", {"M1: V_GS": _entry(1.1)}
        )
        self.assertEqual(
            [p.split(",")[0] for p in problems],
            ["M1: V_DS is over its figure", "M2: V_DS is over its figure"],
        )

    def test_listed_by_their_worst(self) -> None:
        """Listed, they pass, every finding of a listed item marked, at DC
        too; an entry below an activity's worst fails, though the DC state
        is within it."""
        report = _switching()
        listed = {
            "M1: V_GS": _entry(1.1),
            "M1: V_DS": _entry(1.2),
            "M2: V_DS": _entry(1.1),
        }
        self.assertEqual(voltages_reading.judge(report, TARGET, "", listed), [])
        self.assertEqual(
            [f.known for f in report.transients if f.item == "M1: V_DS"], ["why"]
        )
        self.assertEqual(
            [f.known for f in report.terminals if f.item == "M1: V_DS"], ["why"]
        )
        (problem,) = voltages_reading.judge(
            _switching(), TARGET, "", {**listed, "M1: V_DS": _entry(1.1)}
        )
        self.assertTrue(
            problem.startswith(
                "M1: V_DS is 1.128 of its figure, more than the 1.1 that "
                "known_violations accepts"
            ),
            problem,
        )

    def test_the_margin_is_two_tolerances(self) -> None:
        """An entry's `at_most` stands two of its tolerances above its ratio,
        each as a fraction of its figure, bounded from what the report keeps,
        reltol × (value + 2 × supply) + 2 vntol: a gate kicked to 2.2 V at a
        1.949 V supply, against 1.95 V, is held within 0.0031 of it, so its
        entry stands at least 0.0062 above; a forward bias of 0.12 V there,
        two nodes near the supply, within 0.040 of SKY130's 0.1 V, so its
        entry stands at least 0.080 above. Rounded up to a hundredth."""
        self.assertEqual(voltages_reading.TOLERANCES, 2)
        gate = voltages_report_pb2.VoltageFinding(volts=2.2, limit_v=1.95)
        self.assertAlmostEqual(
            voltages_reading.margin(gate, 1.949, TRANSIENT_RELTOL),
            2 * (1e-3 * (2.2 + 3.898) + 2e-6) / 1.95,
        )
        forward = voltages_report_pb2.VoltageFinding(volts=0.12, limit_v=0.1)
        found = voltages_reading.margin(forward, 1.949, TRANSIENT_RELTOL)
        self.assertAlmostEqual(found, 2 * (1e-3 * (0.12 + 3.898) + 2e-6) / 0.1)
        self.assertGreater(found, 0.08)
        self.assertEqual(voltages_reading.at_most(1.2, found), 1.29)
        # At a DC state, the Op's reltol.
        self.assertAlmostEqual(
            voltages_reading.margin(gate, 1.949, STATIC_RELTOL),
            2 * (1e-6 * (2.2 + 3.898) + 2e-6) / 1.95,
        )
        for ratio, margin, expected in (
            (1.0, 0.006, 1.01),
            (1.035, 0.005, 1.04),
            (1.0499999778, 0.006, 1.06),
            (3.6317, 0.08, 3.72),
        ):
            with self.subTest(ratio=ratio):
                self.assertEqual(voltages_reading.at_most(ratio, margin), expected)

    def test_what_to_list(self) -> None:
        """Every item over its figure, in the form of a block's constant of
        excursions, under a header that names the PDK and the check, sorted
        by item, each `at_most` two of its tolerances above its ratio, a
        listed entry's tightened and its why quoted; nothing where every item
        is accepted. The DC state's item at the Op's reltol, the activity's
        at the transient's."""
        self.assertEqual(
            voltages_reading.to_list(
                _switching(), {"M1: V_GS": _entry(1.1, "a switch")}
            ),
            "For voltages on sky130A, the sky130A entries of the block's "
            "constant of excursions would be:\n"
            '    "M1: V_DS": 1.14,\n'
            '    "M1: V_GS": 1.08,  # listed: "a switch"\n'
            '    "M2: V_DS": 1.04,',
        )
        listed = {
            "M1: V_GS": _entry(1.1),
            "M1: V_DS": _entry(1.13),
            "M2: V_DS": _entry(1.03),
        }
        self.assertEqual(voltages_reading.to_list(_switching(), listed), "")

    def test_a_forward_bias_to_list(self) -> None:
        """A forward bias over an activity's period, its two nodes near the
        supply, has a margin of at least 0.08, as its tolerance is 0.04 of its
        figure, and stands 0.09 above its ratio once rounded up."""
        report = _switching()
        report.transients.append(
            voltages_report_pb2.VoltageFinding(
                item="M3: forward V_DB",
                device="M3",
                quantity="forward V_DB",
                volts=0.112,
                limit_v=0.1,
                ratio=1.12,
                over=True,
                state="cycling",
                condition="ss, 90 °C, vdd 1.949 V",
                time_s=0.5e-9,
            )
        )
        lines = voltages_reading.to_list(report, {}).splitlines()
        self.assertIn('    "M3: forward V_DB": 1.21,', lines)

    def test_an_item_worst_at_a_dc_state(self) -> None:
        """An item worst at a DC state, whose activity's period reaches
        nearly as far, stands the transient's margin above the period's
        ratio too, not the Op's above the state's alone: 1.0999 at the state
        would take 1.10, the period's 1.0995 takes 1.11."""
        report = _switching()
        for found, ratio, state in (
            (report.terminals, 1.0999, "typical"),
            (report.transients, 1.0995, "cycling"),
        ):
            found.append(
                voltages_report_pb2.VoltageFinding(
                    item="M4: V_GS",
                    device="M4",
                    quantity="V_GS",
                    volts=ratio * 1.95,
                    limit_v=1.95,
                    ratio=ratio,
                    over=True,
                    state=state,
                    condition="tt, 90 °C, vdd 1.949 V",
                )
            )
        held = voltages_reading.margin(report.terminals[-1], 1.9494, STATIC_RELTOL)
        self.assertEqual(voltages_reading.at_most(1.0999, held), 1.1)
        self.assertEqual(voltages_reading.entry_at_most(report, "M4: V_GS"), 1.11)
        self.assertIn(
            '    "M4: V_GS": 1.11,', voltages_reading.to_list(report, {}).splitlines()
        )

    def test_what_no_entry_accepts(self) -> None:
        """An item infinitely over its figure is left out, with a line that
        says so."""
        report = _switching()
        report.transients[2].ratio = float("inf")
        found = voltages_reading.to_list(report, {})
        self.assertIn(
            "    # M2: V_DS is infinitely over its figure, which no entry accepts",
            found.splitlines(),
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
                "  2 items over their figures",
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
