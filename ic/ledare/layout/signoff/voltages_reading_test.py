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
        """The shared verdict on the opt-out (pool_reading_test.py), by the
        check's key and what it reads."""
        (refused,) = voltages_reading.judge(_report(), TARGET, "logic", {})
        self.assertIn(
            "unchecked names voltages ('logic'), but its spec declares the DC "
            "state typical, at which the check reads its devices' terminals' "
            "voltages",
            refused,
        )

    def test_an_error_fails_it(self) -> None:
        report = _report()
        report.error = "//t:block on sky130A: its requirements don't set lifetime"
        self.assertEqual(voltages_reading.judge(report, TARGET, "", {}), [report.error])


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
                _switching(), {"M1: V_GS": _entry(1.1, "a switch")}
            ),
            "For voltages on sky130A, the sky130A entries of the block's "
            "constant of excursions would be, a node each, with a bound for each "
            "cause:\n"
            "    # M1: V_DS, which no node puts over its figure, at most 1.14: "
            "list the item in known_violations, with its why\n"
            "    # M1: V_GS, which no node puts over its figure, at most 1.08: "
            "list the item in known_violations, with its why\n"
            "    # M2: V_DS, which no node puts over its figure, at most 1.04: "
            "list the item in known_violations, with its why",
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
        figure, and stands 0.09 above its ratio once rounded up, as the node
        that puts it there does, whose cause it is."""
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
                causes=[_cause("y", 0.112, 2.061)],
            )
        )
        lines = voltages_reading.to_list(report, {}).splitlines()
        self.assertIn('    "y": {"forward bias": 1.21},', lines)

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
            "    # M4: V_GS, which no node puts over its figure, at most 1.11: "
            "list the item in known_violations, with its why",
            voltages_reading.to_list(report, {}).splitlines(),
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
    `z`'s; a forward bias by `y`; and one that no node puts there."""
    report = voltages_report_pb2.VoltagesReport(
        cell="block",
        pdk="sky130A",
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
    "y: forward bias": _entry(1.6, "a forward bias"),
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
            ["overshoot"] * 3 + ["forward bias"] + ["overshoot"] * 2,
        )
        self.assertEqual(
            voltages_reading.node_entry("X1:mid: forward bias"),
            ("X1:mid", "forward bias"),
        )
        self.assertIsNone(voltages_reading.node_entry("X1:M3: V_GS"))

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
                "M3: forward V_DB": "y: forward bias",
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
            "y: forward bias": _entry(1.2),
            "z: forward bias": _entry(1.1),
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
                "known_violations lists z: forward bias, but z puts no item over "
                "its figure by forward bias in block on sky130A: remove it from "
                "the list",
                "M2: V_DS is over its figure, which z puts there by overshoot, "
                "which known_violations doesn't list on sky130A",
                "M3: forward V_DB is 1.5 of its figure, more than the 1.2 that "
                "known_violations accepts of y: forward bias",
            ],
        )

    def test_entries_share_the_node_cover_and_individual_items(self) -> None:
        report = _kicked()
        found = voltages_reading.entries(report)
        self.assertEqual(
            [entry.key for entry in found],
            ["y: forward bias", "y: overshoot", "z: overshoot", "M5: V_DS"],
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
        self.assertEqual((found[0].node, found[0].cause), ("y", "forward bias"))
        self.assertEqual((found[-1].node, found[-1].cause), ("", ""))

    def test_an_infinite_ratio_is_counted_individually_but_not_listed(self) -> None:
        report = _kicked()
        finding = next(f for f in report.transients if f.item == "M3: forward V_DB")
        finding.ratio = float("inf")
        found = voltages_reading.entries(report)
        self.assertNotIn("y: forward bias", [entry.key for entry in found])
        individual = next(entry for entry in found if entry.key == finding.item)
        self.assertFalse(individual.node)
        self.assertIn(
            "M3: forward V_DB is infinitely over its figure, which no entry accepts",
            voltages_reading.to_list(report, {}),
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
            {"y": ["forward bias", "overshoot"], "z": ["overshoot"]},
        )
        at_most = {
            item: voltages_reading.entry_at_most(report, item)
            for item in ("M1: V_GS", "M1: V_GD", "M3: forward V_DB", "M2: V_DS")
        }
        past = max(at_most["M1: V_GS"], at_most["M1: V_GD"])
        self.assertEqual(
            voltages_reading.to_list(report, {"z: overshoot": _entry(1.02, "a tail")}),
            "For voltages on sky130A, the sky130A entries of the block's "
            "constant of excursions would be, a node each, with a bound for each "
            "cause:\n"
            f'    "y": {{"forward bias": {at_most["M3: forward V_DB"]:g}, '
            f'"overshoot": {past:g}}},\n'
            f'    "z": {{"overshoot": {at_most["M2: V_DS"]:g}}},  # listed: '
            'overshoot: "a tail"\n'
            "    # M5: V_DS, which no node puts over its figure, at most "
            f"{voltages_reading.entry_at_most(report, 'M5: V_DS'):g}: list the "
            "item in known_violations, with its why",
        )
        self.assertEqual(voltages_reading.to_list(_kicked(), _NODES), "")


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

    def _gate_body(
        self, report: voltages_report_pb2.VoltagesReport
    ) -> voltages_report_pb2.VoltageFinding:
        return next(f for f in report.terminals if f.quantity == "V_GB")

    def test_a_decline_leaves_its_items_unchecked_in_its_words(self) -> None:
        report = _estimated()
        problems = voltages_reading.as_taken(
            report, _taken("declined=estimated_gate_body_voltage|a test's")
        )
        self.assertEqual(problems, [])
        found = self._gate_body(report)
        self.assertEqual(
            found.unchecked,
            "Ledare's rough estimate declined, as its BUILD.bazel lists: a test's",
        )
        self.assertEqual((found.limit_v, found.over), (0.0, False))

    def test_an_override_holds_an_item_to_the_blocks_figure(self) -> None:
        """By the value beyond its tolerance, as the action held it."""
        report = _estimated()
        problems = voltages_reading.as_taken(
            report,
            _taken(
                "why=sky130A|estimated_gate_body_voltage|a test's",
                "figure=sky130A|estimated_gate_body_voltage|core: nmos|1.8",
            ),
        )
        self.assertEqual(problems, [])
        found = self._gate_body(report)
        self.assertEqual(found.limit_v, 1.8)
        self.assertTrue(found.over)
        report = _estimated()
        voltages_reading.as_taken(
            report,
            _taken(
                "why=sky130A|estimated_gate_body_voltage|a test's",
                "figure=sky130A|estimated_gate_body_voltage|core: nmos|1.899",
            ),
        )
        self.assertFalse(self._gate_body(report).over)

    def test_what_nothing_rests_on_is_refused(self) -> None:
        """An override of a figure that held no item, of the estimate's own
        figure, and a decline of an estimate that the check didn't hold."""
        problems = voltages_reading.as_taken(
            _estimated(),
            _taken(
                "why=sky130A|estimated_gate_body_voltage|a test's",
                "figure=sky130A|estimated_gate_body_voltage|core: pmos|2.0",
            ),
        )
        self.assertEqual(len(problems), 1)
        self.assertIn("'core: pmos'", problems[0])
        self.assertIn("which held no item", problems[0])
        problems = voltages_reading.as_taken(
            _estimated(),
            _taken(
                "why=sky130A|estimated_gate_body_voltage|a test's",
                "figure=sky130A|estimated_gate_body_voltage|core: nmos|1.95",
            ),
        )
        self.assertEqual(len(problems), 1)
        self.assertIn("own figure", problems[0])
        problems = voltages_reading.as_taken(
            _report(), _taken("declined=estimated_gate_body_voltage|a test's")
        )
        self.assertEqual(len(problems), 1)
        self.assertIn("which the voltages check didn't hold", problems[0])


if __name__ == "__main__":
    unittest.main()
