"""Tests of the sign-off table: its lines on reports made up for it, against
the PDKs' own answers, and its check and update on files of the test's
own."""

from __future__ import annotations

import contextlib
import io
import os
import tempfile
import unittest
from pathlib import Path
from unittest import mock

from google.protobuf import text_format

from ic.ledare import units_pb2
from ic.ledare.layout import verification_pb2
from ic.ledare.layout.signoff import (
    high_voltage_wells_report_pb2,
    report_pb2,
    resistor_currents_report_pb2,
    table,
    voltages_report_pb2,
)
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.pdk import pdk_pb2
from ic.ledare.spec import spec_report_pb2

_BLOCK = "//ic/blocks/toy:toy"
_TARGET = "//ic/blocks/toy:toy_signoff_table"
_DECLARED = ["the DC state midway"]
_CONDITIONS = "tt, 90 °C, vdd 1.62, 1.8 and 1.949 V"
_NO_ACTIVITY = "biased at DC"
_UNFINISHING = frozenset({"antenna", "drc", "postlayout", "tap_distance"})
# What sky130A's answers say its decks leave out, on the DRC line.
_DENSITY = (
    "Density isn't checked: its rules are a die's, in windows of 700 um, which "
    "fill brings up to their coverage; a block alone can't be held to them"
)


def _drc(*rules: verification_pb2.DrcRule) -> verification_pb2.DrcReport:
    """sky130A's decks, Magic's DRC finding `rules` and its antenna check
    nothing."""
    return verification_pb2.DrcReport(
        cell="toy",
        pdk="sky130A",
        violations=sum(rule.violations for rule in rules),
        decks=[
            verification_pb2.DrcDeck(
                kind=pdk_pb2.DeckRules.KLAYOUT_DRC,
                deck="sky130A_mr.drc",
                options=["feol=true", "beol=true"],
                violations=sum(rule.violations for rule in rules),
                rules=rules,
            ),
            verification_pb2.DrcDeck(
                kind=pdk_pb2.DeckRules.MAGIC_ANTENNA,
                deck="antennacheck",
                options=["style=ngspice()"],
            ),
        ],
    )


def _spec(
    netlist: spec_report_pb2.SpecReport.Netlist, passed: bool = True
) -> spec_report_pb2.SpecReport:
    return spec_report_pb2.SpecReport(
        block=_BLOCK,
        pdk="sky130A",
        module="toy_0123",
        netlist=netlist,
        measurements=[
            spec_report_pb2.Measurement(
                test="test_delay",
                label="delay",
                value=1.0 if passed else 3.0,
                passed=passed,
                relative_margin=0.5 if passed else -0.5,
                limit=spec_report_pb2.Limit(at_most=2.0),
            )
        ],
    )


def _reports() -> table.Reports:
    """A toy block's reports on sky130A, which pass every check."""
    terminal = voltages_report_pb2.VoltageFinding
    return table.Reports(
        drc=_drc(),
        lvs=verification_pb2.LvsReport(
            cell="toy",
            pdk="sky130A",
            netlists_match=True,
            properties_match=True,
            result="Circuits match uniquely.",
        ),
        signoff=report_pb2.SignoffReport(
            cell="toy",
            pdk="sky130A",
            findings=[
                report_pb2.SignoffFinding(
                    hazard="tap_distance",
                    item="M3",
                    value=4.75,
                    limit=15,
                    ratio=0.3167,
                    unit="um",
                ),
                report_pb2.SignoffFinding(
                    hazard="contact_coverage",
                    item="vss: li",
                    value=1.5,
                    limit=10,
                    ratio=0.15,
                    unit="squares",
                ),
            ],
            checked=["tap_distance", "contact_coverage", "redundant_cuts"],
        ),
        matching=verification_pb2.MatchingReport(
            cell="toy",
            pdk="sky130A",
            groups=[
                verification_pb2.MatchingGroup(
                    name="M1/M2",
                    level="precise",
                    rules=[verification_pb2.MatchingRule(rule="dummies", passed=True)],
                ),
                verification_pb2.MatchingGroup(
                    name="R1/R2",
                    level="moderate",
                    unchecked="its members are resistors",
                ),
            ],
        ),
        symmetry=verification_pb2.SymmetryReport(
            cell="toy",
            pdk="sky130A",
            symmetric=True,
            typical_state="the DC state midway",
            groups=[
                verification_pb2.GroupParasitics(
                    group="M1/M2",
                    level="precise",
                    rules=[
                        verification_pb2.ParasiticRule(rule="same drops", compared=1),
                        verification_pb2.ParasiticRule(rule="same coupling", covered=1),
                    ],
                )
            ],
        ),
        electromigration=verification_pb2.ElectromigrationReport(
            cell="toy",
            pdk="sky130A",
            declared=_DECLARED,
            no_activity=_NO_ACTIVITY,
            temperature_c=90,
            limits_c=90,
            conditions=_CONDITIONS,
            states=["midway"],
            nets=[
                verification_pb2.NetCurrent(
                    net=net,
                    layers=[
                        verification_pb2.LayerCurrent(
                            layer="li",
                            worst=verification_pb2.WireCurrent(value_ma=0.01),
                        ),
                        verification_pb2.LayerCurrent(
                            layer="via2",
                            worst=verification_pb2.WireCurrent(
                                value_ma=0.42, limit_ma=0.48, ratio=ratio
                            ),
                        ),
                    ],
                )
                # Mirror images, within the solver's noise of each other.
                for net, ratio in (("outp", 0.8812), ("outn", 0.8779))
            ],
        ),
        voltages=voltages_report_pb2.VoltagesReport(
            cell="toy",
            pdk="sky130A",
            declared=_DECLARED,
            no_activity=_NO_ACTIVITY,
            kind=pdk_pb2.VoltageFigures.MODEL_VALIDITY,
            source="SkyWater's ranges",
            conditions=_CONDITIONS,
            supply_v=1.949,
            states=["midway"],
            supplies=[
                terminal(item="core: supply", volts=1.949, limit_v=1.95, ratio=0.99949)
            ],
            terminals=[
                terminal(
                    item="M1: reverse V_DB",
                    quantity="reverse V_DB",
                    volts=1.949,
                    limit_v=1.95,
                    ratio=0.99949,
                ),
                terminal(
                    item="M1: V_GB",
                    quantity="V_GB",
                    volts=1.4,
                    unchecked="SkyWater's ranges give none",
                ),
                terminal(
                    item="M2: V_GS",
                    quantity="V_GS",
                    volts=0.9,
                    limit_v=1.95,
                    ratio=0.46,
                ),
            ],
        ),
        resistor_currents=resistor_currents_report_pb2.ResistorCurrentsReport(
            cell="toy",
            pdk="sky130A",
            declared=_DECLARED,
            kind=pdk_pb2.VoltageFigures.MODEL_VALIDITY,
            source="SkyWater's res_high_po",
            conditions=_CONDITIONS,
            states=["midway"],
        ),
        high_voltage_wells=high_voltage_wells_report_pb2.HighVoltageWellsReport(
            cell="toy",
            pdk="sky130A",
            declared=_DECLARED,
            rule=pdk_pb2.HighVoltageWellRule(
                well="nwell", above=units_pb2.Voltage(volts=1.8), marker="hvi"
            ),
            source="SkyWater's note on hvnwell",
        ),
        spec=[_spec(spec_report_pb2.SpecReport.SCHEMATIC)],
        postlayout=[_spec(spec_report_pb2.SpecReport.EXTRACTED)],
    )


def _results(
    reports: table.Reports,
    known: tuple[str, ...] = (),
    unchecked: tuple[str, ...] = (),
    layout: bool = True,
    spec: bool = True,
) -> dict[str, table.Line]:
    """The toy block's lines on sky130A, by check."""
    found = table.lines(
        _BLOCK,
        "sky130A",
        pdk_lib.signoff(pdk_lib.load("sky130A")),
        reports,
        table.Listed(known, unchecked, _UNFINISHING),
        layout,
        spec,
    )
    return {line.check: line for line in found}


class RatioTest(unittest.TestCase):
    def test_two_significant_figures(self) -> None:
        for value, text in (
            (0.8812, "0.88"),
            (0.99949, "1.0"),
            (1.04, "1.0"),
            (0.0771, "0.077"),
            (3.72, "3.7"),
            (12.3, "12"),
            (123.0, "120"),
            (0.0, "0"),
            (float("inf"), "∞"),
        ):
            with self.subTest(value=value):
                self.assertEqual(table.ratio(value), text)


class LinesTest(unittest.TestCase):
    def test_a_block_that_passes(self) -> None:
        found = _results(_reports())
        self.assertEqual(
            list(found),
            [
                "DRC",
                "LVS",
                "Matching",
                "Symmetry",
                "Drops",
                # The catalogue's hazards, in its order.
                "Antenna",
                "Tap distance",
                "Well bias",
                "Voltages",
                "Resistor currents",
                "High-voltage wells",
                "Electromigration",
                "Tap contacts",
                "Contact coverage",
                "Redundant cuts",
                "Aging",
                "Stress migration",
                "Density gradients",
                "Self-heating",
                "Substrate injection",
                "Spec",
                "The chip's",
            ],
        )
        # The decks, but the antenna's alone, with their options.
        self.assertEqual(
            found["DRC"],
            table.Line(
                "DRC",
                "KLayout's `sky130A_mr.drc` with `feol=true` and `beol=true`",
                f"No violations. {_DENSITY}",
                table.OK,
            ),
        )
        self.assertEqual(
            found["Antenna"].by, "Magic's `antennacheck` with `style=ngspice()`"
        )
        self.assertEqual(
            found["Matching"].result,
            "Every rule met. `R1/R2` not checked: its members are resistors",
        )
        self.assertEqual(
            found["Drops"].by,
            "The same drops of `M1/M2` across their wiring, at the DC state midway",
        )
        self.assertEqual(found["Tap distance"].result, "Worst 0.32 of 15 µm, `M3`")
        self.assertEqual(
            found["Contact coverage"].result, "Worst 0.15 of 10 squares, `vss: li`"
        )
        self.assertEqual(
            found["Contact coverage"].by,
            "SkyWater's periphery rules, licon.12 and li.2, a guideline",
        )
        # The PDK's reason, for what nothing checks.
        self.assertEqual(
            found["Well bias"],
            table.Line(
                "Well bias",
                "",
                "Unchecked: SkyWater's latch-up rules are under NDA (known_issues, "
                '"Latchup and soft design rules")',
                table.UNCHECKED,
            ),
        )
        # Every item at the worst ratio, to two significant figures, by
        # name; the quantities that no figure holds, with the PDK's reason;
        # and what the spec refuses, with its reason.
        self.assertEqual(
            found["Voltages"].result,
            "Worst 1.0 of 1.95 V, `M1: reverse V_DB` and `core: supply`. `V_GB` "
            'unchecked: SkyWater\'s ranges give none. No activity: "biased at DC", '
            "as the spec says",
        )
        self.assertIn(
            "(model validity, not limits for a device's life)", found["Voltages"].by
        )
        # Mirror images that the solver doesn't put exactly level.
        self.assertEqual(
            found["Electromigration"].result,
            "Worst 0.88 of its limit, `outn: via2` and `outp: via2`. `li` unchecked: "
            'no source limits it. No activity: "biased at DC", as the spec says',
        )
        self.assertEqual(found["Resistor currents"].result, "No resistors")
        self.assertEqual(found["High-voltage wells"].result, "No `nwell`")
        self.assertEqual(
            found["Spec"].result, "Its expectation met, before and after layout"
        )
        self.assertEqual(found["The chip's"].result, table.CHIPS)

    def test_each_line_is_rated(self) -> None:
        """OK where its check identified no issue, also where it checked part
        of what the line names (the voltages without `V_GB`, the matching
        without the resistors' group); Not OK where it identified one, also
        one that the block accepts; Unchecked where nothing checked it (decided
        by the user, 2026-10-30)."""
        statuses = {check: line.status for check, line in _results(_reports()).items()}
        self.assertEqual(
            {status for check, status in statuses.items()}, {table.OK, table.UNCHECKED}
        )
        for check in (
            "DRC",
            "LVS",
            "Matching",
            "Voltages",
            "Tap distance",
            "Redundant cuts",
            "Spec",
        ):
            self.assertEqual(statuses[check], table.OK, check)
        for check in ("Well bias", "Aging", "The chip's"):
            self.assertEqual(statuses[check], table.UNCHECKED, check)
        reports = _reports()
        reports.drc = _drc(
            verification_pb2.DrcRule(name="M1.1", description="M1.1", violations=1)
        )
        listed = _results(reports, known=("drc|M1.1||a stub",))
        self.assertEqual(listed["DRC"].status, table.NOT_OK)
        failing = _results(reports)
        self.assertEqual(failing["DRC"].status, table.NOT_OK)
        self.assertEqual(
            _results(table.Reports(spec=_reports().spec), layout=False)[
                "Layout"
            ].status,
            table.UNCHECKED,
        )

    def test_a_least_reads_as_the_value_s_ratio_to_it(self) -> None:
        """A figure that is the least that a value may be, GF180MCU's LU.7:
        the worst value's ratio to it, below 1 where it falls short, and the
        items at it."""
        answer = pdk_lib.signoff(pdk_lib.load("gf180mcuD")).tap_contacts

        def line(*values: tuple[str, float], known: tuple[str, ...] = ()) -> table.Line:
            found = report_pb2.SignoffReport(
                cell="toy",
                pdk="gf180mcuD",
                findings=[
                    report_pb2.SignoffFinding(
                        hazard="tap_contacts",
                        item=item,
                        value=value,
                        limit=3,
                        ratio=3 / value,
                        unit="%",
                        at_least=True,
                    )
                    for item, value in values
                ],
                checked=["tap_contacts"],
            )
            return table.signoff_line(
                "tap_contacts", answer, found, table.Listed(known, (), _UNFINISHING)
            )

        within = line(("substrate", 4.1))
        self.assertEqual(
            (within.result, within.status),
            ("Worst 1.4 of at least 3 %, `substrate`", table.OK),
        )
        short = line(("n-well of M7", 2.69), ("substrate", 2.69))
        self.assertEqual(short.status, table.NOT_OK)
        self.assertTrue(
            short.result.startswith(
                "Fails: tap_contacts: n-well of M7: 2.690 %, 0.90 of at least 3 %"
            ),
            short.result,
        )
        # At the figure exactly, it falls short: LU.7 asks for more than 3 %.
        at = line(("substrate", 3.0))
        self.assertTrue(at.result.startswith("Fails: tap_contacts: substrate"))
        # A listed least's bound reads in its terms: the value's least ratio
        # to the figure that the block accepts, 1 / at_most.
        listed = line(
            ("n-well of M7", 2.69), known=("tap_contacts|n-well of M7|1.12|a test's",)
        )
        self.assertEqual(
            (listed.result, listed.status),
            (
                "Worst 0.90 of at least 3 %, `n-well of M7`. Accepts `n-well of M7` "
                "(at least 0.89 of the figure): a test's",
                table.NOT_OK,
            ),
        )

    def test_what_a_check_leaves_out_of_the_pdk_s_sources(self) -> None:
        """The matching line names the guidelines that no rule of the test
        holds, as the PDK's answers say, gf180mcuD's matched-pair
        guidelines."""
        omissions = pdk_lib.signoff(pdk_lib.load("gf180mcuD")).left_out.matching
        matching = _reports().matching
        assert matching is not None
        found = table.matching_line(
            matching, table.Listed((), (), _UNFINISHING), omissions
        )
        self.assertEqual(found.status, table.OK)
        self.assertIn("MP.3, MP.7 and MP.8 state no threshold", found.result)
        self.assertIn("MP.9 isn't checked yet", found.result)
        self.assertIn("MP.10 is held in part", found.result)
        # Where no group is checked, the rules hold nothing, and the line
        # says nothing of them.
        empty = table.matching_line(
            verification_pb2.MatchingReport(cell="toy", pdk="gf180mcuD"),
            table.Listed((), (), _UNFINISHING),
            omissions,
        )
        self.assertEqual(empty.result, "No matched group")

    def test_a_heading_counts_each_rating(self) -> None:
        """Every rating, in the user's order, also where none is of it."""
        self.assertEqual(
            table.heading(
                "gf180mcuD",
                [
                    table.Line("DRC", "", "", table.OK),
                    table.Line("LVS", "", "", table.OK),
                    table.Line("Aging", "", "", table.UNCHECKED),
                ],
            ),
            "## gf180mcuD: 2 OK, 1 Unchecked, 0 Not OK",
        )

    def test_a_placed_blocks_shortfall_is_an_issue(self) -> None:
        """Where every group is unchecked, but a block that it places falls
        short in its cell, as that block's own test checks."""
        reports = _reports()
        assert reports.matching is not None
        reports.matching.groups[0].unchecked = "its members are resistors"
        del reports.matching.groups[0].rules[:]
        reports.matching.groups.add(
            name="X1:M1/M2",
            level="precise",
            unchecked="its members are resistors",
            rules=[
                verification_pb2.MatchingRule(rule="dummies", passed=False, inner=True)
            ],
        )
        matching = _results(reports)["Matching"]
        self.assertEqual(matching.status, table.NOT_OK)
        self.assertIn(
            "`X1:M1/M2` (dummies) falls short as in X1's cell by itself",
            matching.result,
        )

    def test_what_the_block_lists_with_why_and_its_bound(self) -> None:
        reports = _reports()
        assert reports.matching is not None and reports.voltages is not None
        reports.drc = _drc(
            verification_pb2.DrcRule(
                name="M1.1", description="M1.1 : width", violations=2
            )
        )
        reports.matching.groups[0].rules[0].passed = False
        excursion = reports.voltages.terminals.add(
            item="M3: V_DS",
            quantity="V_DS",
            volts=2.1,
            limit_v=1.95,
            ratio=1.077,
            over=True,
        )
        reports.voltages.terminals.add().CopyFrom(excursion)
        reports.voltages.terminals[-1].item = "M4: V_DS"
        found = _results(
            reports,
            known=(
                "drc|M1.1||a stub of the picture's",
                "matching|M1/M2: dummies||no room",
                "voltages|M3: V_DS|1.09|kicked past the rail",
                "voltages|M4: V_DS|1.09|kicked past the rail",
            ),
        )
        # A DRC rule marks the block unfinished; the matching test's doesn't.
        self.assertEqual(
            found["DRC"].result,
            "Accepts `M1.1` (2 violations): a stub of the picture's. Listing it "
            f"marks the block unfinished: no other block can use it. {_DENSITY}",
        )
        self.assertEqual(
            found["Matching"].result,
            "Every other rule met. Accepts `M1/M2: dummies`: no room. `R1/R2` not "
            "checked: its members are resistors",
        )
        self.assertIn(
            "Worst 1.1 of 1.95 V, `M3: V_DS` and `M4: V_DS`. Accepts `M3: V_DS` and "
            "`M4: V_DS` (each at most 1.09): kicked past the rail",
            found["Voltages"].result,
        )
        # What the block accepts is an issue that its check identified.
        for check in ("DRC", "Matching", "Voltages"):
            self.assertEqual(found[check].status, table.NOT_OK, check)

    def test_a_check_that_fails_says_what_fails_it(self) -> None:
        reports = _reports()
        reports.drc = _drc(
            verification_pb2.DrcRule(
                name="M1.1", description="M1.1 : width", violations=1
            )
        )
        reports.postlayout = [_spec(spec_report_pb2.SpecReport.EXTRACTED, passed=False)]
        found = _results(reports, known=("drc|M2.1||gone",))
        # As the DRC test says it.
        self.assertTrue(
            found["DRC"].result.startswith(
                "Fails: M1.1 fails, 1 violation(s) of klayout_drc sky130A_mr.drc, "
                "which known_violations doesn't list for drc on sky130A; "
                "known_violations lists M2.1 for drc, which no deck reports"
            ),
            found["DRC"].result,
        )
        self.assertTrue(found["Spec"].result.startswith("Fails: after layout, "))
        self.assertIn("delay: delay falls short", found["Spec"].result)

    def test_what_the_block_opts_out_of(self) -> None:
        reports = _reports()
        assert reports.symmetry is not None
        reports.symmetry.typical_state = ""
        reports.symmetry.no_operating_point = "clocked"
        found = _results(reports, unchecked=("drops|a clocked comparator",))
        # The block's reason, not the PDK's.
        self.assertEqual(
            found["Drops"],
            table.Line(
                "Drops",
                "",
                "Unchecked, as its BUILD.bazel lists: a clocked comparator",
                table.UNCHECKED,
            ),
        )

    def test_a_block_without_a_layout(self) -> None:
        found = _results(table.Reports(spec=_reports().spec), layout=False)
        self.assertEqual(
            list(found)[:2], ["Layout", "Well bias"], "then what nothing checks"
        )
        self.assertNotIn("Tap distance", found)
        self.assertEqual(
            found["Spec"],
            table.Line(
                "Spec",
                "Its requirements, before layout, at their conditions: it has no "
                "layout",
                "Its expectation met",
                table.OK,
            ),
        )

    def test_a_block_without_a_spec(self) -> None:
        found = _results(_reports(), spec=False)
        self.assertEqual(
            found["Spec"].result,
            "None: nothing judges the block, so no other block can use it",
        )

    def test_a_hazard_that_the_pdk_leaves_unchecked_has_its_reason(self) -> None:
        """Though a check of Ledare's reports on it, gf180mcuD's reason, as
        its sign-off file gives it."""
        found = table.lines(
            _BLOCK,
            "gf180mcuD",
            pdk_lib.signoff(pdk_lib.load("gf180mcuD")),
            _reports(),
            table.Listed(unfinishing=_UNFINISHING),
            layout=True,
            spec=True,
        )
        (wells,) = [line for line in found if line.check == "High-voltage wells"]
        self.assertEqual(wells.by, "")
        self.assertTrue(
            wells.result.startswith("Unchecked: GF180MCU marks 5/6 V wells by their")
        )

    def test_the_drc_tests_verdict_by_key(self) -> None:
        """A count of the decks' violations that doesn't add up fails DRC's
        line, and an entry of a hazard that no deck answers on the PDK
        fails that hazard's, as the DRC test fails both."""
        reports = _reports()
        reports.drc = _drc(
            verification_pb2.DrcRule(name="M1.1", description="M1.1", violations=1)
        )
        reports.drc.violations = 2
        found = _results(reports, known=("drc|M1.1||a stub",))
        self.assertTrue(
            found["DRC"].result.startswith(
                "Fails: the report counts 2 violation(s), but its decks' rules 1"
            ),
            found["DRC"].result,
        )
        self.assertEqual(found["Antenna"].result, "No violations")

    def test_every_listing_says_whether_it_marks_the_block_unfinished(self) -> None:
        """Of every check whose listed shortfall marks a block unfinished,
        here the matching test's, as if it did."""
        reports = _reports()
        assert reports.matching is not None
        reports.matching.groups[0].rules[0].passed = False
        found = table.lines(
            _BLOCK,
            "sky130A",
            pdk_lib.signoff(pdk_lib.load("sky130A")),
            reports,
            table.Listed(
                ("matching|M1/M2: dummies||no room",), (), frozenset({"matching"})
            ),
            layout=True,
            spec=True,
        )
        (matching,) = [line for line in found if line.check == "Matching"]
        self.assertIn(
            "Accepts `M1/M2: dummies`: no room. Listing it marks the block unfinished",
            matching.result,
        )

    def test_the_items_at_the_worst_ratio(self) -> None:
        """Those over their figures first, each in natural order: M9 before
        M10, and the supply, at its figure exactly, last."""
        reports = _reports()
        assert reports.voltages is not None
        for item in ("M10: V_DS", "M9: V_DS"):
            reports.voltages.terminals.add(
                item=item,
                quantity="V_DS",
                volts=2.0,
                limit_v=1.95,
                ratio=1.02,
                over=True,
            )
        self.assertTrue(
            _results(
                reports,
                known=(
                    "voltages|M10: V_DS|1.05|kicked",
                    "voltages|M9: V_DS|1.05|kicked",
                ),
            )["Voltages"].result.startswith(
                "Worst 1.0 of 1.95 V, `M9: V_DS`, `M10: V_DS`, `M1: reverse V_DB` "
                "and `core: supply`"
            )
        )

    def test_a_node_and_its_cause_that_the_block_accepts(self) -> None:
        """Of the switching blocks' listing (proposals/signoff.md, step 7c):
        the node that puts items over their figures, by a cause, with its why
        and bound."""
        reports = _reports()
        assert reports.voltages is not None
        for item in ("M3: V_DS", "M4: V_GD"):
            reports.voltages.transients.add(
                item=item,
                quantity=item.split(": ")[1],
                volts=2.1,
                limit_v=1.95,
                ratio=1.077,
                over=True,
                state="cycling",
                time_s=1e-9,
                causes=[
                    voltages_report_pb2.VoltageCause(node="x", beyond_v=0.15, volts=2.1)
                ],
            )
        found = _results(
            reports, known=("voltages|x: overshoot|1.09|kicked past the rail",)
        )
        self.assertIn(
            "Accepts `x: overshoot` (at most 1.09): kicked past the rail",
            found["Voltages"].result,
        )

    def test_a_listing_of_what_the_pdk_leaves_unchecked_fails(self) -> None:
        """A hazard that the PDK answers unchecked says its test's verdict,
        so that a listing can't hide behind the PDK's reason."""
        found = _results(_reports(), known=("well_bias|M1||a source-tied pair",))
        self.assertTrue(
            found["Well bias"].result.startswith(
                "Fails: known_violations lists M1 for well_bias, which sky130A "
                "answers unchecked"
            ),
            found["Well bias"].result,
        )

    def test_a_report_that_the_block_has_must_be_there(self) -> None:
        reports = _reports()
        reports.lvs = None
        with self.assertRaisesRegex(ValueError, "no report of lvs"):
            _results(reports)


class ParseTest(unittest.TestCase):
    def test_a_process_holds_the_lines_after_it(self) -> None:
        options, block = table.parse(
            [
                "--source=ic/blocks/toy/toy_signoff.md",
                f"--target={_TARGET}",
                "--update",
                f"--block={_BLOCK}",
                "--layout",
                "--unfinishing=drc",
                "--unchecked=drops|clocked",
                "--process=gf180mcuD",
                "--report=spec|a_0.textproto",
                "--report=spec|a_1.textproto",
                "--known=drc|M1.1||why",
                "--process=sky130A",
                "--report=drc|b.binarypb",
            ]
        )
        self.assertTrue(options.update)
        self.assertEqual(options.source, "ic/blocks/toy/toy_signoff.md")
        self.assertEqual((block.label, block.layout, block.spec), (_BLOCK, True, False))
        self.assertEqual(block.unfinishing, {"drc"})
        self.assertEqual(block.unchecked, ["drops|clocked"])
        self.assertEqual(
            [(p.pdk, p.reports, p.known) for p in block.processes],
            [
                (
                    "gf180mcuD",
                    {"spec": ["a_0.textproto", "a_1.textproto"]},
                    ["drc|M1.1||why"],
                ),
                ("sky130A", {"drc": ["b.binarypb"]}, []),
            ],
        )

    def test_it_refuses_what_it_doesnt_take(self) -> None:
        for argv, message in (
            (["--report=drc|a"], "names no process"),
            (["--process=sky130A", "--report=a"], "isn't --report"),
            (["--layouts"], "no such argument"),
        ):
            with self.subTest(argv=argv), self.assertRaisesRegex(ValueError, message):
                table.parse(argv)


class MainTest(unittest.TestCase):
    def setUp(self) -> None:
        self.root = Path(tempfile.mkdtemp())
        reports = _reports()
        self.arguments = [
            "--source=ic/blocks/toy/toy_signoff.md",
            f"--target={_TARGET}",
            f"--block={_BLOCK}",
            "--layout",
            "--spec",
            "--process=sky130A",
        ]
        for check in (
            "drc",
            "lvs",
            "signoff",
            "matching",
            "symmetry",
            "electromigration",
            "voltages",
            "resistor_currents",
            "high_voltage_wells",
        ):
            path = self.root / f"{check}.binarypb"
            path.write_bytes(getattr(reports, check).SerializeToString())
            self.arguments.append(f"--report={check}|{path}")
        for check, found in (
            ("spec", reports.spec),
            ("postlayout", reports.postlayout),
        ):
            path = self.root / f"{check}.textproto"
            path.write_text(text_format.MessageToString(found[0]))
            self.arguments.append(f"--report={check}|{path}")
        self.table = self.root / "ic/blocks/toy/toy_signoff.md"
        self.table.parent.mkdir(parents=True)

    def _main(self, *mode: str) -> tuple[int, str]:
        """The exit code and what it prints, checking the table (`mode`
        empty), as the test runs, or writing it as the binary runs with
        `mode` ("--update")."""
        printed = io.StringIO()
        with (
            mock.patch.dict(os.environ, {"BUILD_WORKSPACE_DIRECTORY": str(self.root)}),
            contextlib.redirect_stdout(printed),
            contextlib.redirect_stderr(printed),
        ):
            code = table.main(
                (list(mode) or [f"--table={self.table}"]) + self.arguments
            )
        return code, printed.getvalue()

    def test_update_writes_the_table_that_the_check_holds(self) -> None:
        self.assertEqual(self._main("--update"), (0, ""))
        text = self.table.read_text()
        self.assertTrue(
            text.startswith(
                f"<!-- Generated by `bazel run {_TARGET} -- --update`; do not edit by "
                f"hand. -->\n\n# Sign-off of {_BLOCK}\n"
            )
        )
        self.assertRegex(
            text,
            r"## sky130A: \d+ OK, \d+ Unchecked, 0 Not OK\n\n"
            r"\| Check \| Result \| What checked it \|\n\|---\|---\|---\|\n",
        )
        self.assertIn("| Tap distance: OK | Worst 0.32 of 15 µm, `M3` | ", text)
        self.assertEqual(self._main(), (0, ""))

    def test_a_stale_table_fails_the_check(self) -> None:
        self._main("--update")
        self.table.write_text(self.table.read_text().replace("0.32 of", "0.31 of"))
        code, printed = self._main()
        self.assertEqual(code, 1)
        self.assertIn("-| Tap distance: OK |", printed)
        self.assertIn(f"run `bazel run {_TARGET} -- --update`", printed)

    def test_the_binary_only_writes_and_the_test_only_checks(self) -> None:
        for mode, message in (
            ((), "run it with `-- --update`"),
            (("--update", f"--table={self.table}"), "without reading it"),
        ):
            with self.subTest(mode=mode):
                printed = io.StringIO()
                with contextlib.redirect_stderr(printed):
                    code = table.main([*mode, *self.arguments])
                self.assertEqual(code, 2)
                self.assertIn(message, printed.getvalue())

    def test_a_pipe_in_a_reason_is_escaped(self) -> None:
        self.arguments.append("--unchecked=drops|a | in it")
        self._main("--update")
        self.assertNotIn("a | in it", self.table.read_text())


if __name__ == "__main__":
    unittest.main()
