"""Tests voltages_reading.py, the voltage test's verdict, on reports made
up for it: the target's opt-out, an item over its figure, listed or not,
at a DC state or over an activity's period, an entry that is stale or
names nothing measured, and what the target would list."""

from __future__ import annotations

import math
import random
import sys
import unittest
from collections.abc import Mapping, Sequence

from ledare import listing
from ledare.pdk import pdk_pb2
from ledare.signoff.voltages import (
    _voltages_reading,
    voltages_reading,
    voltages_report_pb2,
)
from ledare.sim import tolerances
from ledare.sim.tolerances import STATIC_RELTOL, TRANSIENT_RELTOL

TARGET = "//t:block"


def _report() -> voltages_report_pb2.VoltagesReport:
    """A block on sky130A whose use's supply is within its core class's
    figures, with one gate over its figure, and its gate to body
    unchecked."""
    return voltages_report_pb2.VoltagesReport(
        cell="block",
        pdk="sky130A",
        device_count=2,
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
                "M1: V_GS is over its figure, which no node puts there and "
                "known_violations doesn't list on sky130A: M1: V_GS, 2.1 V, 1.08 "
                "of 1.95 V; typical at tt"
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
        """The shared verdict on the opt-out
        (signoff/pool_reading_test.py), by the
        check's key and what it reads."""
        (refused,) = voltages_reading.judge(_report(), TARGET, "logic", {})
        self.assertIn(
            "unchecked names electromigration ('logic'), which the voltages "
            "check follows, but its spec declares the DC state typical, at "
            "which the voltages check reads its devices' terminals' voltages",
            refused,
        )

    def test_an_error_fails_it(self) -> None:
        report = _report()
        report.error = "//t:block on sky130A: its requirements don't set lifetime"
        self.assertEqual(voltages_reading.judge(report, TARGET, "", {}), [report.error])


def _forward(volts: float, stated: bool = True) -> voltages_report_pb2.VoltagesReport:
    """`_report`'s block on a PDK that marks a forward-biased diffusion, its
    one finding M1's drain junction's forward bias, `volts`, against Ledare's
    estimate of 0.3 V, which holds it; where `stated`, the block states the
    junction forward-biased."""
    report = _report()
    del report.terminals[:]
    report.latchup_marked = True
    over = volts > 0.3
    report.terminals.add(
        item="M1: forward V_DB",
        device="M1",
        device_class="core",
        kind="nmos",
        quantity="forward V_DB",
        volts=volts,
        state="typical",
        condition="tt",
        limit_v=0.3,
        ratio=volts / 0.3,
        over=over,
        beyond_v=volts,
        estimate="estimated_forward_bias",
    )
    report.estimated.add(
        hazard="voltages",
        figure="core: nmos",
        field="forward_bias",
        estimate="estimated_forward_bias",
        firmness="Ledare's estimate",
        held=1,
    )
    if stated:
        report.forward_biased.add(item="M1: forward V_DB", why="a pad's")
    return report


def _held(
    report: voltages_report_pb2.VoltagesReport, *taken: str
) -> voltages_reading.Held:
    """`report` as the voltage test holds it, by what the target takes of the
    estimates, `taken` (`_taken`'s), its own figures and its statements."""
    return voltages_reading.hold(report, _taken(*taken), {})


class ForwardBiasTest(unittest.TestCase):
    """A junction that the block states forward-biased is held to the
    findings as the test holds them, after the target's own figures: past
    its figure, the block's; past none, a statement for which the bench
    gives no evidence, a shortfall unless listed. On a PDK that marks such a
    diffusion, an unstated junction past its figure fails whatever
    known_violations lists, and the forward-bias estimate can't be
    declined."""

    def test_a_stated_junction_past_its_figure_is_the_block_s(self) -> None:
        report = _forward(0.4)
        held = _held(report)
        self.assertEqual(held.problems, [])
        report = held.report
        (finding,) = report.terminals
        self.assertEqual((finding.over, finding.stated), (False, "a pad's"))
        self.assertEqual(voltages_reading.judge(report, TARGET, "", {}), [])
        self.assertIn(
            "Stated forward-biased, marked and ringed", voltages_reading.summary(report)
        )

    def test_an_override_keeps_the_statement_held(self) -> None:
        """A block's own figure reholds the finding, and the statement holds
        it as reheld: 0.4 V past 0.35 V is the block's; 0.25 V, within the
        estimate, past a stricter 0.2 V is the block's too, not stale."""
        for volts, figure in ((0.4, "0.35"), (0.25, "0.2")):
            with self.subTest(volts=volts, figure=figure):
                report = _forward(volts)
                held = _held(
                    report,
                    "why=sky130A|estimated_forward_bias|a test's",
                    f"figure=sky130A|estimated_forward_bias|core: nmos|{figure}",
                )
                self.assertEqual(held.problems, [])
                report = held.report
                (finding,) = report.terminals
                self.assertEqual((finding.over, finding.stated), (False, "a pad's"))
                self.assertEqual(list(report.stale_forward_bias), [])
                self.assertEqual(voltages_reading.judge(report, TARGET, "", {}), [])

    def test_a_stale_statement_fails_unless_listed(self) -> None:
        report = _forward(0.2)
        held = _held(report)
        self.assertEqual(held.problems, [])
        report = held.report
        self.assertEqual(
            [s.item for s in report.stale_forward_bias], ["M1: forward V_DB"]
        )
        (problem,) = voltages_reading.judge(report, TARGET, "", {})
        self.assertIn(
            "M1: forward V_DB is stated forward-biased (a pad's), but no "
            "condition of the bench forward-biases it past its figure",
            problem,
        )
        self.assertIn("the evidence that the bench lacks", problem)
        self.assertEqual(
            [e.key for e in voltages_reading.entries(report)], ["M1: forward V_DB"]
        )
        known = {
            "M1: forward V_DB": _entry(None, "the pad's use, which no bench drives")
        }
        self.assertEqual(voltages_reading.judge(report, TARGET, "", known), [])
        self.assertEqual(
            report.stale_forward_bias[0].known, "the pad's use, which no bench drives"
        )
        self.assertIn(
            "for which the bench gives no evidence", voltages_reading.summary(report)
        )

    def test_an_unstated_junction_past_its_figure_needs_the_statement(self) -> None:
        """Whatever known_violations lists of it."""
        report = _forward(0.4, stated=False)
        held = _held(report)
        self.assertEqual(held.problems, [])
        report = held.report
        for known in ({}, {"M1: forward V_DB": _entry(1.5, "a test's")}):
            with self.subTest(known=sorted(known)):
                problems = voltages_reading.judge(report, TARGET, "", known)
                self.assertTrue(
                    any(
                        "M1: forward V_DB is forward-biased past its figure, which "
                        "GF180MCU's 14.3 asks a block to state (ForwardBiased)"
                        in p
                        and "no entry of the exceptions file waives" in p
                        for p in problems
                    ),
                    problems,
                )

    def test_what_to_list_names_the_statement(self) -> None:
        """What the failure suggests for a junction that no entry waives is
        its statement, not an entry: a node puts it past its figure, but no
        node's entry covers it; a listed entry of it doesn't silence the
        suggestion; and beside it, an overshoot that the same node puts there
        is suggested as an entry, as elsewhere."""
        report = _forward(0.4, stated=False)
        report.terminals[0].causes.add(node="a", beyond_v=0.4, volts=-0.4)
        report.terminals.add(
            item="M2: V_GD",
            device="M2",
            device_class="core",
            kind="pmos",
            quantity="V_GD",
            volts=2.35,
            limit_v=1.95,
            ratio=2.35 / 1.95,
            over=True,
            state="typical",
            condition="tt",
            causes=[_cause("a", 0.4, -0.4)],
        )
        self.assertEqual(voltages_reading.cover(report), {"a": ["overshoot"]})
        self.assertEqual(
            [e.key for e in voltages_reading.entries(report)],
            ["a: overshoot", "M1: forward V_DB"],
        )
        for known in ({}, {"M1: forward V_DB": _entry(1.5, "a test's")}):
            with self.subTest(known=sorted(known)):
                lines = voltages_reading.to_list(
                    report, known, _NOTHING_TAKEN
                ).splitlines()
                self.assertIn('  item { name: "a: overshoot" at_most: 1.21 }', lines)
                (statement,) = [line for line in lines if "ForwardBiased(" in line]
                self.assertTrue(
                    statement.startswith(
                        '    ForwardBiased("M1", "d", "<why>"),  # M1: forward V_DB'
                    ),
                    statement,
                )
                self.assertFalse(
                    any("NMOS forward bias" in line for line in lines), lines
                )
                self.assertFalse(
                    any('"M1: forward V_DB"' in line for line in lines), lines
                )

    def test_a_placed_block_s_statement_is_in_its_module(self) -> None:
        report = _forward(0.4, stated=False)
        report.terminals[0].item = "X1:M1: forward V_SB"
        report.terminals[0].quantity = "forward V_SB"
        (statement,) = [
            line
            for line in voltages_reading.to_list(
                report, {}, _NOTHING_TAKEN
            ).splitlines()
            if "ForwardBiased(" in line
        ]
        self.assertTrue(
            statement.startswith('    ForwardBiased("M1", "s", "<why>"),'), statement
        )
        self.assertTrue(statement.endswith(" in X1's module"), statement)

    def test_a_stale_statement_beside_an_item_to_list(self) -> None:
        """A stale statement's entry has no findings, which what to list
        leaves to the failure that explains it, beside an item that it
        lists."""
        report = _forward(0.2)
        report.terminals.add(
            item="M2: V_GS",
            device="M2",
            quantity="V_GS",
            volts=2.1,
            limit_v=1.95,
            ratio=2.1 / 1.95,
            over=True,
            state="typical",
            condition="tt",
        )
        held = _held(report)
        self.assertEqual(held.problems, [])
        report = held.report
        self.assertEqual(
            [e.key for e in voltages_reading.entries(report)],
            ["M2: V_GS", "M1: forward V_DB"],
        )
        lines = voltages_reading.to_list(report, {}, _NOTHING_TAKEN).splitlines()
        self.assertIn(
            '  item { name: "M2: V_GS" at_most: 1.08 }  # no node puts it over its figure',
            lines,
        )
        self.assertFalse(any("M1" in line for line in lines), lines)

    def test_the_forward_bias_estimate_can_t_be_declined(self) -> None:
        report = _forward(0.4, stated=False)
        problems = _held(report, "declined=estimated_forward_bias|a test's").problems
        self.assertTrue(
            any("declines estimated_forward_bias" in p for p in problems), problems
        )

    def test_elsewhere_the_figure_s_concessions_hold(self) -> None:
        """On a PDK that marks no such diffusion, a listed forward bias is
        accepted as any finding, and no statement is read."""
        report = _forward(0.4, stated=False)
        report.latchup_marked = False
        held = _held(report)
        self.assertEqual(held.problems, [])
        report = held.report
        self.assertEqual(
            voltages_reading.judge(
                report, TARGET, "", {"M1: forward V_DB": _entry(1.5, "a test's")}
            ),
            [],
        )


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

    def test_what_to_list_where_no_node_puts_it(self) -> None:
        """An item over its figure that no node puts there is printed for
        known_violations, with its `at_most`, two of its tolerances above
        its ratio, the DC state's at the Op's reltol, the activity's at the
        transient's, and the why that it lists; nothing where every item is
        accepted."""
        self.assertEqual(
            voltages_reading.to_list(
                _switching(), {"M1: V_GS": _entry(1.1, "a switch")}, _NOTHING_TAKEN
            ),
            "For voltages on sky130A, the new known_violation items for "
            "the target's exceptions file would be:\n"
            "known_violation {\n"
            '  check: "voltages"\n'
            '  pdk: "sky130A"\n'
            '  why: "<why>"\n'
            '  item { name: "M1: V_DS" at_most: 1.14 }  # no node puts it over its figure\n'
            '  item { name: "M2: V_DS" at_most: 1.04 }  # no node puts it over its figure\n'
            "}",
        )
        listed = {
            "M1: V_GS": _entry(1.1),
            "M1: V_DS": _entry(1.13),
            "M2: V_DS": _entry(1.03),
        }
        self.assertEqual(
            voltages_reading.to_list(_switching(), listed, _NOTHING_TAKEN), ""
        )

    def test_a_forward_bias_to_list(self) -> None:
        """A forward bias over an activity's period, its two nodes near the
        supply, has a margin of at least 0.08, as its tolerance is 0.04 of its
        figure, and stands 0.09 above its ratio once rounded up, as the node
        that puts it there does, whose cause it is."""
        report = _switching()
        report.transients.append(
            voltages_report_pb2.VoltageFinding(
                item="M3: forward V_DB",
                device="M3",
                kind="pmos",
                quantity="forward V_DB",
                volts=0.112,
                limit_v=0.1,
                ratio=1.12,
                over=True,
                state="cycling",
                condition="ss, 90 °C, vdd 1.949 V",
                time_s=0.5e-9,
                causes=[_cause("y", 0.112, 2.061)],
            )
        )
        lines = voltages_reading.to_list(report, {}, _NOTHING_TAKEN).splitlines()
        self.assertIn('  item { name: "y: PMOS forward bias" at_most: 1.21 }', lines)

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
            '  item { name: "M4: V_GS" at_most: 1.11 }  # no node puts it over its figure',
            voltages_reading.to_list(report, {}, _NOTHING_TAKEN).splitlines(),
        )

    def test_what_no_entry_accepts(self) -> None:
        """An item infinitely over its figure is left out, with a comment
        outside any known_violation block, so an infinite-only failure never
        prints an empty block."""
        report = _switching()
        report.transients[2].ratio = float("inf")
        found = voltages_reading.to_list(report, {}, _NOTHING_TAKEN)
        self.assertIn(
            "# M2: V_DS is infinitely over its figure, which no entry accepts",
            found.splitlines(),
        )
        # When every finite item is already accepted, only the comment prints.
        infinite_only = voltages_reading.to_list(
            report,
            {"M1: V_GS": _entry(1.1), "M1: V_DS": _entry(1.14)},
            _NOTHING_TAKEN,
        )
        self.assertEqual(
            infinite_only,
            "# M2: V_DS is infinitely over its figure, which no entry accepts",
        )
        self.assertNotIn("known_violation {", infinite_only)


class SummaryTest(unittest.TestCase):
    def test_no_published_source_is_not_presented_as_a_pdk_limit(self) -> None:
        report = _estimated()
        report.source = ""
        self.assertEqual(
            voltages_reading.summary(report).splitlines()[0],
            "Voltages of block on sky130A, no published PDK voltage figure",
        )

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
        dc = lines.index("  1 item over their figures")
        self.assertEqual(
            lines[dc + 1 : dc + 4],
            [
                "    no node beyond the supplies, 1 item:",
                "      typical at tt, 90 °C, vdd 1.949 V:",
                "        M1: V_GS, 2.1 V, 1.08 of 1.95 V",
            ],
        )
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
                "    no node beyond the supplies, 2 items:",
                "      cycling at ss, 90 °C, vdd 1.949 V, 0.25 ns into its period:",
                "        M1: V_DS, 2.2 V, 1.13 of 1.95 V",
                "        M2: V_DS, 2 V, 1.03 of 1.95 V",
            ],
        )
        unchecked = voltages_report_pb2.VoltagesReport(
            cell="block", pdk="sky130A", unchecked="no spec"
        )
        self.assertEqual(
            voltages_reading.summary(unchecked),
            "Voltages of block on sky130A: unchecked: no spec",
        )

    def test_by_node(self) -> None:
        """The items over their figures by the nodes that cover each, several
        where they are as far, each group's by where and when, each group,
        place and item worst first, with each covering node's voltage and
        what the target lists of it, which node where several cover it, a why
        that a group's items share once; those that no node puts there
        last."""
        report = _kicked()
        self.assertEqual(voltages_reading.judge(report, TARGET, "", _NODES), [])
        lines = voltages_reading.summary(report).splitlines()
        over = lines.index("  5 items over their figures, from 3 nodes")
        self.assertEqual(
            lines[over + 1 :],
            [
                "    y, 2 items:",
                "      cycling at ss, 90 °C, vdd 1.949 V, 0.5 ns into its period:",
                "        M3: forward V_DB, 0.15 V, 1.5 of 0.1 V, y at 2.149 V; known, "
                "at most 1.6: a forward bias",
                "      cycling at ss, 90 °C, vdd 1.949 V, 0.25 ns into its period:",
                "        M1: V_GS, 2.2 V, 1.13 of 1.95 V, y at 2.199 V; known, at "
                "most 1.14: a kick",
                "    x or y, 1 item:",
                "      cycling at ff, 90 °C, vdd 1.949 V, 1 ns into its period:",
                "        M1: V_GD, 2.1 V, 1.08 of 1.95 V, x at 2.099 V, y at 2.099 V; "
                "known, at most 1.08 by x: overshoot: an output",
                "    z, 1 item:",
                "      cycling at ss, 90 °C, vdd 1.949 V, 0.25 ns into its period:",
                "        M2: V_DS, 2 V, 1.03 of 1.95 V, z at -0.3 V; known, at most "
                "1.03: a tail",
                "    no node beyond the supplies, 1 item:",
                "      cycling at ss, 90 °C, vdd 1.949 V, 0.25 ns into its period:",
                "        M5: V_DS, 2.05 V, 1.05 of 1.95 V; known, at most 1.06: why",
            ],
        )

    def test_a_rows_own_voltage(self) -> None:
        """Each row gives a covering node's voltage in its own finding where
        the node is among its causes, at a DC state as over a period, and
        else the node's where it covers the item: M6's DC state and period
        each put q at their own voltage; M7's DC state has no cause, and
        gives r's from its period."""
        report = _kicked()
        report.states.append("typical")
        for item, volts, node, node_v, period in (
            ("M6: V_GS", 2.0, "q", 2.0, False),
            ("M6: V_GS", 2.0 - 1e-6, "q", 2.05, True),
            ("M7: V_GS", 2.1, "", 0.0, False),
            ("M7: V_GS", 2.1 - 1e-6, "r", 2.12, True),
        ):
            device, _, quantity = item.partition(": ")
            finding = voltages_report_pb2.VoltageFinding(
                item=item,
                device=device,
                quantity=quantity,
                volts=volts,
                limit_v=1.95,
                ratio=volts / 1.95,
                over=True,
                state="cycling" if period else "typical",
                condition="ss, 90 °C, vdd 1.949 V",
                causes=[_cause(node, node_v - 1.9494, node_v)] if node else [],
            )
            if period:
                finding.time_s = 0.5e-9
                report.transients.append(finding)
            else:
                report.terminals.append(finding)
        lines = voltages_reading.summary(report).splitlines()
        for line in (
            "        M6: V_GS, 2 V, 1.03 of 1.95 V, q at 2 V",
            "        M6: V_GS, 2 V, 1.03 of 1.95 V, q at 2.05 V",
            "        M7: V_GS, 2.1 V, 1.08 of 1.95 V, r at 2.12 V",
        ):
            self.assertIn(line, lines)


def _cause(
    node: str, beyond_v: float, volts: float
) -> voltages_report_pb2.VoltageCause:
    return voltages_report_pb2.VoltageCause(node=node, beyond_v=beyond_v, volts=volts)


def _kicked() -> voltages_report_pb2.VoltagesReport:
    """A block on sky130A that switches alone, whose activity's period puts
    five items over their figures: the gate to the source by `y` kicked
    above vdd; the gate to the drain by `x` and `y`, as far within their
    tolerances, as mirror images are; the drain to the source by `z` below
    ground, `x` a little beyond vdd too, beyond its tolerance short of
    `z`'s; a PMOS's forward bias by `y`; and one that no node puts
    there."""
    report = voltages_report_pb2.VoltagesReport(
        cell="block",
        pdk="sky130A",
        device_count=2,
        declared=["the activity cycling"],
        no_operating_point="clocked",
        kind=pdk_pb2.VoltageFigures.MODEL_VALIDITY,
        source="SkyWater's device details",
        conditions="ss and ff, 90 °C, vdd 1.949 V",
        supply_v=1.9494,
        activities=["cycling"],
    )
    for item, volts, limit, condition, time_s, causes in (
        ("M1: V_GS", 2.2, 1.95, "ss", 0.25e-9, [_cause("y", 0.25, 2.199)]),
        (
            "M1: V_GD",
            2.1,
            1.95,
            "ff",
            1e-9,
            [_cause("x", 0.15, 2.099), _cause("y", 0.151, 2.099)],
        ),
        (
            "M2: V_DS",
            2.0,
            1.95,
            "ss",
            0.25e-9,
            [_cause("x", 0.05, 1.999), _cause("z", 0.3, -0.3)],
        ),
        ("M3: forward V_DB", 0.15, 0.1, "ss", 0.5e-9, [_cause("y", 0.2, 2.149)]),
        ("M4: V_GS", 1.0, 1.95, "ss", 0.25e-9, []),
        ("M5: V_DS", 2.05, 1.95, "ss", 0.25e-9, []),
    ):
        device, _, quantity = item.partition(": ")
        report.transients.append(
            voltages_report_pb2.VoltageFinding(
                item=item,
                device=device,
                kind="pmos" if device == "M3" else "nmos",
                quantity=quantity,
                volts=volts,
                limit_v=limit,
                ratio=volts / limit,
                over=volts > limit,
                state="cycling",
                condition=f"{condition}, 90 °C, vdd 1.949 V",
                time_s=time_s,
                causes=causes,
            )
        )
    return report


# What `_kicked`'s block lists: a node and a cause for each item that one
# puts over its figure, and the item that none does.
_NODES = {
    "x: overshoot": _entry(1.08, "an output"),
    "y: PMOS forward bias": _entry(1.6, "a forward bias"),
    "y: overshoot": _entry(1.14, "a kick"),
    "z: overshoot": _entry(1.03, "a tail"),
    "M5: V_DS": _entry(1.06),
}


class NodesTest(unittest.TestCase):
    """What the target lists by the node that puts an item over its figure,
    strict both ways."""

    def test_the_nodes_that_cover_an_item(self) -> None:
        """Of an item's causes, each as far beyond its rail as the furthest,
        within both's tolerances, each by name; none where it has none; and
        what puts each there, by its quantity; and what an entry names."""
        report = _kicked()
        covers = voltages_reading.coverage(report)
        self.assertEqual(
            {item: [c.node for c in found] for item, found in covers.items()},
            {
                "M1: V_GS": ["y"],
                "M1: V_GD": ["x", "y"],
                "M2: V_DS": ["z"],
                "M3: forward V_DB": ["y"],
                "M4: V_GS": [],
                "M5: V_DS": [],
            },
        )
        self.assertEqual(
            [voltages_reading.cause(f) for f in report.transients],
            ["overshoot"] * 3 + ["PMOS forward bias"] + ["overshoot"] * 2,
        )
        self.assertEqual(
            voltages_reading.node_entry("X1:mid: PMOS forward bias"),
            ("X1:mid", "PMOS forward bias"),
        )
        self.assertEqual(
            voltages_reading.node_entry("X1:mid: NMOS forward bias"),
            ("X1:mid", "NMOS forward bias"),
        )
        self.assertIsNone(voltages_reading.node_entry("X1:M3: V_GS"))
        self.assertIsNone(voltages_reading.node_entry("X1:mid: forward bias"))

    def test_a_finding_as_bad_as_the_worst_covers_it_too(self) -> None:
        """An item's worst at a DC state that no node puts there, and over a
        period a value as bad, within both's tolerances, that a node does:
        the node covers it, whichever the solver puts the further, so that
        its listing doesn't move with the noise; a period far below the
        worst covers nothing."""
        report = _kicked()
        report.states.append("typical")

        def held(volts: float) -> voltages_report_pb2.VoltageFinding:
            return voltages_report_pb2.VoltageFinding(
                item="M6: V_GS",
                device="M6",
                quantity="V_GS",
                volts=volts,
                limit_v=1.95,
                ratio=volts / 1.95,
                over=True,
                state="typical",
                condition="ss, 90 °C, vdd 1.949 V",
            )

        def kicked(volts: float) -> voltages_report_pb2.VoltageFinding:
            return voltages_report_pb2.VoltageFinding(
                item="M6: V_GS",
                device="M6",
                quantity="V_GS",
                volts=volts,
                limit_v=1.95,
                ratio=volts / 1.95,
                over=True,
                state="cycling",
                condition="ss, 90 °C, vdd 1.949 V",
                time_s=0.5e-9,
                causes=[_cause("q", volts - 1.949, volts)],
            )

        report.terminals.append(held(2.0))
        report.transients.append(kicked(2.0 - 1e-6))
        self.assertEqual(
            [c.node for c in voltages_reading.coverage(report)["M6: V_GS"]], ["q"]
        )
        listed = {**_NODES, "q: overshoot": _entry(1.03, "a kick")}
        self.assertEqual(voltages_reading.judge(report, TARGET, "", listed), [])
        far = _kicked()
        far.states.append("typical")
        far.terminals.append(held(2.0))
        far.transients.append(kicked(1.96))
        self.assertEqual(voltages_reading.coverage(far)["M6: V_GS"], [])

    def test_any_node_that_covers_it_accepts_it(self) -> None:
        """Each item accepted by the first by name of the entries for its
        cause of the nodes that cover it that accept its ratio, marked with
        it: either of two mirror images, alone."""
        report = _kicked()
        self.assertEqual(voltages_reading.judge(report, TARGET, "", _NODES), [])
        by = {f.item: f.known_by for f in report.transients}
        self.assertEqual(
            by,
            {
                "M1: V_GS": "y: overshoot",
                "M1: V_GD": "x: overshoot",
                "M2: V_DS": "z: overshoot",
                "M3: forward V_DB": "y: PMOS forward bias",
                "M4: V_GS": "",
                "M5: V_DS": "M5: V_DS",
            },
        )
        without_x = {k: v for k, v in _NODES.items() if k != "x: overshoot"}
        self.assertEqual(voltages_reading.judge(_kicked(), TARGET, "", without_x), [])

    def test_strict_both_ways(self) -> None:
        """Each cause of a node with its own bound: an item that no entry of
        a node that covers it for its cause accepts, by the cause that puts
        it there, fails, as an entry for a cause that its node puts nothing
        there by, and an item listed where a node puts it there."""
        listed = {
            "y: overshoot": _entry(1.13),
            "y: PMOS forward bias": _entry(1.2),
            "z: PMOS forward bias": _entry(1.1),
            "M1: V_GS": _entry(1.2),
            "M5: V_DS": _entry(1.06),
        }
        self.assertEqual(
            [
                p.split(": M")[0]
                for p in voltages_reading.judge(_kicked(), TARGET, "", listed)
            ],
            [
                "known_violations lists M1: V_GS, which y puts over its figure: "
                "list the node and its cause, y: overshoot, not the item",
                "known_violations lists z: PMOS forward bias, but z puts no item "
                "over its figure by PMOS forward bias in block on sky130A: remove "
                "it from the list",
                "M2: V_DS is over its figure, which z puts there by overshoot, "
                "which known_violations doesn't list on sky130A",
                "M3: forward V_DB is 1.5 of its figure, more than the 1.2 that "
                "known_violations accepts of y: PMOS forward bias",
            ],
        )

    def test_a_forward_bias_by_its_polarity(self) -> None:
        """A node's forward-bias entry accepts the junctions of the polarity
        that it names, and no other's: `y`, kicked above vdd, forward-biases
        a PMOS's drain past 0.1 V, and below ground an NMOS's source past
        0.3 V, 1.17 of it, within the 1.6 of `y: PMOS forward bias`, which
        refuses it, and an entry of its own accepts it; an NMOS's entry
        where no NMOS's junction is over its figure is stale; and what the
        failure suggests gives each polarity its own items and bound."""
        report = _kicked()
        report.transients.append(
            voltages_report_pb2.VoltageFinding(
                item="M6: forward V_SB",
                device="M6",
                kind="nmos",
                quantity="forward V_SB",
                volts=0.35,
                limit_v=0.3,
                ratio=0.35 / 0.3,
                over=True,
                state="cycling",
                condition="ff, 90 °C, vdd 1.949 V",
                time_s=1.5e-9,
                causes=[_cause("y", 0.35, -0.35)],
            )
        )
        self.assertEqual(
            [voltages_reading.cause(f) for f in report.transients[-4:]],
            ["PMOS forward bias", "overshoot", "overshoot", "NMOS forward bias"],
        )
        (refused,) = voltages_reading.judge(report, TARGET, "", _NODES)
        self.assertTrue(
            refused.startswith(
                "M6: forward V_SB is over its figure, which y puts there by NMOS "
                "forward bias, which known_violations doesn't list on sky130A: "
                "M6: forward V_SB, 0.35 V, 1.17 of 0.3 V"
            ),
            refused,
        )
        by = {f.item: f.known_by for f in report.transients}
        self.assertEqual(by["M3: forward V_DB"], "y: PMOS forward bias")
        self.assertEqual(by["M6: forward V_SB"], "")
        self.assertEqual(
            voltages_reading.cover(report),
            {
                "y": ["NMOS forward bias", "PMOS forward bias", "overshoot"],
                "z": ["overshoot"],
            },
        )
        self.assertEqual(
            {
                entry.key: [f.item for f in entry.findings]
                for entry in voltages_reading.entries(report)
                if entry.node == "y"
            },
            {
                "y: NMOS forward bias": ["M6: forward V_SB"],
                "y: PMOS forward bias": ["M3: forward V_DB"],
                "y: overshoot": ["M1: V_GS", "M1: V_GD"],
            },
        )
        lines = voltages_reading.to_list(report, {}, _NOTHING_TAKEN).splitlines()
        self.assertIn('  item { name: "y: NMOS forward bias" at_most: 1.2 }', lines)
        self.assertIn('  item { name: "y: PMOS forward bias" at_most: 1.59 }', lines)
        self.assertIn('  item { name: "y: overshoot" at_most: 1.14 }', lines)
        own = {**_NODES, "y: NMOS forward bias": _entry(1.25, "an NMOS's")}
        self.assertEqual(voltages_reading.judge(report, TARGET, "", own), [])
        by = {f.item: f.known_by for f in report.transients}
        self.assertEqual(by["M3: forward V_DB"], "y: PMOS forward bias")
        self.assertEqual(by["M6: forward V_SB"], "y: NMOS forward bias")
        nmos_only = {k: v for k, v in own.items() if k != "y: PMOS forward bias"}
        self.assertEqual(
            [
                p.split(": M3")[0]
                for p in voltages_reading.judge(report, TARGET, "", nmos_only)
            ],
            [
                "M3: forward V_DB is over its figure, which y puts there by PMOS "
                "forward bias, which known_violations doesn't list on sky130A"
            ],
        )
        self.assertEqual(
            voltages_reading.judge(_kicked(), TARGET, "", own),
            [
                "known_violations lists y: NMOS forward bias, but y puts no item "
                "over its figure by NMOS forward bias in block on sky130A: remove "
                "it from the list"
            ],
        )

    def test_entries_share_the_node_cover_and_individual_items(self) -> None:
        report = _kicked()
        found = voltages_reading.entries(report)
        self.assertEqual(
            [entry.key for entry in found],
            ["y: PMOS forward bias", "y: overshoot", "z: overshoot", "M5: V_DS"],
        )
        self.assertEqual(
            [[finding.item for finding in entry.findings] for entry in found],
            [
                ["M3: forward V_DB"],
                ["M1: V_GS", "M1: V_GD"],
                ["M2: V_DS"],
                ["M5: V_DS"],
            ],
        )
        self.assertEqual((found[0].node, found[0].cause), ("y", "PMOS forward bias"))
        self.assertEqual((found[-1].node, found[-1].cause), ("", ""))

    def test_an_infinite_ratio_is_counted_individually_but_not_listed(self) -> None:
        report = _kicked()
        finding = next(f for f in report.transients if f.item == "M3: forward V_DB")
        finding.ratio = float("inf")
        found = voltages_reading.entries(report)
        self.assertNotIn("y: PMOS forward bias", [entry.key for entry in found])
        individual = next(entry for entry in found if entry.key == finding.item)
        self.assertFalse(individual.node)
        self.assertIn(
            "M3: forward V_DB is infinitely over its figure, which no entry accepts",
            voltages_reading.to_list(report, {}, _NOTHING_TAKEN),
        )

    def test_what_to_list(self) -> None:
        """A small cover for each cause apart, the node that covers the most
        of its items first, then by name, each node with an `at_most` for
        each cause, the largest of the items of that cause that it covers,
        sorted by node, a listed entry's why quoted; then each item that no
        node puts there."""
        report = _kicked()
        self.assertEqual(
            voltages_reading.cover(report),
            {"y": ["PMOS forward bias", "overshoot"], "z": ["overshoot"]},
        )
        at_most = {
            item: voltages_reading.entry_at_most(report, item)
            for item in ("M1: V_GS", "M1: V_GD", "M3: forward V_DB", "M2: V_DS")
        }
        past = max(at_most["M1: V_GS"], at_most["M1: V_GD"])
        self.assertEqual(
            voltages_reading.to_list(
                report,
                {"z: overshoot": _entry(1.02, "a tail")},
                _NOTHING_TAKEN,
                target="stage_fast",
            ),
            "For voltages on sky130A, the new known_violation items for "
            "the target's exceptions file would be:\n"
            "known_violation {\n"
            '  check: "voltages"\n'
            '  pdk: "sky130A"\n'
            '  target: "stage_fast"\n'
            '  why: "<why>"\n'
            f'  item {{ name: "y: PMOS forward bias" at_most: {at_most["M3: forward V_DB"]:g} }}\n'
            f'  item {{ name: "y: overshoot" at_most: {past:g} }}\n'
            f'  item {{ name: "M5: V_DS" at_most: {voltages_reading.entry_at_most(report, "M5: V_DS"):g} }}'
            "  # no node puts it over its figure\n"
            "}\n"
            "To update existing items for voltages on sky130A:\n"
            f'  item {{ name: "z: overshoot" at_most: {at_most["M2: V_DS"]:g} }}  # listed: "a tail"',
        )
        self.assertEqual(
            voltages_reading.to_list(_kicked(), _NODES, _NOTHING_TAKEN), ""
        )

    def test_to_list_skips_findings_already_accepted_by_another_node(self) -> None:
        """If `b: overshoot` already accepts `M1: V_GS`, an unrelated failure
        must not cause `to_list` to suggest `a: overshoot` for `M1: V_GS`, and
        if `b: overshoot`'s bound is too low, it suggests updating `b: overshoot`
        rather than adding `a: overshoot`."""
        report = _switching()
        for finding in [*report.terminals, *report.transients]:
            if finding.item == "M1: V_GS":
                finding.causes.extend([_cause("a", 0.1, 2.05), _cause("b", 0.1, 2.05)])
        # `b: overshoot` already accepts M1: V_GS; M1: V_DS and M2: V_DS still fail.
        listed_ok = voltages_reading.to_list(
            report,
            {"b: overshoot": _entry(1.5, "already covers M1")},
            _NOTHING_TAKEN,
        )
        self.assertNotIn("a: overshoot", listed_ok)
        self.assertNotIn("b: overshoot", listed_ok)
        self.assertIn('item { name: "M1: V_DS"', listed_ok)
        # `b: overshoot` covers M1: V_GS, but its bound is too low -> update b,
        # never add a duplicate `a: overshoot`.
        listed_low = voltages_reading.to_list(
            report,
            {
                "b: overshoot": _entry(1.01, "too low"),
                "M1: V_DS": _entry(1.5),
                "M2: V_DS": _entry(1.5),
            },
            _NOTHING_TAKEN,
        )
        self.assertNotIn("a: overshoot", listed_low)
        self.assertNotIn("known_violation {", listed_low)
        self.assertIn("To update existing items for voltages on sky130A:", listed_low)
        self.assertIn(
            '  item { name: "b: overshoot" at_most: 1.08 }  # listed: "too low"',
            listed_low,
        )
        # If a finding is now attributable to a node while an old individual
        # item key is still in `known`, `judge` rejects the individual key and
        # requires a node-and-cause entry, so `to_list` must suggest a new node
        # entry rather than updating the invalid individual key.
        listed_stale_individual = voltages_reading.to_list(
            report,
            {
                "M1: V_GS": _entry(1.01, "old individual"),
                "M1: V_DS": _entry(1.5),
                "M2: V_DS": _entry(1.5),
            },
            _NOTHING_TAKEN,
        )
        self.assertIn(
            '  item { name: "a: overshoot" at_most: 1.08 }', listed_stale_individual
        )
        self.assertNotIn("To update existing items", listed_stale_individual)
        self.assertEqual(
            voltages_reading.judge(
                report,
                TARGET,
                "",
                {
                    "a: overshoot": _entry(1.08, "node cover"),
                    "M1: V_DS": _entry(1.5),
                    "M2: V_DS": _entry(1.5),
                },
            ),
            [],
        )


def _estimated() -> voltages_report_pb2.VoltagesReport:
    """The block's report with its gate to body held by one of Ledare's
    estimates, 1.95 V, which holds the core NMOS's |V_GB|, within it."""
    report = _report()
    (gate_body,) = [f for f in report.terminals if f.quantity == "V_GB"]
    gate_body.ClearField("unchecked")
    gate_body.device_class, gate_body.kind = "core", "nmos"
    gate_body.limit_v, gate_body.ratio = 1.95, 1.9 / 1.95
    gate_body.beyond_v = 1.898
    gate_body.estimate = "estimated_gate_body_voltage"
    report.estimated.add(
        hazard="voltages",
        figure="core: nmos",
        field="gate_body",
        estimate="estimated_gate_body_voltage",
        firmness="Ledare's rough estimate",
        held=1,
    )
    report.estimated.add(
        hazard="voltages",
        figure="core: pmos",
        field="gate_body",
        estimate="estimated_gate_body_voltage",
        firmness="Ledare's rough estimate",
        held=0,
    )
    return report


def _taken(*arguments: str) -> listing.Taken:
    declined = [a.partition("=")[2] for a in arguments if a.startswith("declined=")]
    overridden = [a.partition("=")[2] for a in arguments if a.startswith("why=")]
    figures = [a.partition("=")[2] for a in arguments if a.startswith("figure=")]
    return listing.taken(declined, overridden, figures, "sky130A")


class AsTakenTest(unittest.TestCase):
    """What a target takes of Ledare's estimates that held its devices."""

    def test_an_invalid_override_retains_its_estimate_figure_and_quantity(self) -> None:
        issues = _held(
            _estimated(),
            "why=sky130A|estimated_gate_body_voltage|the same figure",
            "figure=sky130A|estimated_gate_body_voltage|core: nmos|1.95",
        ).issues
        self.assertTrue(issues)
        self.assertEqual(
            {(i.estimate, i.figure, i.quantity) for i in issues},
            {("estimated_gate_body_voltage", "core: nmos", "V_GB")},
        )

    def _gate_body(
        self, report: voltages_report_pb2.VoltagesReport
    ) -> voltages_report_pb2.VoltageFinding:
        return next(f for f in report.terminals if f.quantity == "V_GB")

    def test_a_decline_leaves_its_items_unchecked_in_its_words(self) -> None:
        held = _held(_estimated(), "declined=estimated_gate_body_voltage|a test's")
        self.assertEqual(held.problems, [])
        found = self._gate_body(held.report)
        self.assertEqual(
            found.unchecked,
            "Ledare's rough estimate declined, as its BUILD.bazel lists: a test's",
        )
        self.assertEqual((found.limit_v, found.over), (0.0, False))

    def test_an_override_holds_an_item_to_the_blocks_figure(self) -> None:
        """By the value beyond its tolerance, as the action held it."""
        held = _held(
            _estimated(),
            "why=sky130A|estimated_gate_body_voltage|a test's",
            "figure=sky130A|estimated_gate_body_voltage|core: nmos|1.8",
        )
        self.assertEqual(held.problems, [])
        found = self._gate_body(held.report)
        self.assertEqual(found.limit_v, 1.8)
        self.assertTrue(found.over)
        held = _held(
            _estimated(),
            "why=sky130A|estimated_gate_body_voltage|a test's",
            "figure=sky130A|estimated_gate_body_voltage|core: nmos|1.899",
        )
        self.assertFalse(self._gate_body(held.report).over)

    def test_what_nothing_rests_on_is_refused(self) -> None:
        """An override of a figure that held no item, of the estimate's own
        figure, and a decline of an estimate that the check didn't hold."""
        problems = _held(
            _estimated(),
            "why=sky130A|estimated_gate_body_voltage|a test's",
            "figure=sky130A|estimated_gate_body_voltage|core: pmos|2.0",
        ).problems
        self.assertEqual(len(problems), 1)
        self.assertIn("'core: pmos'", problems[0])
        self.assertIn("which held no item", problems[0])
        problems = _held(
            _estimated(),
            "why=sky130A|estimated_gate_body_voltage|a test's",
            "figure=sky130A|estimated_gate_body_voltage|core: nmos|1.95",
        ).problems
        self.assertEqual(len(problems), 1)
        self.assertIn("own figure", problems[0])
        problems = _held(
            _report(), "declined=estimated_gate_body_voltage|a test's"
        ).problems
        self.assertEqual(len(problems), 1)
        self.assertIn("which the voltages check didn't hold", problems[0])


def _owned() -> voltages_report_pb2.VoltagesReport:
    """A block on sky130A that switches alone, whose activity's period puts
    five items of its core devices over their figures, each with its value
    beyond its tolerance and its time past its figure: a gate kicked 0.15 V
    past 1.95 V for 3 % of a period, by `y`; a gate to its drain 0.25 V past
    it for 2 %, by `x`; a drain past it by 0.05 V for 8 %, by `z`; and a
    PMOS's junction's forward bias, by `y`, and an NMOS's, by `w`."""
    report = voltages_report_pb2.VoltagesReport(
        cell="block",
        pdk="sky130A",
        device_count=2,
        declared=["the activity cycling"],
        no_operating_point="clocked",
        kind=pdk_pb2.VoltageFigures.MODEL_VALIDITY,
        source="SkyWater's device details",
        conditions="ss, 90 °C, vdd 1.949 V",
        supply_v=1.9494,
        activities=["cycling"],
    )
    for item, volts, limit, fraction, node in (
        ("M1: V_GS", 2.1, 1.95, 0.03, "y"),
        ("M1: V_GD", 2.2, 1.95, 0.02, "x"),
        ("M2: V_DS", 2.0, 1.95, 0.08, "z"),
        ("M3: forward V_DB", 0.15, 0.1, 0.04, "y"),
        ("M4: forward V_SB", 0.35, 0.3, 0.04, "w"),
    ):
        device, _, quantity = item.partition(": ")
        report.transients.append(
            voltages_report_pb2.VoltageFinding(
                item=item,
                device=device,
                device_class="core",
                kind="pmos" if device == "M3" else "nmos",
                quantity=quantity,
                volts=volts,
                beyond_v=volts - 0.004,
                limit_v=limit,
                ratio=volts / limit,
                over=True,
                state="cycling",
                condition="ss, 90 °C, vdd 1.949 V",
                time_s=0.25e-9,
                causes=[_cause(node, volts - 1.9494, volts)],
                past=voltages_report_pb2.TimePast(
                    fraction=fraction,
                    seconds=fraction * 2e-9,
                    state="cycling",
                    condition="ss, 90 °C, vdd 1.949 V",
                ),
            )
        )
    return report


# What a target that declines and overrides none of Ledare's estimates
# takes of them.
_NOTHING_TAKEN = listing.Taken({}, {}, {})


def _figure(peak: float = 1.1, duty: float = 0.05) -> listing.TransientFigure:
    return listing.TransientFigure(peak, duty, "the models a little past them")


def _owned_held(
    figures: dict[str, listing.TransientFigure],
) -> voltages_reading.Held:
    """`_owned`'s report held to the block's own `figures` for its classes'
    transients, as its target takes none of Ledare's estimates."""
    return voltages_reading.hold(_owned(), _NOTHING_TAKEN, figures)


def _overridden() -> tuple[voltages_report_pb2.VoltagesReport, listing.Taken]:
    """`_owned`'s report with a gate to body over its figure, its last
    finding, which one of Ledare's estimates holds, and what its target
    takes of the estimate: a figure of its own, 2 V, in place of its 1.95 V,
    which the gate to body is still over."""
    report = _owned()
    gate_body = report.transients.add()
    gate_body.CopyFrom(report.transients[0])
    gate_body.item, gate_body.quantity = "M1: V_GB", "V_GB"
    gate_body.estimate = "estimated_gate_body_voltage"
    # Further past its figure, and for longer, than any other item, so
    # that a suggestion that held it would say so.
    gate_body.volts, gate_body.beyond_v = 2.4, 2.396
    gate_body.ratio = 2.4 / 1.95
    gate_body.past.fraction = 0.5
    report.estimated.add(
        hazard="voltages",
        figure="core: nmos",
        field="gate_body",
        estimate="estimated_gate_body_voltage",
        firmness="Ledare's rough estimate",
        held=1,
    )
    taken = listing.Taken(
        {},
        {"estimated_gate_body_voltage": "a test's"},
        {"estimated_gate_body_voltage": {"core: nmos": 2.0}},
    )
    return report, taken


class OwnFiguresTest(unittest.TestCase):
    """The target's own figures for its classes' transients, in place of
    those that hold them at DC, a peak and a time past them in a period."""

    def test_an_item_within_it_needs_no_entry(self) -> None:
        """An item within its class's figure by its value beyond its
        tolerance and by its time past its DC figure isn't over, needs no
        entry, and makes a node's entry that covered it stale; one beyond its
        peak, or past its DC figure for longer than its duty, stays over, and
        is listed as at DC; a junction's forward bias, of either polarity, is
        no quantity that it holds."""
        held = _owned_held({"core": _figure()})
        self.assertEqual(held.figure_problems, ())
        report = held.report
        found = {f.item: f for f in report.transients}
        self.assertFalse(found["M1: V_GS"].over)
        self.assertTrue(found["M1: V_GS"].transient_figure.met)
        self.assertEqual(found["M1: V_GS"].transient_figure.peak, 1.1)
        for beyond in ("M1: V_GD", "M2: V_DS"):
            with self.subTest(beyond=beyond):
                self.assertTrue(found[beyond].over)
                self.assertFalse(found[beyond].transient_figure.met)
        for forward in ("M3: forward V_DB", "M4: forward V_SB"):
            with self.subTest(forward=forward):
                self.assertTrue(found[forward].over)
                self.assertFalse(found[forward].HasField("transient_figure"))
        listed = {
            "x: overshoot": _entry(1.14, "an output"),
            "z: overshoot": _entry(1.03, "a tail"),
            "y: PMOS forward bias": _entry(1.6, "a forward bias"),
            "w: NMOS forward bias": _entry(1.25, "an NMOS's forward bias"),
        }
        self.assertEqual(voltages_reading.judge(report, TARGET, "", listed), [])
        (stale,) = voltages_reading.judge(
            report, TARGET, "", {**listed, "y: overshoot": _entry(1.08, "a kick")}
        )
        self.assertIn("y puts no item over its figure by overshoot", stale)

    def test_its_peak_is_held_within_the_tolerance(self) -> None:
        """A value beyond its tolerance at its peak times its DC figure
        meets it, as a value meets a figure."""
        for peak, met in ((2.0965 / 1.95, True), (2.0955 / 1.95, False)):
            report = _owned_held({"core": _figure(peak=peak)}).report
            with self.subTest(peak=peak):
                self.assertEqual(report.transients[0].transient_figure.met, met)

    def test_a_figure_that_holds_nothing_is_refused(self) -> None:
        (none,) = _owned_held(
            {"core": _figure(), "thick_oxide": _figure()}
        ).figure_problems
        self.assertEqual(
            none,
            "the target gives its own figure for thick_oxide's transients on "
            "sky130A, but no item of the class is over its DC figure over the "
            "activities' periods: remove it",
        )
        (unmet,) = _owned_held({"core": _figure(peak=1.01, duty=0.01)}).figure_problems
        self.assertEqual(
            unmet,
            "the target gives its own figure for core's transients on sky130A, "
            "which none of the 3 items that it holds meets: raise it, with why, "
            "or remove it and list them",
        )
        errored = _owned()
        errored.error = "no lifetime"
        self.assertEqual(
            voltages_reading.hold(
                errored, _NOTHING_TAKEN, {"thick_oxide": _figure()}
            ).figure_problems,
            (),
        )

    def test_what_it_says(self) -> None:
        report = _owned_held({"core": _figure()}).report
        within = voltages_reading.describe(report.transients[0])
        self.assertIn(
            "past it for 3 % of a period, 60 ps, cycling at ss, 90 °C, vdd 1.949 V",
            within,
        )
        self.assertIn(
            "within the block's own figure for core's transients, at most 1.1 of "
            "1.95 V for at most 5 % of a period",
            within,
        )
        self.assertIn(
            "beyond the block's own figure",
            voltages_reading.describe(report.transients[1]),
        )
        # A time past of a nanosecond or more, in nanoseconds.
        report.transients[2].past.seconds = 1.35e-8
        self.assertIn(
            "past it for 8 % of a period, 13.5 ns,",
            voltages_reading.describe(report.transients[2]),
        )
        self.assertIn(
            "  core's transients by the block's own figure, at most 1.1 of the "
            "figure that holds each at DC for at most 5 % of a period, in place "
            "of it: 1 of 3 items within it; the models a little past them",
            voltages_reading.summary(report),
        )

    def test_the_least_figure_to_suggest(self) -> None:
        """For a class, the largest of its items' `at_most`s, each two of its
        tolerances above its ratio, and a point above the longest time past,
        rounded up to a whole percent, which the failure prints with what to
        list."""
        report = _owned()
        held = report.transients[:3]
        peak = max(
            voltages_reading.at_most(
                f.ratio, voltages_reading.margin(f, report.supply_v, TRANSIENT_RELTOL)
            )
            for f in held
        )
        self.assertEqual(
            voltages_reading.least_figures(report, _NOTHING_TAKEN),
            {"core": (peak, 0.09, 3)},
        )
        listed = voltages_reading.to_list(report, {}, _NOTHING_TAKEN)
        self.assertIn(
            "Or, for the transients of a class on sky130A, the block's own figure "
            "in place of the DC figures (transient_figures), with why, which "
            "would hold the items over them over the activities' periods here, "
            f'at the least:\n    "core": {{"peak": {peak:g}, "duty": 0.09}},  # 3 items',
            listed,
        )
        # Within a figure, every item, a class suggests none.
        report = _owned_held({"core": _figure(peak=1.2, duty=0.1)}).report
        self.assertEqual(voltages_reading.least_figures(report, _NOTHING_TAKEN), {})

    def test_the_least_figure_holds_the_items_that_meet_the_blocks_too(
        self,
    ) -> None:
        """Where the block's figure holds some of a class's items and not
        others, the suggestion holds them all: the gate's peak, which meets
        the figure, and the drain's time past, which doesn't, so that the
        figure suggested holds every item, not only those still over."""
        report = _owned_held({"core": _figure()}).report
        fresh = _owned()
        self.assertEqual(
            voltages_reading.least_figures(report, _NOTHING_TAKEN),
            voltages_reading.least_figures(fresh, _NOTHING_TAKEN),
        )
        ((peak, duty, count),) = voltages_reading.least_figures(
            report, _NOTHING_TAKEN
        ).values()
        again = _owned_held({"core": _figure(peak=peak, duty=duty)})
        self.assertEqual(again.figure_problems, ())
        self.assertEqual(
            [f.item for f in again.report.transients if f.over],
            ["M3: forward V_DB", "M4: forward V_SB"],
        )
        self.assertEqual(count, 3)

    def test_no_figure_holds_an_item_past_it_for_every_period(self) -> None:
        """A duty is below 1, so that an item past its figure for nearly a
        whole period suggests none, and the failure says so."""
        report = _owned()
        report.transients[2].past.fraction = 0.995
        ((_, duty, _),) = voltages_reading.least_figures(
            report, _NOTHING_TAKEN
        ).values()
        self.assertGreaterEqual(duty, 1)
        listed = voltages_reading.to_list(report, {}, _NOTHING_TAKEN)
        self.assertIn(
            "    # core: 3 items past their figures for nearly every period or "
            "all of it, which no figure holds, as a duty is below 1",
            listed,
        )
        self.assertNotIn('"core": {"peak"', listed)

    def test_its_duty_is_held_at_its_figure(self) -> None:
        """An item past its DC figure for exactly the figure's duty meets
        it, as a value at its figure does."""
        for duty, met in ((0.03, True), (0.0299, False)):
            report = _owned_held({"core": _figure(duty=duty)}).report
            with self.subTest(duty=duty):
                self.assertEqual(report.transients[0].transient_figure.met, met)

    def test_an_item_that_the_blocks_override_of_an_estimate_holds(self) -> None:
        """An item that an estimate holds, whose figure the block gives its
        own of in the estimate's place, is held by the block's figure in the
        estimate's place, not by its figure for its class's transients, as
        its time past is the estimate's figure's; the class's other items
        are; and the figure that the failure suggests leaves it out, as no
        figure for the class's transients would hold it."""
        report, taken = _overridden()
        (alone,) = voltages_reading.hold(report, taken, {}).report.transients[-1:]
        self.assertTrue(alone.over)
        held = voltages_reading.hold(report, taken, {"core": _figure()})
        self.assertEqual(held.problems, [])
        report = held.report
        gate_body = report.transients[-1]
        self.assertTrue(gate_body.over)
        self.assertFalse(gate_body.HasField("transient_figure"))
        self.assertTrue(report.transients[0].transient_figure.met)
        without = _owned_held({"core": _figure()}).report
        self.assertEqual(
            voltages_reading.least_figures(report, taken),
            voltages_reading.least_figures(without, _NOTHING_TAKEN),
        )
        ((_, duty, count),) = voltages_reading.least_figures(report, taken).values()
        self.assertEqual((duty, count), (0.09, 3))
        self.assertIn('"core": {"peak"', voltages_reading.to_list(report, {}, taken))
        self.assertIn("# 3 items", voltages_reading.to_list(report, {}, taken))


class SortTest(unittest.TestCase):
    """The crate's sort, by which the summary orders what keys that may hold
    a NaN leave unordered, is CPython's `list.sort`."""

    def test_python_s_sort_of_keys_that_may_hold_a_nan(self) -> None:
        """By `(-ratio, -volts, item)`, as the summary sorts the items over
        their figures, of lists short and long, past the 64 at which runs
        merge, of figures that NaNs, infinities and signed zeros leave
        unordered or tied."""
        rng = random.Random(5)
        figures = [0.0, -0.0, 1.0, 1.5, 2.0, math.nan, math.inf, -math.inf]
        for size in [*range(0, 70), 100, 127, 128, 129, 200, 257, 500, 1000]:
            for _ in range(3):
                # Negated, as the summary's keys are, each a float of its
                # own: a tuple's comparison ties a NaN with itself, the same
                # object, before it compares them.
                keys = [
                    (-rng.choice(figures), -rng.choice(figures), rng.choice("abc"))
                    for _ in range(size)
                ]
                self.assertEqual(
                    _voltages_reading.sort_order(keys),
                    sorted(range(size), key=lambda k: keys[k]),
                    keys,
                )

    def test_python_s_sort_of_runs_that_gallop(self) -> None:
        """Lists of long ascending and descending runs, which the merges
        gallop through, a NaN now and then among them."""
        rng = random.Random(7)
        for size in (100, 300, 1000, 3000):
            for _ in range(4):
                keys: list[tuple[float, float, str]] = []
                while len(keys) < size:
                    run = sorted(
                        rng.uniform(-5, 5) for _ in range(rng.randrange(1, 200))
                    )
                    if rng.random() < 0.3:
                        run.reverse()
                    keys += [
                        (
                            -(math.nan if rng.random() < 0.02 else value),
                            -rng.choice([0.0, 1.0]),
                            rng.choice("ab"),
                        )
                        for value in run
                    ]
                keys = keys[:size]
                self.assertEqual(
                    _voltages_reading.sort_order(keys),
                    sorted(range(size), key=lambda k: keys[k]),
                )


class CopyTest(unittest.TestCase):
    """The crate's constants are the Python's: an edit of either fails
    here."""

    def test_the_constants(self) -> None:
        self.assertEqual(
            _voltages_reading.constants(),
            (
                list(voltages_reading.CAUSES),
                voltages_reading.TOLERANCES,
                voltages_reading.DUTY_MARGIN,
                tolerances.STATIC_RELTOL,
                tolerances.TRANSIENT_RELTOL,
                tolerances.VNTOL,
                voltages_reading.READS,
                voltages_reading.SUBJECT,
            ),
        )


class SortBindingTest(unittest.TestCase):
    """The sort's test binding compares as a tuple does, and reads its keys
    as they are, calling none of Python's hooks."""

    def test_the_same_object_ties(self) -> None:
        """A tuple's comparison ties a field with itself, the same object,
        a NaN among them, and goes on to the next field."""
        n = float("nan")
        for keys in (
            [(n, 1.0, "b"), (n, 0.0, "a")],
            [(1.0, n, "b"), (1.0, n, "a")],
            [(n, n, "b"), (n, n, "a"), (n, n, "a")],
        ):
            self.assertEqual(
                _voltages_reading.sort_order(keys),
                sorted(range(len(keys)), key=lambda k: keys[k]),
            )
        self.assertEqual(
            _voltages_reading.sort_order([(n, 1.0, "b"), (n, 0.0, "a")]), [1, 0]
        )

    def test_a_lone_surrogate(self) -> None:
        keys = [(0.0, 0.0, "\ud800"), (0.0, 0.0, "a"), (0.0, 0.0, "\U0001f600")]
        self.assertEqual(
            _voltages_reading.sort_order(keys),
            sorted(range(len(keys)), key=lambda k: keys[k]),
        )

    def test_no_hook_is_called(self) -> None:
        called: list[str] = []

        class Keys(list):
            def __len__(self) -> int:
                called.append("__len__")
                return 0

        class Figure(float):
            def __float__(self) -> float:
                called.append("__float__")
                return 0.0

        for keys in (
            Keys([(0.0, 0.0, "a")]),
            [(Figure(1.0), 0.0, "a")],
            range(sys.maxsize),
            [(0.0, 0.0)],
            [[0.0, 0.0, "a"]],
        ):
            with self.assertRaises(TypeError):
                _voltages_reading.sort_order(keys)
        self.assertEqual(called, [])


class TypesTest(unittest.TestCase):
    """A figure that isn't a float, which no caller gives, is refused before
    anything runs, as the binding would convert it, where the Python's
    verdict computed and compared with it exactly; and the block's own
    figure is given back as it is."""

    def test_an_int_pin_is_refused_before_anything_is_marked(self) -> None:
        report = _owned()
        given = report.SerializeToString(deterministic=True)
        with self.assertRaises(TypeError):
            voltages_reading.known_issues(
                report, {"M1: V_GS": listing.Entry("why", 2**53 + 3)}
            )
        self.assertEqual(report.SerializeToString(deterministic=True), given)

    def test_an_int_figure_is_refused(self) -> None:
        with self.assertRaises(TypeError):
            voltages_reading.at_most(2**53 + 1, -(2**53))
        with self.assertRaises(TypeError):
            voltages_reading.percent(2**53 + 1)
        with self.assertRaises(TypeError):
            voltages_reading.duration(1)
        with self.assertRaises(TypeError):
            voltages_reading.margin(_owned().transients[0], 2, 1e-3)

    def test_a_refusal_names_the_type_alone(self) -> None:
        """Not the value: an int of more digits than Python writes is
        refused as one, and no value's own `__repr__` runs."""
        called: list[str] = []

        class Figure(int):
            def __repr__(self) -> str:
                called.append("__repr__")
                return "1"

        with self.assertRaises(TypeError) as raised:
            voltages_reading.percent(10**5000)
        self.assertEqual(str(raised.exception), "a fraction is a float, not int")
        with self.assertRaises(TypeError):
            voltages_reading.percent(Figure(1))
        self.assertEqual(called, [])

    def test_the_block_s_own_figure_as_it_is(self) -> None:
        report, taken = _overridden()
        (finding,) = [f for f in report.transients if f.estimate][:1]
        figures = {
            name: {key: 1 for key in given} for name, given in taken.figures.items()
        }
        # An int, as a hand-built Taken may give one, which no listing does.
        own = listing.Taken(taken.declined, taken.overridden, figures)  # ty: ignore[invalid-argument-type]
        figure = voltages_reading.given_figure(finding, own)
        self.assertEqual((figure, type(figure)), (1, int))


class UnknownFieldsTest(unittest.TestCase):
    """A field that Python's protobuf keeps as unknown, of the report or of
    a finding, a varint at a string's number, is none to the binding, as it
    was none to the Python's verdict; the held copy keeps it, as the
    Python's copy did."""

    def test_of_the_report_and_of_a_finding(self) -> None:
        def unknown(report: voltages_report_pb2.VoltagesReport) -> None:
            report.MergeFromString(b"\x10\x01")
            report.transients[0].MergeFromString(b"\x08\x01")

        report = _owned()
        unknown(report)
        held = voltages_reading.hold(report, _NOTHING_TAKEN, {"core": _figure()})
        clean = voltages_reading.hold(_owned(), _NOTHING_TAKEN, {"core": _figure()})
        expected = clean.report
        unknown(expected)
        self.assertEqual(
            held.report.SerializeToString(deterministic=True),
            expected.SerializeToString(deterministic=True),
        )
        self.assertEqual(held.issues, clean.issues)
        self.assertEqual(held.figure_problems, clean.figure_problems)


class CrossingTest(unittest.TestCase):
    """A str crosses to the binding as its code points, a lone surrogate
    among them, and the crate's marks of `hold`'s copy are made on it as
    the Python made them: what the message refuses raises as the Python's
    did, and a forward bias of another kind of device raises its KeyError;
    the report given is left as it was."""

    def _raises(
        self,
        error: type[Exception],
        report: voltages_report_pb2.VoltagesReport,
        taken: listing.Taken,
        figures: dict[str, listing.TransientFigure],
    ) -> BaseException:
        given = report.SerializeToString(deterministic=True)
        with self.assertRaises(error) as raised:
            voltages_reading.hold(report, taken, figures)
        self.assertEqual(report.SerializeToString(deterministic=True), given)
        return raised.exception

    def test_a_decline_s_why(self) -> None:
        self._raises(
            UnicodeEncodeError,
            _estimated(),
            listing.Taken({"estimated_gate_body_voltage": "\ud800"}, {}, {}),
            {},
        )

    def test_a_figure_for_transients_why(self) -> None:
        figure = listing.TransientFigure(1.1, 0.05, "\ud800")
        self._raises(UnicodeEncodeError, _owned(), _NOTHING_TAKEN, {"core": figure})

    def test_what_the_message_refuses_first_raises_first(self) -> None:
        """A decline's why that the message refuses, which the Python marked
        before it held a transient of a resistor's forward bias, raises
        before that transient's KeyError, as the Python's did."""
        report = _owned()
        report.transients[3].kind = "res"
        report.transients[0].estimate = "estimated_gate_body_voltage"
        report.estimated.add(
            estimate="estimated_gate_body_voltage",
            figure="core: nmos",
            held=1,
            firmness="Ledare's rough estimate",
        )
        self._raises(
            UnicodeEncodeError,
            report,
            listing.Taken({"estimated_gate_body_voltage": "\ud800"}, {}, {}),
            {"core": _figure()},
        )

    def test_a_forward_bias_of_another_kind(self) -> None:
        report = _owned()
        report.transients[3].kind = "res"
        error = self._raises(KeyError, report, _NOTHING_TAKEN, {"core": _figure()})
        self.assertEqual(error.args, ("res",))


class AgainTest(unittest.TestCase):
    """Judging a report twice gives the same answer: holding it leaves the
    report that the action wrote as it measured it, and judging it marks
    what the listing that it is judged by accepts alone."""

    def test_holding_twice(self) -> None:
        """An estimate's figure that the block overrides, and the block's
        own figure for its class's transients, which one item meets and
        two don't: held again, the report is held as the first time, as
        though by another listing in between."""
        report, taken = _overridden()
        measured = voltages_report_pb2.VoltagesReport()
        measured.CopyFrom(report)
        figures = {"core": _figure()}
        first = voltages_reading.hold(report, taken, figures)
        self.assertEqual(first.problems, [])
        self.assertNotEqual(first.report, measured)
        self.assertEqual(report, measured)
        voltages_reading.hold(report, _NOTHING_TAKEN, {})
        self.assertEqual(voltages_reading.hold(report, taken, figures), first)
        self.assertEqual(report, measured)

    def test_judging_twice(self) -> None:
        """Judged again, by its listing, the report fails as the first time
        and is marked as it was; judged by another listing in between, it is
        marked as one judged by that listing alone: no entry's `known`,
        `at_most` or `known_by` that the first listing gave survives, nor a
        stale statement's `known` that only the first accepts."""
        report = _switching()
        # A statement that no finding bears out, stale once held, which the
        # first listing accepts and the second doesn't.
        report.forward_biased.add(item="M9: forward V_DB", why="a pad's")
        held = voltages_reading.hold(report, _NOTHING_TAKEN, {}).report
        self.assertEqual(
            [s.item for s in held.stale_forward_bias], ["M9: forward V_DB"]
        )
        listed = {
            "M1: V_GS": _entry(1.1),
            "M1: V_DS": _entry(1.2),
            "M2: V_DS": _entry(1.1, "a tail"),
            "M9: forward V_DB": _entry(None, "the pad's use, which no bench drives"),
        }
        other = {"M1: V_GS": _entry(1.15, "another why")}

        def judged(
            listings: Sequence[Mapping[str, listing.Entry]],
        ) -> tuple[voltages_report_pb2.VoltagesReport, list[str]]:
            """A fresh copy of `held`, judged by each of `listings` in turn,
            and what the last judging says."""
            judging = voltages_report_pb2.VoltagesReport()
            judging.CopyFrom(held)
            problems: list[str] = []
            for known in listings:
                problems = voltages_reading.judge(judging, TARGET, "", known)
            return judging, problems

        first, first_problems = judged([listed])
        self.assertEqual(first_problems, [])
        self.assertEqual(
            first.stale_forward_bias[0].known, listed["M9: forward V_DB"].why
        )
        self.assertEqual(judged([listed, listed]), (first, first_problems))
        alone, alone_problems = judged([other])
        self.assertEqual(len(alone_problems), 3)
        self.assertEqual(judged([listed, other]), (alone, alone_problems))
        self.assertEqual(judged([listed, other, listed]), (first, first_problems))
        self.assertNotEqual(alone, first)


class DurationTest(unittest.TestCase):
    def test_in_the_smallest_unit_below_1000(self) -> None:
        for seconds, text in (
            (1.33e-16, "0.000133 ps"),
            (3.82e-10, "382 ps"),
            (0.9996e-9, "1 ns"),
            (1.35e-8, "13.5 ns"),
            (2.5e-6, "2.5 µs"),
        ):
            with self.subTest(seconds=seconds):
                self.assertEqual(voltages_reading.duration(seconds), text)


if __name__ == "__main__":
    unittest.main()
