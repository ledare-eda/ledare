"""Tests of the sign-off table: its lines on reports made up for it, against
the PDKs' own answers, and its check and update on files of the test's
own."""

from __future__ import annotations

import contextlib
import io
import os
import tempfile
import unittest
from collections.abc import Mapping, Sequence
from pathlib import Path
from unittest import mock

from google.protobuf import text_format

from drc import rules_pb2 as drc_rules_pb2
from ledare import exceptions_pb2, listing
from ledare.circuit import circuit_pb2
from ledare.layout import cell_pb2
from ledare.pdk import (
    check_estimates,
    electromigration_estimates_listing,
    estimated_figure_pb2,
    estimates,
    estimates_pb2,
    high_voltage_well_rule_pb2,
    hot_carriers_estimates_listing,
    matching_estimates_listing,
    pdk_pb2,
    signoff_estimates_listing,
    signoff_pb2,
    voltages_estimates_listing,
)
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import signoff as signoff_lib
from ledare.quantity.quantity import Quantity
from ledare.signoff import report_pb2, table, verification_pb2
from ledare.signoff.diode_bias import diode_bias_report_pb2
from ledare.signoff.high_voltage_wells import high_voltage_wells_report_pb2
from ledare.signoff.hot_carriers import hot_carriers_report_pb2
from ledare.signoff.poly_currents import poly_currents_report_pb2
from ledare.signoff.resistor_currents import resistor_currents_report_pb2
from ledare.signoff.voltages import voltages_report_pb2
from ledare.spec import holds_pb2, measurement_pb2, spec_report_pb2

_BLOCK = "//blocks/toy:toy"
_TARGET = "//blocks/toy:toy_signoff_table"
_DECLARED = ["the DC state midway"]
_CONDITIONS = "tt, 90 °C, vdd 1.62, 1.8 and 1.949 V"
_NO_ACTIVITY = "biased at DC"
# What a descriptor's relaxed width reads, as the G13 line names it.
# gf180mcuD's guideline of end pads (`PackageGuidelines.end_pads`).
_END_PADS = ("DMF.5",)

_G13_SOURCE = "the low end of a range"
_UNFINISHING = frozenset({"antenna", "drc", "postlayout", "tap_distance"})
# What sky130A's matching line says of the non-minimum size, which it
# answers unchecked.
_SIZES = (
    "Non-minimum size isn't checked: SkyWater publishes no matched-pair size guideline"
)

# What sky130A's answers say its decks leave out, on the DRC line.
_DENSITY = (
    "Density isn't checked: its rules are a die's, in windows of 700 um, which "
    "fill brings up to their coverage; a block alone can't be held to them"
)


def _drc(*rules: verification_pb2.DrcRule) -> verification_pb2.DrcReport:
    """SKY130's PDK and own decks, with no antenna finding."""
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
                kind=pdk_pb2.DeckRules.OWN,
                deck="own.drc",
                rules=[
                    verification_pb2.DrcRule(name=name)
                    for name in (
                        ".poly.1",
                        ".licon.1",
                        ".li.1",
                        ".mcon.1",
                        ".met1.1",
                        ".via.1",
                        ".met2.1",
                        ".via2.1",
                        ".met3.1",
                        "via3.1",
                        "met4.1",
                        "via4.1",
                        "met5.1",
                    )
                ],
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
            measurement_pb2.Measurement(
                test="test_delay",
                label="delay",
                value=1.0 if passed else 3.0,
                passed=passed,
                relative_margin=0.5 if passed else -0.5,
                limit=measurement_pb2.Limit(at_most=2.0),
            )
        ],
    )


def _poly_unchecked(hazard: str) -> poly_currents_report_pb2.PolyCurrentsReport:
    """The report of a poly check of `hazard` on sky130A, which answers it
    unchecked, as its action would write it without Ledare's estimates,
    which fill it (`_results` reads sky130A's catalogue unfilled)."""
    answer = getattr(signoff_lib.load(pdk_lib.load("sky130A")), hazard)
    return poly_currents_report_pb2.PolyCurrentsReport(
        cell="toy",
        pdk="sky130A",
        declared=_DECLARED,
        unchecked=f"sky130A answers it unchecked: {answer.unchecked.reason}",
    )


def _hot_carriers_unchecked() -> hot_carriers_report_pb2.HotCarriersReport:
    """The hot carrier check's report on sky130A, which answers it
    unchecked, as its action would write it without Ledare's estimates,
    which fill it (`_results` reads sky130A's catalogue unfilled)."""
    answer = signoff_lib.load(pdk_lib.load("sky130A")).hot_carriers
    return hot_carriers_report_pb2.HotCarriersReport(
        cell="toy",
        pdk="sky130A",
        declared=_DECLARED,
        unchecked=f"sky130A answers it unchecked: {answer.unchecked.reason}",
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
            checked=[
                "tap_distance",
                "contact_coverage",
                "redundant_cuts",
                "matched_cuts",
                "device_sizes",
                "mos_capacitor_area",
                "speed_critical_fanout",
                "routing_over_resistors",
            ],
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
                    name="X1/X2",
                    level="moderate",
                    unchecked="its members are instances",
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
            device_count=2,
            declared=_DECLARED,
            no_activity=_NO_ACTIVITY,
            kind=pdk_pb2.VoltageFigures.MODEL_VALIDITY,
            source="SkyWater's ranges",
            conditions=_CONDITIONS,
            supply_v=1.949,
            states=["midway"],
            supplies=[
                terminal(
                    item="core: supply",
                    volts=1.949,
                    limit_v=1.95,
                    ratio=0.99949,
                    sources=["SkyWater's ranges"],
                )
            ],
            terminals=[
                terminal(
                    item="M1: reverse V_DB",
                    quantity="reverse V_DB",
                    sources=["SkyWater's ranges"],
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
                    sources=["SkyWater's ranges"],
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
        preferred_resistor_currents=resistor_currents_report_pb2.ResistorCurrentsReport(
            cell="toy",
            pdk="sky130A",
            declared=_DECLARED,
            kind=pdk_pb2.VoltageFigures.PREFERRED_USE,
            source="SkyWater's res_high_po, its preferred use",
            guideline=True,
            conditions=_CONDITIONS,
            states=["midway"],
        ),
        high_voltage_wells=high_voltage_wells_report_pb2.HighVoltageWellsReport(
            cell="toy",
            pdk="sky130A",
            declared=_DECLARED,
            rule=high_voltage_well_rule_pb2.HighVoltageWellRule(
                well="nwell", above=Quantity(value=1.8, unit="V"), marker="hvi"
            ),
            source="SkyWater's note on hvnwell",
        ),
        # sky130A answers the poly checks' hazards unchecked, unfilled.
        poly_currents=_poly_unchecked("poly_currents"),
        narrow_poly=_poly_unchecked("narrow_poly"),
        hot_carriers=_hot_carriers_unchecked(),
        # The toy block has no diode.
        diode_bias=diode_bias_report_pb2.DiodeBiasReport(
            cell="toy",
            pdk="sky130A",
            declared=_DECLARED,
            rule="AntennaDiode",
            source="SkyWater's antenna rules",
            kind=pdk_pb2.VoltageFigures.MODEL_VALIDITY,
            figures_source="SkyWater's device details",
        ),
        spec=[_spec(spec_report_pb2.SpecReport.SCHEMATIC)],
        postlayout=[_spec(spec_report_pb2.SpecReport.EXTRACTED)],
        # Of a block with no resistor and no port of supply or ground, which
        # no guideline that a spec's limit holds is of.
        circuit=_circuit(ports=()),
    )


def _words(name: str, held: int) -> list[estimated_figure_pb2.EstimatedFigure]:
    """What a report says of sky130A's estimate `name` that its check held,
    a figure each, with how many items: its words, from its library."""
    pdk = pdk_lib.load("sky130A")
    listed = estimates.listed(
        {
            **matching_estimates_listing.ESTIMATES,
            **signoff_estimates_listing.ESTIMATES,
            **voltages_estimates_listing.ESTIMATES,
        }
    )
    (estimate,) = estimates.load(pdk, [name], listed, estimates_pb2.PdkEstimate)
    filled = check_estimates.filled(signoff_lib.load(pdk), [estimate])
    return [fill.words(held) for fill in filled.fills]


def _estimated_reports() -> table.Reports:
    """The toy block's reports on sky130A as its checks write them where
    Ledare's estimates fill what sky130A leaves out: its bodies on its
    rails, its regions' tap contacts and its NMOS's |V_GB| against them,
    all within."""
    reports = _reports()
    signoff = reports.signoff
    assert signoff is not None
    signoff.findings.extend(
        report_pb2.SignoffFinding(
            hazard="tap_contacts",
            item=item,
            value=value,
            limit=3,
            ratio=3 / value,
            unit="%",
            at_least=True,
            source="GF180MCU design manual, 14.3.1 (LU.7)",
            guideline=True,
            estimate="estimated_tap_contacts",
        )
        for item, value in (("n-well of M2", 9.6), ("substrate", 19.3))
    )
    del signoff.checked[:]
    signoff.checked.extend(
        [
            "tap_distance",
            "well_bias",
            "tap_contacts",
            "contact_coverage",
            "redundant_cuts",
            "matched_cuts",
            "device_sizes",
            "mos_capacitor_area",
            "speed_critical_fanout",
            "routing_over_resistors",
        ]
    )
    signoff.estimated.extend(
        _words("estimated_well_bias", 4)
        + _words("estimated_tap_contacts", 2)
        + _words("estimated_mos_capacitor_area", 0)
        + _words("estimated_speed_critical_fanout", 0)
    )
    voltages = reports.voltages
    assert voltages is not None
    (gate_body,) = [f for f in voltages.terminals if f.quantity == "V_GB"]
    gate_body.ClearField("unchecked")
    gate_body.device_class, gate_body.kind = "core", "nmos"
    gate_body.limit_v, gate_body.ratio = 1.95, 1.4 / 1.95
    gate_body.beyond_v = 1.4
    gate_body.estimate = "estimated_gate_body_voltage"
    voltages.estimated.extend(
        e if e.figure == "core: nmos" else _held(e, 0)
        for e in _words("estimated_gate_body_voltage", 1)
    )
    matching = reports.matching
    assert matching is not None
    matching.groups[0].rules.add(
        rule="non-minimum size",
        value=3.33,
        limit=2,
        passed=True,
        estimate="estimated_matched_sizes",
    )
    matching.estimated.extend(_words("estimated_matched_sizes", 1))
    return reports


def _held(
    found: estimated_figure_pb2.EstimatedFigure, held: int
) -> estimated_figure_pb2.EstimatedFigure:
    copy = estimated_figure_pb2.EstimatedFigure()
    copy.CopyFrom(found)
    copy.held = held
    return copy


def _listed(
    known: Sequence[str] = (),
    unchecked: Sequence[str] = (),
    unfinishing: frozenset[str] = frozenset(),
    *,
    unsimulated: Sequence[str] = (),
    estimates: Mapping[str, str] | None = None,
    taken: listing.Taken | None = None,
    transient_figures: Mapping[str, listing.TransientFigure] | None = None,
    diagram: bool = False,
) -> table.Listed:
    """Builds a `table.Listed` from test strings `<check>|<item>|<at_most>|<why>`
    and `<check>|<why>` as extracted `CheckExceptions` entries."""
    entries: dict[str, dict[str, listing.Entry]] = {}
    for line in known:
        check, item, at_most, why = line.split("|", 3)
        entries.setdefault(check, {})[item] = listing.Entry(
            why, float(at_most) if at_most else None
        )
    opted_out: dict[str, str] = {}
    for line in unchecked:
        check, why = line.split("|", 1)
        opted_out[check] = why
    return table.Listed(
        unfinishing=unfinishing,
        unsimulated=unsimulated,
        estimates={} if estimates is None else estimates,
        taken=listing.Taken({}, {}, {}) if taken is None else taken,
        transient_figures={} if transient_figures is None else transient_figures,
        diagram=diagram,
        listed_entries=entries,
        listed_unchecked=opted_out,
    )


def _results(
    reports: table.Reports,
    known: tuple[str, ...] = (),
    unchecked: tuple[str, ...] = (),
    layout: bool = True,
    spec: bool = True,
    transient_figures: tuple[str, ...] = (),
) -> dict[str, table.Line]:
    """The toy block's lines on sky130A, by check, with its own figures for
    its transients there, `--transient-figure` lines."""
    found = table.lines(
        _BLOCK,
        "sky130A",
        signoff_lib.load(pdk_lib.load("sky130A")),
        reports,
        _listed(
            known,
            unchecked,
            _UNFINISHING,
            transient_figures=listing.transient_figures(transient_figures).get(
                "sky130A", {}
            ),
        ),
        layout,
        spec,
    )
    return {line.check: line for line in found}


def _voltage_row(
    report: voltages_report_pb2.VoltagesReport,
    block: str,
    listed: table.Listed,
    part: str = "gate and channel",
) -> table.Line:
    """One of the voltage check's rows, including an Unlisted empty row."""
    return next(
        line
        for line in table.voltages_lines(report, block, listed)
        if line.check == f"Voltages: {part}"
    )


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
    def test_voltage_sources_belong_only_to_their_quantities(self) -> None:
        reports = _estimated_reports()
        assert reports.voltages is not None
        report = reports.voltages
        report.source = "a joined summary that no row should copy"
        report.supplies[0].sources[:] = ["Supply rules"]
        for finding in report.terminals:
            finding.sources[:] = [
                "Junction rules"
                if finding.quantity.startswith("reverse ")
                else "Gate rules"
            ]
        for finding in report.terminals:
            if finding.estimate:
                finding.sources[:] = ["not a PDK figure's source"]
        report.terminals.add(
            item="C1: V_AB",
            quantity="V_AB",
            kind="capacitor",
            device_class="mim",
            volts=1.0,
            limit_v=6.6,
            ratio=1 / 6.6,
            sources=["MIM specifications, 6.2(c)"],
        )
        found = _results(reports)
        for part, source in (
            ("supply", "Supply rules"),
            ("gate and channel", "Gate rules"),
            ("junctions", "Junction rules"),
            ("passives", "MIM specifications, 6.2(c)"),
        ):
            with self.subTest(part=part):
                by = found[f"Voltages: {part}"].by
                self.assertIn(source, by)
                self.assertNotIn(report.source, by)
                self.assertNotIn("not a PDK figure's source", by)
                for other in (
                    "Supply rules",
                    "Gate rules",
                    "Junction rules",
                    "MIM specifications, 6.2(c)",
                ):
                    if other != source:
                        self.assertNotIn(other, by)
                self.assertEqual(
                    "Ledare's rough estimate" in by, part == "gate and channel"
                )

    def test_an_estimate_error_fails_only_its_voltage_row(self) -> None:
        reports = _estimated_reports()
        assert reports.voltages is not None
        listed = _listed(
            taken=listing.Taken(
                {},
                {"estimated_gate_body_voltage": "the block's claim"},
                {"estimated_gate_body_voltage": {"core: nmos": 1.95}},
            )
        )
        found = {
            line.check: line
            for line in table.voltages_lines(reports.voltages, _BLOCK, listed)
            if line.status != table.UNLISTED
        }
        gate = found.pop("Voltages: gate and channel")
        self.assertEqual(gate.status, table.NOT_OK)
        self.assertIn("own figure", gate.result)
        for line in found.values():
            self.assertEqual(line.status, table.OK)
            self.assertNotIn("Fails:", line.result)

    def test_an_estimate_error_shared_by_quantities_appears_once_on_its_row(
        self,
    ) -> None:
        pdk = pdk_lib.load("gf180mcuD")
        listed = estimates.listed(voltages_estimates_listing.ESTIMATES)
        (estimate,) = estimates.load(
            pdk, ["estimated_forward_bias"], listed, estimates_pb2.PdkEstimate
        )
        filled = check_estimates.filled(pdk.descriptor.signoff, [estimate])
        report = voltages_report_pb2.VoltagesReport(
            pdk=pdk.name,
            device_count=1,
            declared=_DECLARED,
            states=["midway"],
            estimated=[
                fill.words(2)
                for fill in filled.of("voltages")
                if (fill.figure, fill.field) == ("core: nmos", "forward_bias")
            ],
        )
        for quantity in ("forward V_SB", "forward V_DB"):
            report.terminals.add(
                item=f"M1: {quantity}",
                kind="nmos",
                device_class="core",
                quantity=quantity,
                limit_v=0.3,
                estimate="estimated_forward_bias",
            )
        line = _voltage_row(
            report,
            _BLOCK,
            _listed(
                taken=listing.Taken(
                    {},
                    {"estimated_forward_bias": "the block's claim"},
                    {"estimated_forward_bias": {"core: nmos": 0.3}},
                )
            ),
            "junctions",
        )
        self.assertEqual(line.status, table.NOT_OK)
        self.assertEqual(
            line.result,
            "Fails: the target gives estimated_forward_bias's own figure of "
            "'core: nmos', 0.3 V, on gf180mcuD: a block overrides an estimate "
            "with a figure of its own, or takes it",
        )

    def test_a_whole_voltage_error_fails_every_applicable_row(self) -> None:
        reports = _reports()
        assert reports.voltages is not None
        report = reports.voltages
        report.error = "the simulation pool failed"
        for name in ("supplies", "terminals", "transients"):
            report.ClearField(name)
        package = circuit_pb2.Package(top="toy")
        module = package.modules.add(name="toy")
        module.netlist.devices.add(name="M1").mosfet.SetInParent()
        module.netlist.devices.add(name="C1").pdk_capacitor.SetInParent()
        found = [
            line
            for line in table.voltages_lines(report, _BLOCK, _listed(), package)
            if line.status != table.UNLISTED
        ]
        self.assertEqual(len(found), 4)
        for line in found:
            self.assertEqual(line.status, table.NOT_OK)
            self.assertEqual(line.result, "Fails: the simulation pool failed")

    def test_unheld_estimate_error_keeps_its_scope_without_measurements(self) -> None:
        reports = _estimated_reports()
        assert reports.voltages is not None
        report = reports.voltages
        report.ClearField("supplies")
        report.ClearField("terminals")
        report.ClearField("declared")
        report.unchecked = "no hooks"
        for estimate in report.estimated:
            estimate.held = 0
        listed = _listed(
            unchecked=("voltages|no hooks",),
            taken=listing.Taken({"estimated_gate_body_voltage": "declined"}, {}, {}),
        )
        found = {
            line.check: line for line in table.voltages_lines(report, _BLOCK, listed)
        }
        self.assertEqual(found["Voltages: gate and channel"].status, table.NOT_OK)
        self.assertEqual(found["Voltages: supply"].status, table.UNCHECKED)
        self.assertEqual(found["Voltages: junctions"].status, table.UNCHECKED)

    def test_a_stale_accepted_item_beside_an_opt_out_fails_its_row_only(self) -> None:
        reports = _reports()
        assert reports.voltages is not None
        report = reports.voltages
        report.ClearField("supplies")
        report.ClearField("terminals")
        report.ClearField("declared")
        report.unchecked = "no hooks"
        listed = _listed(
            known=("voltages|M1: V_GB|1.1|not measured",),
            unchecked=("voltages|no hooks",),
        )
        found = {
            line.check: line for line in table.voltages_lines(report, _BLOCK, listed)
        }
        self.assertEqual(found["Voltages: gate and channel"].status, table.NOT_OK)
        self.assertIn(
            "which the check doesn't measure",
            found["Voltages: gate and channel"].result,
        )
        self.assertEqual(found["Voltages: supply"].status, table.UNCHECKED)
        self.assertEqual(found["Voltages: junctions"].status, table.UNCHECKED)

    def test_voltage_transients_do_not_copy_dc_hooks_or_refusals(self) -> None:
        reports = _reports()
        assert reports.voltages is not None
        report = reports.voltages
        report.activities[:] = ["cycling"]
        report.no_activity = ""
        report.transients.add(
            item="M3: V_DS",
            quantity="V_DS",
            device_class="core",
            kind="nmos",
            volts=2.1,
            limit_v=1.95,
            ratio=2.1 / 1.95,
            beyond_v=2.096,
            over=True,
            time_s=1e-9,
            past=voltages_report_pb2.TimePast(fraction=0.02),
        )
        figure = ("sky130A|core|1.1|0.05|brief excursion",)
        found = _results(reports, transient_figures=figure)
        transient = found["Voltages: transients"]
        self.assertIn("activity cycling", transient.by)
        self.assertNotIn("midway", transient.by)
        self.assertNotIn("cycling", found["Voltages: gate and channel"].by)
        self.assertNotIn("activity", found["Voltages: supply"].by)
        report.no_operating_point = "switching only"
        report.ClearField("terminals")
        report.ClearField("states")
        transient = _results(reports, transient_figures=figure)["Voltages: transients"]
        self.assertNotIn("No DC state", transient.result)

    def test_voltage_override_does_not_relabel_another_class_or_row(self) -> None:
        reports = _estimated_reports()
        assert reports.voltages is not None
        report = reports.voltages
        for estimate in report.estimated:
            if estimate.figure == "core: pmos":
                estimate.held = 1
        report.transients.add(
            item="M3: V_GB",
            quantity="V_GB",
            device_class="core",
            kind="pmos",
            volts=2.0,
            limit_v=1.95,
            ratio=2.0 / 1.95,
            beyond_v=1.996,
            over=True,
            time_s=1e-9,
            estimate="estimated_gate_body_voltage",
            past=voltages_report_pb2.TimePast(fraction=0.02),
        )
        listed = _listed(
            taken=listing.Taken(
                {},
                {"estimated_gate_body_voltage": "NMOS only"},
                {"estimated_gate_body_voltage": {"core: nmos": 2.0}},
            ),
            transient_figures={"core": listing.TransientFigure(1.1, 0.05, "brief")},
        )
        found = {
            line.check: line
            for line in table.voltages_lines(report, _BLOCK, listed)
            if line.status != table.UNLISTED
        }
        gate, transient = (
            found["Voltages: gate and channel"],
            found["Voltages: transients"],
        )
        self.assertIn("against the block's own figure", gate.resting)
        self.assertIn("against Ledare's rough estimate", transient.resting)
        self.assertNotIn("by the block's own figure, in place of Ledare", transient.by)
        self.assertNotIn("NMOS only", transient.result)
        self.assertNotIn("core: nmos", transient.result)
        # A second class on the same quantity row keeps its original basis.
        report.terminals.add(
            item="M4: V_GB",
            quantity="V_GB",
            device_class="core",
            kind="pmos",
            volts=1.4,
            limit_v=1.95,
            ratio=1.4 / 1.95,
            beyond_v=1.4,
            estimate="estimated_gate_body_voltage",
        )
        gate = _voltage_row(report, _BLOCK, listed)
        self.assertIn("against Ledare's rough estimate", gate.resting)
        self.assertIn("against the block's own figure", gate.resting)
        self.assertIn("`core: pmos` by Ledare's rough estimate", gate.by)
        self.assertIn("`core: nmos` by the block's own figure", gate.by)

    def test_voltage_rows_isolate_findings_and_accepted_nodes(self) -> None:
        reports = _reports()
        assert reports.voltages is not None
        for quantity, kind, limit in (
            ("V_DS", "nmos", 1.95),
            ("reverse V_DB", "nmos", 1.95),
            ("V_AB", "capacitor", 5.0),
        ):
            reports.voltages.transients.add(
                item=f"D: {quantity}",
                quantity=quantity,
                kind=kind,
                volts=limit * 1.02,
                limit_v=limit,
                ratio=1.02,
                over=True,
                causes=[
                    voltages_report_pb2.VoltageCause(
                        node="kicked", beyond_v=0.1, volts=2.0
                    )
                ],
            )
        known = ("voltages|kicked: overshoot|1.05|the switched node",)
        found = _results(reports, known=known)
        self.assertEqual(found["Voltages: supply"].status, table.OK)
        self.assertNotIn("Accepts", found["Voltages: supply"].result)
        for part in ("gate and channel", "junctions", "passives"):
            line = found[f"Voltages: {part}"]
            self.assertEqual(line.status, table.NOT_OK)
            self.assertIn("Accepts `kicked: overshoot`", line.result)
        self.assertNotIn("V_AB", found["Voltages: gate and channel"].by)
        self.assertNotIn("transients", " ".join(found))
        # Removing the acceptance fails only rows that hold its quantities.
        failing = _results(reports)
        self.assertEqual(failing["Voltages: supply"].status, table.OK)
        for part in ("gate and channel", "junctions", "passives"):
            self.assertTrue(failing[f"Voltages: {part}"].result.startswith("Fails: "))

    def test_empty_voltage_rows_are_absent(self) -> None:
        reports = _reports()
        found = _results(reports)
        self.assertNotIn("Voltages: passives", found)
        self.assertNotIn("Voltages: transients", found)
        assert reports.voltages is not None
        reports.voltages.ClearField("supplies")
        reports.voltages.ClearField("terminals")
        reports.voltages.device_count = 0
        self.assertFalse(
            any(name.startswith("Voltages:") for name in _results(reports))
        )

    def test_voltage_opt_out_uses_the_circuit_inventory(self) -> None:
        package = circuit_pb2.Package(top="parent")
        parent = package.modules.add(name="parent")
        parent.netlist.instances.add(name="X1", module="child")
        child = package.modules.add(name="child")
        child.netlist.devices.add(name="C1").pdk_capacitor.SetInParent()
        report = voltages_report_pb2.VoltagesReport(
            cell="parent", device_count=1, unchecked="no spec"
        )
        listed = _listed(unchecked=("voltages|no spec yet",))
        found = [
            line
            for line in table.voltages_lines(report, _BLOCK, listed, package)
            if line.status != table.UNLISTED
        ]
        self.assertEqual(
            [line.check for line in found], ["Voltages: supply", "Voltages: passives"]
        )
        for line in found:
            self.assertEqual(line.status, table.UNCHECKED)
            self.assertIn("as its exceptions file lists: no spec yet", line.result)
        # Adding a transistor makes its two terminal rows applicable too.
        child.netlist.devices.add(name="M1").mosfet.SetInParent()
        found = [
            line
            for line in table.voltages_lines(report, _BLOCK, listed, package)
            if line.status != table.UNLISTED
        ]
        self.assertEqual(len(found), 4)
        self.assertTrue(all(line.status == table.UNCHECKED for line in found))

    def test_voltage_rendering_does_not_mutate_its_report(self) -> None:
        reports = _estimated_reports()
        assert reports.voltages is not None
        before = reports.voltages.SerializeToString()
        listed = _listed(
            taken=listing.Taken(
                {},
                {"estimated_gate_body_voltage": "the block's figure"},
                {"estimated_gate_body_voltage": {"core: nmos": 2.0}},
            )
        )
        first = table.voltages_lines(reports.voltages, _BLOCK, listed)
        self.assertEqual(first, table.voltages_lines(reports.voltages, _BLOCK, listed))
        self.assertEqual(before, reports.voltages.SerializeToString())

    def test_voltage_estimates_are_counted_on_each_row_that_holds_them(self) -> None:
        reports = _estimated_reports()
        assert reports.voltages is not None
        finding = reports.voltages.transients.add()
        finding.CopyFrom(
            next(f for f in reports.voltages.terminals if f.quantity == "V_GB")
        )
        finding.volts, finding.beyond_v, finding.ratio = 2.1, 2.096, 2.1 / 1.95
        finding.over, finding.time_s = True, 1e-9
        finding.past.fraction = 0.02
        listed = _listed(
            transient_figures={
                "core": listing.TransientFigure(1.1, 0.05, "the block's claim")
            }
        )
        found = [
            line
            for line in table.voltages_lines(reports.voltages, _BLOCK, listed)
            if line.status != table.UNLISTED
        ]
        self.assertEqual(
            sum("against Ledare's rough estimate" in line.resting for line in found), 2
        )
        self.assertIn(
            "2 against Ledare's estimates, 1 with transients against "
            "the block's own figure",
            table.heading("a process", found),
        )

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
                "Voltages: supply",
                "Voltages: gate and channel",
                "Voltages: junctions",
                "Resistor currents",
                "Preferred resistor currents",
                "High-voltage wells",
                "Electromigration",
                "Contact coverage",
                "Redundant cuts",
                "Matched cuts",
                "Device sizes",
                "Diode bias",
                "Routing over resistors",
                "Spec",
                # Not the well bias, the tap contacts, the aging, the
                # stress migration, the density gradients, the self-heating
                # or the substrate injection, which sky130A answers
                # unchecked: Unlisted. Nor the chip's, which the
                # introduction names.
            ],
        )
        # DRC lists both configured rule decks; antenna names own's outputs.
        self.assertEqual(
            found["DRC"],
            table.Line(
                "DRC",
                "KLayout's `sky130A_mr.drc` with `feol=true` and `beol=true`; "
                "the DRC package's `own.drc`",
                f"No violations. {_DENSITY}",
                table.OK,
            ),
        )
        self.assertEqual(
            found["Antenna"].by,
            "the DRC package's `own.drc`, by the 13 of its rules that report the hazard",
        )
        self.assertEqual(
            found["Matching"].result,
            f"Every rule met. `X1/X2` not checked: its members are instances. {_SIZES}",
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
            "SkyWater's periphery rules, licon.12 and li.2, a guideline; "
            "for electrical performance (the DRC package's reading)",
        )
        # Every item at the worst ratio, to two significant figures, by
        # name; the quantities that no figure holds, with the PDK's reason;
        # and what the spec refuses, with its reason.
        self.assertEqual(
            found["Voltages: gate and channel"].result,
            "Worst 0.46 of 1.95 V, `M2: V_GS`. `V_GB` "
            'unchecked: SkyWater\'s ranges give none. No activity: "biased at DC", '
            "as the spec says",
        )
        self.assertIn(
            "(model validity, not limits for a device's life)",
            found["Voltages: gate and channel"].by,
        )
        # Mirror images that the solver doesn't put exactly level.
        self.assertEqual(
            found["Electromigration"].result,
            "Worst 0.88 of its limit, `outn: via2` and `outp: via2`. `li` unchecked: "
            'no source limits it. No activity: "biased at DC", as the spec says',
        )
        self.assertEqual(found["Resistor currents"].result, "No resistors")
        self.assertEqual(found["Preferred resistor currents"].result, "No resistors")
        self.assertEqual(found["High-voltage wells"].result, "No `nwell`")
        self.assertEqual(
            found["Spec"].result, "Its expectation met, before and after layout"
        )

    def test_each_line_is_rated(self) -> None:
        """OK where its check identified no issue, also where it checked part
        of what the line names (the voltages without `V_GB`, the matching
        without the resistors' group); Not OK where it identified one, also
        one that the block accepts; Unchecked where the block leaves it
        unchecked (decided by the user, 2026-10-30); and Unlisted where the
        PDK doesn't support checking it in the block, which the table
        doesn't list (decided by the user, 2026-10-31); and no line of the
        chip's."""
        statuses = {check: line.status for check, line in _results(_reports()).items()}
        self.assertEqual({status for check, status in statuses.items()}, {table.OK})
        for check in (
            "DRC",
            "LVS",
            "Matching",
            "Voltages: gate and channel",
            "Tap distance",
            "Redundant cuts",
            "Matched cuts",
            "Spec",
        ):
            self.assertEqual(statuses[check], table.OK, check)
        for check in ("Well bias", "Aging", "The chip's"):
            self.assertNotIn(check, statuses)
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

    def test_guidelines_rate_not_followed_while_rules_stay_not_ok(self) -> None:
        """In `lines()`, both declined and undeclined/failing guideline
        findings are rated Not followed, while rule findings stay Not OK."""
        reports = _reports()
        reports.drc = _drc(
            verification_pb2.DrcRule(name="M1.1", description="M1.1", violations=1)
        )
        assert reports.signoff is not None
        reports.signoff.stated.add(item="vdd: via1", cuts=2, why="room")
        reports.signoff.findings.add(
            hazard="matched_cuts",
            item="M1: mcon",
            value=0.05,
            limit=0.12,
            ratio=0.12 / 0.05,
            unit="um",
            at_least=True,
            may_equal=True,
            guideline=True,
        )
        # Accepted rule (DRC), declined guideline (Redundant cuts), and
        # undeclined/failing guideline (Matched cuts).
        found = _results(
            reports,
            known=("drc|M1.1||a stub", "redundant_cuts|vdd: via1|2|room"),
        )
        self.assertEqual(
            (found["DRC"].basis, found["DRC"].status), ("rule", table.NOT_OK)
        )
        self.assertEqual(
            (found["Redundant cuts"].basis, found["Redundant cuts"].status),
            ("guideline", table.NOT_FOLLOWED),
        )
        self.assertEqual(
            (found["Matched cuts"].basis, found["Matched cuts"].status),
            ("guideline", table.NOT_FOLLOWED),
        )
        self.assertTrue(found["Matched cuts"].result.startswith("Fails: "))
        # Unaccepted/failing rule (DRC) and undeclined/failing guideline
        # (Redundant cuts).
        unlisted = _results(reports)
        self.assertEqual(unlisted["DRC"].status, table.NOT_OK)
        self.assertEqual(unlisted["Redundant cuts"].status, table.NOT_FOLLOWED)
        self.assertEqual(unlisted["Matched cuts"].status, table.NOT_FOLLOWED)

    def test_matched_cuts_without_a_matched_device_say_so(self) -> None:
        """The matched cuts' check finds the nearest item where none falls
        short, so no finding means no matched device, which its line says;
        another check's says that none falls short."""

        def line(
            hazard: str, answer: pdk_pb2.MatchedCuts | signoff_pb2.RedundantCuts
        ) -> table.Line:
            found = report_pb2.SignoffReport(
                cell="toy", pdk="gf180mcuD", checked=[hazard]
            )
            return table.signoff_line(
                hazard, answer, found, _listed((), (), _UNFINISHING)
            )

        answers = signoff_lib.load(pdk_lib.load("gf180mcuD"))
        none = line("matched_cuts", answers.matched_cuts)
        self.assertEqual((none.result, none.status), ("No matched devices", table.OK))
        cuts = line("redundant_cuts", answers.redundant_cuts)
        self.assertEqual(cuts.result, "None falls short")

    def test_matched_cuts_that_a_block_declines_read_accepted(self) -> None:
        """A block that states its matched devices' least enclosures declines
        the matched cuts' guideline there: its line is Not OK, and accepts
        each statement's cuts that fall short, how many of how many devices,
        with its reason, a placed block's with its path; beside a finding of
        the others' cuts, after it."""
        answer = signoff_lib.load(pdk_lib.load("sky130A")).matched_cuts
        found = report_pb2.SignoffReport(
            cell="toy", pdk="sky130A", checked=["matched_cuts"]
        )
        found.stated_matched_cuts.add(devices=["M1", "M2"], cuts=12, why="a test's")
        found.stated_matched_cuts.add(
            path="X1", devices=["X1:M1", "X1:M2"], cuts=4, why="a child's"
        )
        accepts = (
            "Accepts no_matched_enclosures (12 cuts of 2 devices): a test's. "
            "Accepts no_matched_enclosures of X1 (4 cuts of 2 devices): a child's"
        )
        listed = _listed((), (), _UNFINISHING)
        alone = table.signoff_line("matched_cuts", answer, found, listed)
        self.assertEqual((alone.result, alone.status), (accepts, table.NOT_OK))
        found.findings.add(
            hazard="matched_cuts",
            item="M3: mcon",
            value=0.12,
            limit=0.12,
            ratio=1,
            unit="um",
            at_least=True,
            may_equal=True,
        )
        beside = table.signoff_line("matched_cuts", answer, found, listed)
        self.assertEqual(beside.status, table.NOT_OK)
        self.assertTrue(beside.result.endswith(accepts), beside.result)

    def test_the_mos_capacitors_line_names_their_area(self) -> None:
        """The MOS capacitors' line, by its title: where the circuit has no
        MOSFET wired as a capacitor, its finding is none, which it says; and
        their gate area against Ledare's figure in µm², by its one item."""
        answer = table.answers_of(pdk_lib.load("gf180mcuD")).mos_capacitor_area
        found = report_pb2.SignoffReport(
            cell="toy", pdk="gf180mcuD", checked=["mos_capacitor_area"]
        )
        none = table.signoff_line(
            "mos_capacitor_area", answer, found, _listed((), (), _UNFINISHING)
        )
        self.assertEqual(
            (none.check, none.result, none.status),
            ("MOS capacitors' gate area", "No MOSFET wired as a capacitor", table.OK),
        )
        found.findings.add(
            hazard="mos_capacitor_area",
            item="MOS capacitors",
            value=11_000,
            limit=10_000,
            ratio=1.1,
            unit="um^2",
        )
        known = ("mos_capacitor_area|MOS capacitors|1.2|a test's",)
        short = table.signoff_line(
            "mos_capacitor_area", answer, found, _listed(known, (), _UNFINISHING)
        )
        self.assertEqual(short.status, table.NOT_OK)
        self.assertIn("Worst 1.1 of 10000 µm², `MOS capacitors`", short.result)

    def test_the_speed_critical_fanout_line_names_each_stated_net(self) -> None:
        """The speed-critical fanout's line, by its title: where the block
        states no net speed-critical, it has no stated net to check, OK,
        which it says, as a block without a matched group leaves the
        matching test nothing; a stated net within the figure is OK too, by its ratio; and
        one over it is Not OK, failing where the block doesn't decline it
        and, declined (`guideline_declines`, which reaches the table as its
        `--known` lines), with the block's reason, in the Guidelines part."""
        answer = table.answers_of(pdk_lib.load("gf180mcuD")).speed_critical_fanout
        found = report_pb2.SignoffReport(
            cell="toy", pdk="gf180mcuD", checked=["speed_critical_fanout"]
        )
        listed = _listed((), (), _UNFINISHING)
        none = table.signoff_line("speed_critical_fanout", answer, found, listed)
        self.assertEqual(
            (none.check, none.result, none.status),
            ("Speed-critical fanout", "No net stated speed-critical", table.OK),
        )
        self.assertIn("GF180MCU design manual, 14.1.4.1 c", none.by)

        def stated(count: int) -> report_pb2.SignoffReport:
            report = report_pb2.SignoffReport()
            report.CopyFrom(found)
            report.findings.add(
                hazard="speed_critical_fanout",
                item="clk",
                value=count,
                limit=10,
                ratio=count / 10,
                unit="devices",
                guideline=True,
            )
            return report

        within = table.signoff_line("speed_critical_fanout", answer, stated(5), listed)
        self.assertEqual(
            (within.result, within.status),
            ("Worst 0.50 of 10 devices, `clk`", table.OK),
        )
        unlisted = table.signoff_line(
            "speed_critical_fanout", answer, stated(11), listed
        )
        self.assertEqual(unlisted.status, table.NOT_OK)
        self.assertIn("clk: 11.000 devices, 1.10 of 10 devices", unlisted.result)
        known = ("speed_critical_fanout|clk|1.1|a test's decline",)
        declined = table.signoff_line(
            "speed_critical_fanout",
            answer,
            stated(11),
            _listed(known, (), _UNFINISHING),
        )
        self.assertEqual(declined.status, table.NOT_OK)
        self.assertIn("Worst 1.1 of 10 devices, `clk`", declined.result)
        self.assertIn("a test's decline", declined.result)

    def test_the_guard_rings_line_is_rated_by_its_rings_findings(self) -> None:
        """The guard rings' line, by its title and its rules: OK where no
        stated ring falls short; Not OK where a ring has room beside it,
        failing where the block doesn't decline it and, declined, with the
        block's reason; sky130A answers it unchecked."""
        answer = table.answers_of(pdk_lib.load("gf180mcuD")).guard_rings
        found = report_pb2.SignoffReport(
            cell="toy", pdk="gf180mcuD", checked=["guard_rings"]
        )
        listed = _listed((), (), _UNFINISHING)
        none = table.signoff_line("guard_rings", answer, found, listed)
        self.assertEqual(
            (none.check, none.result, none.status),
            ("Guard rings", "None falls short", table.OK),
        )
        self.assertIn("14.3.4 items 4 and 5", none.by)
        room = report_pb2.SignoffReport()
        room.CopyFrom(found)
        room.findings.add(
            hazard="guard_rings",
            item="guard: top room",
            guideline=True,
            context="the cell leaves room within its top side",
        )
        unlisted = table.signoff_line("guard_rings", answer, room, listed)
        self.assertEqual(unlisted.status, table.NOT_OK)
        self.assertIn("guard: top room", unlisted.result)
        known = ("guard_rings|guard: top room||a test's decline",)
        declined = table.signoff_line(
            "guard_rings", answer, room, _listed(known, (), _UNFINISHING)
        )
        self.assertEqual(declined.status, table.NOT_OK)
        self.assertIn("a test's decline", declined.result)
        sky = table.answers_of(pdk_lib.load("sky130A")).guard_rings
        self.assertEqual(sky.WhichOneof("answer"), "unchecked")

    def test_stated_single_cuts_are_accepted_shortfalls(self) -> None:
        """A single cut on a net that the block states keeps single cuts is
        a connection by one cut that the block accepts, with its reason:
        Not OK, as an accepted shortfall is, its result saying what it
        accepts, each item with how many single cuts it has, a sentence a
        reason (decisions/verification.md, "A line of the sign-off table is
        rated OK, Not OK, ...")."""
        answer = signoff_lib.load(pdk_lib.load("gf180mcuD")).redundant_cuts
        found = report_pb2.SignoffReport(
            cell="toy",
            pdk="gf180mcuD",
            checked=["redundant_cuts"],
            stated=[
                report_pb2.StatedSingleCuts(item="vdd: via2", cuts=2, why="room"),
                report_pb2.StatedSingleCuts(item="out: via1", cuts=1, why="coupling"),
                report_pb2.StatedSingleCuts(item="vdd: via1", cuts=3, why="room"),
            ],
        )
        cuts = table.signoff_line(
            "redundant_cuts",
            answer,
            found,
            _listed(
                tuple(
                    f"redundant_cuts|{s.item}|{s.cuts}|{s.why}" for s in found.stated
                ),
                (),
                _UNFINISHING,
            ),
        )
        self.assertEqual(
            cuts.result,
            "Every other connection holds two cuts. Accepts `out: via1` (1): "
            "coupling. Accepts `vdd: via1` (3) and `vdd: via2` (2): room",
        )
        self.assertEqual(cuts.status, table.NOT_OK)

    def test_a_diagrams_single_cuts_take_their_reasons_from_the_exceptions_file(
        self,
    ) -> None:
        """A block on a stick diagram states its single cuts there without
        a reason, which its exceptions file's entry for each item gives
        (decisions/routing.md, "A stick diagram states cuts in the
        forms of today's statements, ..."): the line gives the entries'
        reasons, a sentence each, never the statement's, which only says
        where the reason is. A block on a picture keeps its statement's."""
        answer = signoff_lib.load(pdk_lib.load("gf180mcuD")).redundant_cuts
        given = (
            "the block's stick diagram states it; "
            "the block's exceptions file gives the reason"
        )
        found = report_pb2.SignoffReport(
            cell="toy",
            pdk="gf180mcuD",
            checked=["redundant_cuts"],
            stated=[
                report_pb2.StatedSingleCuts(item="d: via1", cuts=1, why=given),
                report_pb2.StatedSingleCuts(item="s: via1", cuts=2, why=given),
                report_pb2.StatedSingleCuts(item="d: contact", cuts=1, why=given),
            ],
        )
        known = (
            "redundant_cuts|d: contact|1|narrow",
            "redundant_cuts|d: via1|1|narrow",
            "redundant_cuts|s: via1|2|the rail's landing",
        )
        for diagram, result in (
            (
                True,
                "Every other connection holds two cuts. Accepts `d: contact` (1) "
                "and `d: via1` (1): narrow. Accepts `s: via1` (2): the rail's "
                "landing",
            ),
            (
                False,
                "Every other connection holds two cuts. Accepts `d: contact` "
                f"(1), `d: via1` (1) and `s: via1` (2): {given}",
            ),
        ):
            with self.subTest(diagram=diagram):
                cuts = table.signoff_line(
                    "redundant_cuts",
                    answer,
                    found,
                    _listed(known, (), _UNFINISHING, diagram=diagram),
                )
                self.assertEqual(cuts.result, result)
                self.assertEqual(cuts.status, table.NOT_OK)

    def test_single_cuts_stated_at_vias_name_each_via(self) -> None:
        """Single cuts that a statement accepts at the vias that it names
        (`at`): each item with how many and its vias, a sentence a
        reason, as statements of one net's vias may give reasons of their
        own."""
        answer = signoff_lib.load(pdk_lib.load("gf180mcuD")).redundant_cuts
        found = report_pb2.SignoffReport(
            cell="toy",
            pdk="gf180mcuD",
            checked=["redundant_cuts"],
            stated=[
                report_pb2.StatedSingleCuts(
                    item="f1: via1", cuts=2, why="pins", at=["via.E.f1", "via.W.f1"]
                ),
                report_pb2.StatedSingleCuts(
                    item="f1: via2", cuts=1, why="contradict", at=["via.E.f1+1"]
                ),
                report_pb2.StatedSingleCuts(item="vss: mcon", cuts=2, why="room"),
            ],
        )
        cuts = table.signoff_line(
            "redundant_cuts",
            answer,
            found,
            _listed(
                tuple(
                    f"redundant_cuts|{s.item}|{s.cuts}|{s.why}" for s in found.stated
                ),
                (),
                _UNFINISHING,
            ),
        )
        self.assertEqual(
            cuts.result,
            "Every other connection holds two cuts. Accepts `f1: via1` (2, at "
            "`via.E.f1` and `via.W.f1`): pins. Accepts `f1: via2` (1, at "
            "`via.E.f1+1`): contradict. Accepts `vss: mcon` (2): room",
        )
        self.assertEqual(cuts.status, table.NOT_OK)

    def test_stated_single_cut_count_requires_a_guideline_pin(self) -> None:
        answer = signoff_lib.load(pdk_lib.load("gf180mcuD")).redundant_cuts
        found = report_pb2.SignoffReport(
            cell="toy",
            pdk="gf180mcuD",
            checked=["redundant_cuts"],
            stated=[report_pb2.StatedSingleCuts(item="vdd: via1", cuts=2, why="room")],
        )
        unlisted = table.signoff_line("redundant_cuts", answer, found, _listed())
        self.assertIn(
            "decline them with that count in the target's exceptions file: "
            'guideline_decline { check: "redundant_cuts" pdk: "gf180mcuD" '
            'target: "<target>" why: "<why>" '
            'item { name: "vdd: via1" at_most: 2 } }',
            unlisted.result,
        )
        changed = table.signoff_line(
            "redundant_cuts",
            answer,
            found,
            _listed(("redundant_cuts|vdd: via1|1|room",)),
        )
        self.assertIn("not the 1", changed.result)

    def test_a_least_reads_as_the_value_s_ratio_to_it(self) -> None:
        """A figure that is the least that a value may be, GF180MCU's LU.7:
        the worst value's ratio to it, below 1 where it falls short, and the
        items at it."""
        answer = signoff_lib.load(pdk_lib.load("gf180mcuD")).tap_contacts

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
                "tap_contacts", answer, found, _listed(known, (), _UNFINISHING)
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
        omissions = signoff_lib.load(pdk_lib.load("gf180mcuD")).left_out.matching
        matching = _reports().matching
        assert matching is not None
        found = table.matching_line(matching, _listed((), (), _UNFINISHING), omissions)
        self.assertEqual(found.status, table.OK)
        self.assertIn(
            "MP.3, MP.4, MP.7, MP.8 and MP.10 state no threshold", found.result
        )
        self.assertNotIn("MP.9", found.result)
        self.assertIn("MP.6 states no threshold", found.result)
        self.assertNotIn("Non-minimum size", found.result)
        # sky130A answers the non-minimum size unchecked, which the line
        # says as what the rules leave out.
        sky130 = table.matching_left_out(signoff_lib.load(pdk_lib.load("sky130A")))
        self.assertIn(
            _SIZES,
            table.matching_line(matching, _listed((), (), _UNFINISHING), sky130).result,
        )

    def test_a_group_without_some_intents_is_named_so(self) -> None:
        """The matching line names a group that is a preset less some of
        its intents as the report labels it, "minimal without same well",
        not "custom"."""
        report = verification_pb2.MatchingReport(
            cell="toy",
            pdk="sky130A",
            groups=[
                verification_pb2.MatchingGroup(
                    name="M5/M7/M8",
                    level="minimal without same well",
                    meets="minimal without same well",
                    rules=[
                        verification_pb2.MatchingRule(rule="unit devices", passed=True)
                    ],
                )
            ],
        )
        found = table.matching_line(report, _listed((), (), _UNFINISHING))
        self.assertEqual(
            found.by, "The geometric intents of `M5/M7/M8` (minimal without same well)"
        )
        self.assertEqual(found.status, table.OK)

    def test_a_waiver_of_the_keep_off_is_named_with_its_reason(self) -> None:
        """A group over whose gates the block allows other nets' conductors
        (`allow_unrelated_conductors`) is named on the matching line with
        its reason, as the redundant cuts' line names single cuts'."""
        report = verification_pb2.MatchingReport(
            cell="toy",
            pdk="gf180mcuD",
            groups=[
                verification_pb2.MatchingGroup(
                    name="M1/M2",
                    level="precise",
                    meets="precise",
                    rules=[
                        verification_pb2.MatchingRule(
                            rule="no unrelated conductors", passed=True
                        )
                    ],
                    waivers=[
                        verification_pb2.MatchingWaiver(
                            why="the straps stand over the axis"
                        )
                    ],
                )
            ],
        )
        found = table.matching_line(report, _listed((), (), _UNFINISHING))
        self.assertIn(
            "Allows unrelated conductors over or under `M1/M2`: the straps stand "
            "over the axis",
            found.result,
        )
        # Each drawing's waiver covers its own drawing's conductors alone,
        # named with their share: the cell's own straps, a subcell's
        # columns; another drawing's, which waives nothing, are named as
        # what no waiver covers.
        group = report.groups[0]
        group.waivers.add(drawing="first", why="its columns")
        group.rules[0].crossings.extend(
            verification_pb2.MatchingCrossing(drawing=drawing, percent=percent)
            for drawing, percent in (("", 0.6), ("X3", 0.1), ("first", 0.25))
        )
        found = table.matching_line(report, _listed((), (), _UNFINISHING))
        for words in (
            "Allows unrelated conductors over or under `M1/M2` (0.6 % of a "
            "member's area): the straps stand over the axis",
            "Allows unrelated conductors over or under `M1/M2` in `first`'s own "
            "drawing (0.25 % of a member's area): its columns",
            "Unrelated conductors over or under `M1/M2` in `X3`'s own drawing "
            "(0.1 % of a member's area), which no waiver covers",
        ):
            self.assertIn(words, found.result)

    def test_a_parents_waiver_of_a_placed_blocks_group_is_its_own(self) -> None:
        """A placed block's group, X1's, which the parent waives by its
        members' paths for its own routing, and a subcell of the parent's,
        `core`, for its own: each waiver is named in its drawing, the
        parent's in the cell's own drawing, as the group is X1's; and X1's
        own conductors over it, which the parent's waiver doesn't cover, as
        what no waiver covers."""
        report = verification_pb2.MatchingReport(
            cell="parent",
            pdk="gf180mcuD",
            groups=[
                verification_pb2.MatchingGroup(
                    name="X1:M1/M2",
                    level="precise",
                    meets="precise",
                    rules=[
                        verification_pb2.MatchingRule(
                            rule="no unrelated conductors",
                            passed=True,
                            crossings=[
                                verification_pb2.MatchingCrossing(percent=0.4),
                                verification_pb2.MatchingCrossing(
                                    drawing="X1", percent=0.2
                                ),
                                verification_pb2.MatchingCrossing(
                                    drawing="core", percent=0.3
                                ),
                            ],
                        )
                    ],
                    waivers=[
                        verification_pb2.MatchingWaiver(
                            why="the parent's column crosses the pair"
                        ),
                        verification_pb2.MatchingWaiver(
                            drawing="core", why="core's column"
                        ),
                    ],
                )
            ],
        )
        found = table.matching_line(report, _listed((), (), _UNFINISHING))
        for words in (
            "Allows unrelated conductors over or under `X1:M1/M2` in the cell's "
            "own drawing (0.4 % of a member's area): the parent's column crosses "
            "the pair",
            "Allows unrelated conductors over or under `X1:M1/M2` in `core`'s own "
            "drawing (0.3 % of a member's area): core's column",
            "Unrelated conductors over or under `X1:M1/M2` in `X1`'s own drawing "
            "(0.2 % of a member's area), which no waiver covers",
        ):
            self.assertIn(words, found.result)

    def test_a_same_well_shortfall_goes_to_its_pdks_line(self) -> None:
        """The same well is a guideline of gf180mcuD's, MP.13, which its
        sign-off file names: a group that falls short of it fails the
        Matching guidance line, and the Matching line, of the rules, stays
        OK. sky130A has no MP.13, and the rule holds there by intent, on
        its Matching line."""
        for pdk, failing, status, passing in (
            ("gf180mcuD", "Matching guidance", table.NOT_FOLLOWED, "Matching"),
            ("sky130A", "Matching", table.NOT_OK, None),
        ):
            with self.subTest(pdk=pdk):
                report = verification_pb2.MatchingReport(
                    cell="toy",
                    pdk=pdk,
                    groups=[
                        verification_pb2.MatchingGroup(
                            name="R1/R2",
                            level="minimal",
                            rules=[
                                verification_pb2.MatchingRule(
                                    rule="unit devices", passed=True
                                ),
                                verification_pb2.MatchingRule(
                                    rule="same well", passed=False
                                ),
                            ],
                        )
                    ],
                )
                lines = {
                    line.check: line
                    for line in table._matching_basis_lines(
                        report,
                        signoff_lib.load(pdk_lib.load(pdk)),
                        _listed((), (), _UNFINISHING),
                    )
                }
                self.assertEqual(lines[failing].status, status)
                self.assertIn("R1/R2: same well falls short", lines[failing].result)
                if passing is not None:
                    self.assertEqual(lines[passing].status, table.OK)
                    self.assertNotIn("same well", lines[passing].result)

    def test_a_failing_rule_keeps_its_drawings_shares(self) -> None:
        """A group that falls short of no unrelated conductors, which the
        block doesn't list, fails the line, which still names each
        drawing's share: the subcell's under its waiver, and the cell's own
        strap's, which falls short, as what no waiver covers."""
        report = verification_pb2.MatchingReport(
            cell="toy",
            pdk="gf180mcuD",
            groups=[
                verification_pb2.MatchingGroup(
                    name="M1/M2",
                    level="precise",
                    rules=[
                        verification_pb2.MatchingRule(
                            rule="no unrelated conductors",
                            value=60.5,
                            limit=1.0,
                            unit="%",
                            passed=False,
                            crossings=[
                                verification_pb2.MatchingCrossing(percent=60.0),
                                verification_pb2.MatchingCrossing(
                                    drawing="first", percent=0.5
                                ),
                            ],
                        )
                    ],
                    waivers=[
                        verification_pb2.MatchingWaiver(
                            drawing="first", why="its columns"
                        )
                    ],
                )
            ],
        )
        found = table.matching_line(report, _listed((), (), _UNFINISHING))
        self.assertEqual(found.status, table.NOT_OK)
        self.assertTrue(found.result.startswith("Fails: "), found.result)
        for words in (
            "Allows unrelated conductors over or under `M1/M2` in `first`'s own "
            "drawing (0.5 % of a member's area): its columns",
            "Unrelated conductors over or under `M1/M2` in the cell's own drawing "
            "(60 % of a member's area), which no waiver covers",
        ):
            self.assertIn(words, found.result)

    def test_a_waiver_is_named_on_its_rules_line_alone(self) -> None:
        """gf180mcuD's matching guidelines have a line of their own; a
        waiver of the keep-off goes with no unrelated conductors, the rule
        that it waives, on the Matching line with its drawing's share, and
        not again on the guidance line."""
        report = verification_pb2.MatchingReport(
            cell="toy",
            pdk="gf180mcuD",
            groups=[
                verification_pb2.MatchingGroup(
                    name="M1/M2",
                    level="precise",
                    rules=[
                        verification_pb2.MatchingRule(
                            rule="no unrelated conductors",
                            passed=True,
                            crossings=[verification_pb2.MatchingCrossing(percent=0.6)],
                        ),
                        verification_pb2.MatchingRule(rule="same well", passed=True),
                    ],
                    waivers=[verification_pb2.MatchingWaiver(why="its straps")],
                )
            ],
        )
        lines = {
            line.check: line.result
            for line in table._matching_basis_lines(
                report,
                signoff_lib.load(pdk_lib.load("gf180mcuD")),
                _listed((), (), _UNFINISHING),
            )
        }
        self.assertIn(
            "Allows unrelated conductors over or under `M1/M2` (0.6 % of a "
            "member's area): its straps",
            lines["Matching"],
        )
        self.assertNotIn("Allows unrelated conductors", lines["Matching guidance"])

    def test_the_non_minimum_size_names_its_source_and_a_guideline(self) -> None:
        """gf180mcuD's matching line names the source of the multiple that
        the non-minimum size holds, and that it states it as a guideline, as
        every guideline's line says (decision 5); an answer that isn't one
        says no such thing."""
        answers = signoff_pb2.Signoff()
        answers.CopyFrom(signoff_lib.load(pdk_lib.load("gf180mcuD")))
        matching = _reports().matching
        assert matching is not None

        def line() -> str:
            return table.matching_line(
                matching,
                _listed((), (), _UNFINISHING),
                table.matching_left_out(answers),
            ).result

        self.assertIn(
            "Non-minimum size holds 2 times each class's least L and W, from "
            "GF180MCU design manual, 10.6.2 (MP.9), a guideline",
            line(),
        )
        answers.matching.sizes.guideline = False
        self.assertIn("10.6.2 (MP.9)", line())
        self.assertNotIn("(MP.9), a guideline", line())
        # Where no group is checked, the rules hold nothing, and the line
        # says nothing of them.
        empty = table.matching_line(
            verification_pb2.MatchingReport(cell="toy", pdk="gf180mcuD"),
            _listed((), (), _UNFINISHING),
            table.matching_left_out(answers),
        )
        self.assertEqual(empty.result, "No matched group")

    def test_a_heading_counts_each_rating(self) -> None:
        """The block's ratings, in the user's order, then, after a
        semicolon, what Ledare can't check yet, each only where a line is of
        it (decided by the user, 2026-10-30 and 2026-11-22), and no count of
        what isn't listed (2026-10-31); estimate counts stay inside OK,
        Not OK and Not followed."""

        def heading(*statuses: str) -> str:
            return table.heading(
                "gf180mcuD", [table.Line("DRC", "", "", s) for s in statuses]
            )

        ok, unchecked, not_ok, not_followed, unsupported = (
            table.OK,
            table.UNCHECKED,
            table.NOT_OK,
            table.NOT_FOLLOWED,
            table.UNSUPPORTED,
        )
        for statuses, text in (
            (
                (ok, ok, unchecked, not_ok, unsupported, unsupported),
                "2 OK, 1 Unchecked, 1 Not OK; 2 Unsupported",
            ),
            (
                (ok, ok, unchecked, not_followed, unsupported),
                "2 OK, 1 Unchecked, 1 Not followed; 1 Unsupported",
            ),
            # A count of 0 isn't listed.
            ((ok, not_ok, unsupported), "1 OK, 1 Not OK; 1 Unsupported"),
            ((unchecked, unsupported), "1 Unchecked; 1 Unsupported"),
            # None Unsupported: no semicolon.
            ((not_ok, ok), "1 OK, 1 Not OK"),
            ((not_followed, ok, not_followed), "1 OK, 2 Not followed"),
            ((unchecked, unchecked), "2 Unchecked"),
            # What the table doesn't list isn't counted.
            ((ok, table.UNLISTED), "1 OK"),
        ):
            with self.subTest(text=text):
                self.assertEqual(heading(*statuses), f"## gf180mcuD: {text}")
        self.assertEqual(
            table.heading(
                "sky130A",
                [
                    table.Line("Tap contacts", "", "", ok, basis="guideline"),
                    table.Line(
                        "Hot carriers",
                        "",
                        "",
                        not_followed,
                        "against Ledare's rough estimate",
                        basis="guideline",
                    ),
                    table.Line(
                        "Matched pair size",
                        "",
                        "",
                        not_followed,
                        "non-minimum size against Ledare's rough estimate",
                        basis="guideline",
                    ),
                    table.Line(
                        "Redundant cuts", "", "", not_followed, basis="guideline"
                    ),
                ],
                "guidelines",
            ),
            "## sky130A guidelines: 1 OK, 3 Not followed (2 against Ledare's estimates)",
        )

    def test_a_placed_blocks_shortfall_is_an_issue(self) -> None:
        """Where every group is unchecked, but a block that it places falls
        short in its cell, as that block's own test checks."""
        reports = _reports()
        assert reports.matching is not None
        reports.matching.groups[0].unchecked = "its members are instances"
        del reports.matching.groups[0].rules[:]
        reports.matching.groups.add(
            name="X1:M1/M2",
            level="precise",
            unchecked="its members are instances",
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
            "Every other rule met. Accepts `M1/M2: dummies`: no room. `X1/X2` not "
            f"checked: its members are instances. {_SIZES}",
        )
        self.assertIn(
            "Worst 1.1 of 1.95 V, `M3: V_DS` and `M4: V_DS`. Accepts `M3: V_DS` and "
            "`M4: V_DS` (each at most 1.09): kicked past the rail",
            found["Voltages: gate and channel"].result,
        )
        # What the block accepts is an issue that its check identified.
        for check in ("DRC", "Matching", "Voltages: gate and channel"):
            self.assertEqual(found[check].status, table.NOT_OK, check)

    def test_a_resistor_over_the_current_that_the_pdk_prefers(self) -> None:
        """The guideline beside the resistor current check's figure, on a
        line of its own, marked a guideline: a load within the figure and
        over the guideline, which the block accepts, Not followed; unlisted,
        its test's failure."""
        reports = _reports()
        assert (
            reports.resistor_currents is not None
            and reports.preferred_resistor_currents is not None
        )
        load = resistor_currents_report_pb2.ResistorCurrentFinding(
            item="R1",
            device_class="poly_high",
            width_um=1.05,
            ma=0.405,
            ma_per_um=0.3858,
            state="midway",
            condition="tt",
        )
        reports.resistor_currents.resistor_count = 1
        reports.preferred_resistor_currents.resistor_count = 1
        within = reports.resistor_currents.resistors.add()
        within.CopyFrom(load)
        within.limit_ma_per_um, within.ratio = 0.5, 0.7716
        over = reports.preferred_resistor_currents.resistors.add()
        over.CopyFrom(load)
        over.limit_ma_per_um, over.ratio, over.over = 0.1, 3.858, True
        found = _results(
            reports,
            known=("preferred_resistor_currents|R1|3.9|steered, its whole tail",),
        )
        self.assertEqual(
            (found["Resistor currents"].result, found["Resistor currents"].status),
            ("Worst 0.77 of 0.5 mA per µm, `R1`", table.OK),
        )
        line = found["Preferred resistor currents"]
        self.assertEqual(line.status, table.NOT_FOLLOWED)
        self.assertTrue(
            line.by.startswith(
                "SkyWater's res_high_po, its preferred use, a guideline (a "
                "preference that the source states without a reason, within the "
                "range where its models are valid): "
            ),
            line.by,
        )
        self.assertEqual(
            line.result,
            "Worst 3.9 of 0.1 mA per µm, `R1`. Accepts `R1` (at most 3.9): "
            "steered, its whole tail",
        )
        failing = _results(reports)["Preferred resistor currents"]
        self.assertEqual(failing.status, table.NOT_FOLLOWED)
        self.assertIn("R1 is over its figure", failing.result)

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
                "known_violations lists M2.1 for drc, which names no rule "
                "of the decks that ran on sky130A"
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
                "Unchecked, as its exceptions file lists: a clocked comparator",
                table.UNCHECKED,
            ),
        )

    def test_what_the_block_leaves_unchecked_is_its_own(self) -> None:
        """Unchecked, as the block could change it: what its exceptions file's
        `unchecked` lists, as the drops above, also where the report says
        why the check had nothing to read, a spec that declares no DC state
        and no activity, whose test needs the exceptions file to list it
        (`_opted_out`); and a block without a spec, or without a layout."""
        reports = _reports()
        reports.electromigration = verification_pb2.ElectromigrationReport(
            cell="toy",
            pdk="sky130A",
            no_operating_point="a fixture",
            no_activity="it simulates nothing",
            unchecked="its spec declares no DC state and no activity: a fixture; "
            "it simulates nothing",
        )
        listed = _results(reports, unchecked=("electromigration|a fixture",))
        self.assertEqual(
            listed["Electromigration"],
            table.Line(
                "Electromigration",
                "",
                "Unchecked, as its exceptions file lists: a fixture",
                table.UNCHECKED,
            ),
        )
        # Not listed, the report's reason fails the line, as it fails the
        # test: Not OK.
        self.assertEqual(_results(reports)["Electromigration"].status, table.NOT_OK)
        without = _results(_reports(), spec=False)
        self.assertEqual(without["Spec"].status, table.UNCHECKED)
        self.assertEqual(
            _results(table.Reports(spec=_reports().spec), layout=False)["Layout"],
            table.Line(
                "Layout",
                "",
                "None, so DRC, LVS and every check of a layout don't apply",
                table.UNCHECKED,
            ),
        )

    def test_what_nothing_could_check_in_the_block(self) -> None:
        """Unsupported, listed, where Ledare can't check it yet in what the
        block has: a matched group of instances, which the matching test
        doesn't check, nor the symmetry test compare, nor its drops; and a
        hazard that the PDK's descriptor,
        Ledare's, doesn't answer. Unlisted where the PDK
        doesn't support checking it: a hazard that the PDK answers
        unchecked; a line checked in part, where no source gives a figure
        for anything that it measured. DRC's, LVS's and the spec's lines are
        never Unlisted, so no process is left without a line."""
        answers = signoff_lib.load(pdk_lib.load("sky130A"))
        answers.ClearField("aging")
        reports = _reports()
        instances = verification_pb2.MatchingGroup(
            name="X1/X2", level="moderate", unchecked="its members are instances"
        )
        reports.matching = verification_pb2.MatchingReport(
            cell="toy", pdk="sky130A", groups=[instances]
        )
        reports.symmetry = verification_pb2.SymmetryReport(
            cell="toy",
            pdk="sky130A",
            typical_state="the DC state midway",
            groups=[
                verification_pb2.GroupParasitics(
                    group="X1/X2",
                    level="moderate",
                    not_checked="groups of instances aren't compared yet",
                )
            ],
        )
        electromigration = reports.electromigration
        voltages = reports.voltages
        assert electromigration is not None and voltages is not None
        for net in electromigration.nets:
            del net.layers[1:]
        for finding in voltages.supplies:
            finding.quantity = "supply"
        for finding in [*voltages.supplies, *voltages.terminals]:
            finding.limit_v, finding.ratio = 0, 0
            finding.unchecked = "SkyWater's ranges give none"
        for resistor_currents in (
            reports.resistor_currents,
            reports.preferred_resistor_currents,
        ):
            assert resistor_currents is not None
            resistor_currents.resistor_count = 1
            resistor_currents.resistors.add(
                item="R1",
                device_class="poly_high",
                width_um=1,
                ma=0.01,
                ma_per_um=0.01,
                state="midway",
                unchecked="no figure",
            )
        found = {
            line.check: line
            for line in table.lines(
                _BLOCK,
                "sky130A",
                answers,
                reports,
                _listed(unfinishing=_UNFINISHING),
                layout=True,
                spec=True,
            )
        }
        # Not the well bias, the electromigration, the voltages, the
        # resistor currents or the preferred ones.
        self.assertEqual(
            list(found),
            [
                "DRC",
                "LVS",
                "Matching",
                "Symmetry",
                "Drops",
                "Antenna",
                "Tap distance",
                "High-voltage wells",
                "Contact coverage",
                "Redundant cuts",
                "Matched cuts",
                "Device sizes",
                "Diode bias",
                "Routing over resistors",
                "Aging",
                "Spec",
            ],
        )
        self.assertEqual(
            found["Aging"],
            table.Line(
                "Aging", "", "Unanswered by the PDK's descriptor", table.UNSUPPORTED
            ),
        )
        self.assertEqual(
            found["Matching"].result,
            "No group checked. `X1/X2` not checked: its members are instances",
        )
        self.assertEqual(
            found["Symmetry"].result,
            "No mirrored pairs, and no group compared by a parasitic rule but "
            "the drops. `X1/X2` not compared: groups of instances aren't "
            "compared yet",
        )
        # The group that isn't compared may ask for the drops too.
        self.assertEqual(
            found["Drops"].result,
            "No compared group asks for the same drops. `X1/X2` not compared: "
            "groups of instances aren't compared yet",
        )
        for check in ("Matching", "Symmetry", "Drops", "Aging"):
            self.assertEqual(found[check].status, table.UNSUPPORTED, check)

    def test_a_group_that_the_symmetry_check_doesn_t_compare(self) -> None:
        """Named on the symmetry line and the drops' with why, whatever else
        they compared: a group whose members are in parallel, on the same nets, which the extracted netlist can't tell
        apart. Rated on what they compared, Unsupported where that is
        nothing."""
        parallel = verification_pb2.GroupParasitics(
            group="M3/M4",
            level="precise",
            not_checked="M3 and M4 are in parallel, on the same nets, which the "
            "extracted netlist can't tell apart",
        )
        reports = _reports()
        assert reports.symmetry is not None
        reports.symmetry.groups.append(parallel)
        found = _results(reports)
        self.assertEqual(
            found["Drops"].result,
            "Within their limits. `M3/M4` not compared: M3 and M4 are in "
            "parallel, on the same nets, which the extracted netlist can't tell "
            "apart",
        )
        self.assertTrue(
            found["Symmetry"].result.startswith("Every rule met. `M3/M4` not "),
            found["Symmetry"].result,
        )
        for check in ("Symmetry", "Drops"):
            self.assertEqual(found[check].status, table.OK, check)
        reports.symmetry = verification_pb2.SymmetryReport(
            cell="toy",
            pdk="sky130A",
            typical_state="the DC state midway",
            groups=[parallel],
        )
        alone = _results(reports)
        self.assertEqual(
            alone["Symmetry"].result,
            "No mirrored pairs, and no group compared by a parasitic rule but "
            "the drops. `M3/M4` not compared: M3 and M4 are in parallel, on the "
            "same nets, which the extracted netlist can't tell apart",
        )
        for check in ("Symmetry", "Drops"):
            self.assertEqual(alone[check].status, table.UNSUPPORTED, check)

    def test_what_a_passive_groups_units_rest_on(self) -> None:
        """A group of resistors' drops held to two units' spread that rests
        on Ledare's estimate say so after the drops line's rating, and a
        group of capacitors' coupling after the symmetry line's."""
        reports = _reports()
        assert reports.symmetry is not None
        estimated = "with Ledare's estimated resistor mismatch"
        read = "with the `mim` mismatch that Ledare reads from the PDK's documented matching"
        comparison = verification_pb2.MemberComparison(
            member="R1", value=-0.001, other="R2", other_value=-0.0011, limit=0.002
        )
        reports.symmetry.groups.extend(
            [
                verification_pb2.GroupParasitics(
                    group="R1/R2",
                    level="moderate",
                    rules=[
                        verification_pb2.ParasiticRule(
                            rule="same drops",
                            compared=1,
                            worst=comparison,
                            unit_spread=0.02,
                            resting=estimated,
                            passive=True,
                        )
                    ],
                ),
                verification_pb2.GroupParasitics(
                    group="C1/C2",
                    level="precise",
                    rules=[
                        verification_pb2.ParasiticRule(
                            rule="same coupling",
                            compared=1,
                            worst=verification_pb2.MemberComparison(
                                net="top",
                                member="C1",
                                value=0.1,
                                other="C2",
                                other_value=0.1,
                                limit=0.05,
                                unit="fF",
                            ),
                            unit_spread=0.015,
                            resting=read,
                            passive=True,
                        )
                    ],
                ),
            ]
        )
        found = _results(reports)
        self.assertEqual(found["Drops"].resting, estimated)
        self.assertEqual(found["Symmetry"].resting, read)

    def test_a_report_s_own_reason_is_the_pdk_s(self) -> None:
        """A check's report that says why it had nothing to read, which the
        block's exceptions file doesn't list, and its test passes: the PDK's
        reason, that it answers the hazard unchecked, alone, Unlisted."""
        reports = _reports()
        voltages = reports.voltages
        assert voltages is not None
        voltages.unchecked = "sky130A answers it unchecked: no figures"
        self.assertEqual(
            _voltage_row(voltages, _BLOCK, _listed()),
            table.Line(
                "Voltages: gate and channel",
                "",
                "sky130A answers it unchecked: no figures",
                table.UNLISTED,
            ),
        )

    def test_the_voltages_line_names_the_block_s_forward_biased_junctions(
        self,
    ) -> None:
        """On a PDK that marks a forward-biased diffusion: a stated junction
        past its figure is said marked and ringed, the line OK; a statement
        of which the bench gives no evidence fails, Not OK, and where listed
        is said so, with the entry's reason, Not OK still."""
        reports = _reports()
        voltages = reports.voltages
        assert voltages is not None
        voltages.latchup_marked = True
        voltages.terminals.add(
            item="M2: forward V_SB",
            device="M2",
            kind="nmos",
            quantity="forward V_SB",
            volts=0.5,
            limit_v=0.35,
            ratio=0.5 / 0.35,
            over=True,
            beyond_v=0.5,
        )
        voltages.forward_biased.add(item="M2: forward V_SB", why="a pad's")
        stated = _voltage_row(voltages, _BLOCK, _listed(), "junctions")
        self.assertEqual(stated.status, table.OK, stated.result)
        self.assertIn(
            "`M2: forward V_SB` stated forward-biased, marked and ringed",
            stated.result,
        )
        self.assertNotIn("tolerance", stated.result)
        voltages.forward_biased.add(item="M1: forward V_DB", why="a pad's")
        stale = _voltage_row(voltages, _BLOCK, _listed(), "junctions")
        self.assertEqual(stale.status, table.NOT_OK)
        self.assertTrue(
            stale.result.startswith("Fails: M1: forward V_DB is "), stale.result
        )
        self.assertIn("no condition of the bench forward-biases it", stale.result)
        known = ("voltages|M1: forward V_DB|1|no bench drives the pad",)
        listed = _voltage_row(
            voltages, _BLOCK, _listed(known, (), _UNFINISHING), "junctions"
        )
        self.assertEqual(listed.status, table.NOT_OK)
        self.assertIn(
            "for which the bench gives no evidence, accepted: no bench drives the pad",
            listed.result,
        )

    def test_a_line_unchecked_through_the_block_and_the_pdk(self) -> None:
        """Rated by whether the block could change it: the resistor currents
        of a spec that refuses DC states, whose activities no figure holds,
        Unchecked, as a DC state would hold them; a hazard that the PDK
        answers unchecked, which the block's exceptions file lists too,
        Unlisted, as nothing the block or Ledare did would check it."""
        reports = _reports()
        resistor_currents = reports.resistor_currents
        assert resistor_currents is not None
        resistor_currents.ClearField("states")
        resistor_currents.resistor_count = 1
        resistor_currents.declared[:] = ["the activity cycling"]
        resistor_currents.no_operating_point = "clocked"
        resistor_currents.activities.append("cycling")
        resistor_currents.transients_unchecked = "no figure holds them"
        resistor_currents.transients.add(
            item="R1", ma=0.1, ma_per_um=0.1, state="cycling", unchecked="no figure"
        )
        line = _results(reports)["Resistor currents"]
        self.assertEqual(
            line.result,
            "Over the activity cycling, unchecked: no figure holds them. No DC "
            'state: "clocked", as the spec says',
        )
        self.assertEqual(line.status, table.UNCHECKED)
        wells = reports.high_voltage_wells
        assert wells is not None
        wells.well_count = 1
        del wells.declared[:]
        wells.no_operating_point, wells.no_activity = "none", "none"
        found = table.lines(
            _BLOCK,
            "gf180mcuD",
            signoff_lib.load(pdk_lib.load("gf180mcuD")),
            reports,
            _listed((), ("high_voltage_wells|no spec yet",), _UNFINISHING),
            layout=True,
            spec=True,
        )
        self.assertNotIn("High-voltage wells", [line.check for line in found])

    def test_a_check_with_nothing_that_it_holds(self) -> None:
        """A block without what a check holds, as a block of capacitors
        without a spec, its line OK, as nothing is at risk, saying so, by
        the count that found it, not the hazard's source, whose figure held
        nothing; and so where its exceptions file names the electromigration
        check in `unchecked`, whose reason the extraction gives the file of
        each check that follows its opt-out, which changes nothing there."""
        rule = high_voltage_well_rule_pb2.HighVoltageWellRule(
            well="nwell", above=Quantity(value=1.8, unit="V"), marker="hvi"
        )
        checks = (
            "hot_carriers",
            "resistor_currents",
            "high_voltage_wells",
            "poly_currents",
            "voltages",
            "diode_bias",
        )

        def lines(why: str) -> list[table.Line]:
            listed = _listed(
                unchecked=[f"{check}|{why}" for check in checks] if why else []
            )
            cell, pdk, source = "toy", "sky130A", "a source"
            return [
                table.hot_carriers_line(
                    hot_carriers_report_pb2.HotCarriersReport(
                        cell=cell, pdk=pdk, source=source
                    ),
                    "//t",
                    listed,
                ),
                table.resistor_currents_line(
                    resistor_currents_report_pb2.ResistorCurrentsReport(
                        cell=cell, pdk=pdk, source=source
                    ),
                    "//t",
                    listed,
                ),
                table.high_voltage_wells_line(
                    high_voltage_wells_report_pb2.HighVoltageWellsReport(
                        cell=cell, pdk=pdk, source=source, rule=rule
                    ),
                    "//t",
                    listed,
                ),
                table.poly_currents_line(
                    poly_currents_report_pb2.PolyCurrentsReport(
                        cell=cell, pdk=pdk, source=source
                    ),
                    "//t",
                    listed,
                ),
                *(
                    line
                    for line in table.voltages_lines(
                        voltages_report_pb2.VoltagesReport(
                            cell=cell, pdk=pdk, source=source
                        ),
                        "//t",
                        listed,
                    )
                    if line.status != table.UNLISTED
                ),
                table.diode_bias_line(
                    diode_bias_report_pb2.DiodeBiasReport(
                        cell=cell, pdk=pdk, source=source
                    ),
                    "//t",
                    listed,
                ),
            ]

        self.assertEqual(
            [(line.result, line.status, line.by) for line in lines("")],
            [
                ("No MOSFET", table.OK, "Circuit inventory: no MOSFET"),
                ("No resistors", table.OK, "Circuit inventory: no resistor"),
                ("No `nwell`", table.OK, "Flattened layout: no `nwell`"),
                ("No poly", table.OK, "Flattened layout: no poly"),
                ("No diode", table.OK, "Circuit inventory: no diode"),
            ],
        )
        self.assertEqual(
            [(line.result, line.status, line.by) for line in lines("capacitors only")],
            [(line.result, line.status, line.by) for line in lines("")],
        )

    def test_a_block_without_a_layout(self) -> None:
        found = _results(table.Reports(spec=_reports().spec), layout=False)
        # Not the hazards that nothing checks, which aren't listed.
        self.assertEqual(list(found), ["Layout", "Spec"])
        self.assertFalse(any(line.basis == "guideline" for line in found.values()))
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

    def test_tests_that_the_spec_checks_leave_out(self) -> None:
        """Unchecked, with why, where the block's spec checks leave its
        Monte Carlo or gradients' tests out (`unsimulated`), a reason a
        sentence; Not OK where it lists a shortfall after layout too."""
        reports = _reports()
        found = table.lines(
            _BLOCK,
            "sky130A",
            signoff_lib.load(pdk_lib.load("sky130A")),
            reports,
            _listed(
                unfinishing=_UNFINISHING,
                unsimulated=("gradients|kept", "monte_carlo|kept"),
            ),
            layout=True,
            spec=True,
        )
        (line,) = [line for line in found if line.check == "Spec"]
        self.assertEqual(line.status, table.UNCHECKED)
        self.assertEqual(
            line.result,
            "Its expectation met, before and after layout. Its tests of Monte "
            "Carlo samples and under the gradients across the die aren't "
            "simulated, as its BUILD.bazel lists: kept. Leaving them out marks "
            "the block unfinished: no other block can use it",
        )
        self.assertIn("1 Unchecked", table.heading("sky130A", found))
        apart = table.spec_line(
            reports.spec,
            reports.postlayout,
            _listed(unsimulated=("gradients|why", "monte_carlo|another")),
            layout=True,
        )
        self.assertEqual(
            apart.result,
            "Its expectation met, before and after layout. Its tests of Monte "
            "Carlo samples aren't simulated, as its BUILD.bazel lists: another. "
            "Its tests under the gradients across the die aren't simulated, as "
            "its BUILD.bazel lists: why. Leaving them out marks the block "
            "unfinished: no other block can use it",
        )
        reports.postlayout = [_spec(spec_report_pb2.SpecReport.EXTRACTED, passed=False)]
        listed = table.spec_line(
            reports.spec,
            reports.postlayout,
            _listed(
                ("postlayout|delay: delay||slower",),
                unfinishing=_UNFINISHING,
                unsimulated=("monte_carlo|kept",),
            ),
            layout=True,
        )
        self.assertEqual(listed.status, table.NOT_OK)
        with self.assertRaisesRegex(ValueError, "isn't <kind>|<why>"):
            _listed(unsimulated=("statistics|kept",)).left_out()

    def test_the_spec_line_names_what_it_rests_on(self) -> None:
        """Ledare's estimates and readings that the spec's Monte Carlo tests
        rest on follow its rating, in the words of how far to trust each,
        and its result says what each varies, by how much, from what and
        in which tests, once for the reports before and after layout."""
        reports = _reports()
        for report in (*reports.spec, *reports.postlayout):
            report.chosen.add(
                estimate="estimated_resistor_mismatch",
                phrase="resistor mismatch",
                firmness="Ledare's estimate",
                estimated="Ledare's estimated",
                basis="another PDK's figure",
                source="SKY130's res_high_po",
                missing="GF publishes none",
                device_class="poly_high",
                cell="ppolyf_u_1k",
                coefficient_percent_um=3.47,
                tests=["test_delay"],
            )
            report.chosen.add(
                device_class="mim",
                cell="cap_mim_2f0fF",
                coefficient_percent_um=5.27,
                tests=["test_delay"],
            )
        line = table.spec_line(reports.spec, reports.postlayout, _listed(), layout=True)
        self.assertEqual(line.status, table.OK)
        self.assertEqual(
            line.resting,
            "with Ledare's estimated resistor mismatch and the `mim` mismatch that "
            "Ledare reads from the PDK's documented matching",
        )
        self.assertEqual(
            line.result,
            "Its expectation met, before and after layout. Its Monte Carlo tests "
            "vary `poly_high` by Ledare's estimate, 3.47 % µm, from another PDK's "
            "figure, SKY130's res_high_po, as GF publishes none: `delay`. Its "
            "Monte Carlo tests vary `mim` by the mismatch that Ledare reads from "
            "the PDK's documented matching, 5.27 % µm, as the PDK's models draw "
            "none: `delay`",
        )
        self.assertEqual(
            table._rated(line),
            f"Spec: OK, {line.resting}",
        )
        # After layout in other tests, said in the result, but once after
        # the rating.
        for report in reports.postlayout:
            report.chosen[0].tests[:] = ["test_offset"]
        apart = table.spec_line(
            reports.spec, reports.postlayout, _listed(), layout=True
        )
        self.assertEqual(apart.resting, line.resting)
        self.assertIn(": `offset`", apart.result)
        plain = table.spec_line(
            _reports().spec, _reports().postlayout, _listed(), layout=True
        )
        self.assertEqual((plain.resting, table._rated(plain)), ("", "Spec: OK"))

    def test_the_spec_line_names_what_its_netlists_rest_on(self) -> None:
        """What each run's netlist rests on or leaves out, as its report
        records it, follows the rating after the mismatches of Ledare's
        choosing, said of the run that it is of: before layout, a
        schematic's transistors without the PDK's stress from the
        diffusion's length; after layout, Ledare's rough estimate of their
        nrs and nrd; none where the reports record none. Neither is
        against a figure of Ledare's, so the heading counts neither."""
        reports = _reports()
        for report in reports.spec:
            report.resting.append(
                "without the PDK's stress from the diffusion's length"
            )
        for report in reports.postlayout:
            report.resting.append(
                "with Ledare's rough estimate of the diffusion's resistance where "
                "a source's or a drain's contacts don't span its width, in 4 of its "
                "6 transistors, adding at most 52 mΩ a terminal"
            )
            report.chosen.add(
                device_class="mim",
                cell="cap_mim_2f0fF",
                coefficient_percent_um=5.27,
                tests=["test_delay"],
            )
        line = table.spec_line(reports.spec, reports.postlayout, _listed(), layout=True)
        self.assertEqual(line.status, table.OK)
        self.assertEqual(
            table._rated(line),
            "Spec: OK, with the `mim` mismatch that Ledare reads from the PDK's "
            "documented matching; before layout, without the PDK's stress from "
            "the diffusion's length; after layout, with Ledare's rough estimate "
            "of the diffusion's resistance where a source's or a drain's "
            "contacts don't span its width, in 4 of its 6 transistors, adding at "
            "most 52 mΩ a terminal",
        )
        self.assertEqual(table.heading("sky130A", [line]), "## sky130A: 1 OK")
        for report in reports.postlayout:
            del report.resting[:]
        unestimated = table.spec_line(
            reports.spec, reports.postlayout, _listed(), layout=True
        )
        self.assertEqual(
            unestimated.resting,
            "with the `mim` mismatch that Ledare reads from the PDK's documented "
            "matching; before layout, without the PDK's stress from the "
            "diffusion's length",
        )
        schematic_only = table.spec_line(
            reports.spec, reports.postlayout, _listed(), layout=False
        )
        self.assertEqual(
            schematic_only.resting,
            "before layout, without the PDK's stress from the diffusion's length",
        )

    def test_a_runs_words_follow_its_heading_once(self) -> None:
        """An extracted run that rests on two of Ledare's estimates, as on
        gf180mcuD, the nrs and nrd and the diffusion's stress, names both
        after "after layout" once, joined by "and"."""
        reports = _reports()
        for report in reports.spec:
            report.resting.append(
                "without Ledare's rough estimate of the diffusion's stress"
            )
        for report in reports.postlayout:
            report.resting.extend(
                [
                    "with Ledare's rough estimate of the diffusion's resistance where "
                    "a source's or a drain's contacts don't span its width, in its "
                    "transistor, adding at most 28 mΩ a terminal",
                    "with Ledare's rough estimate of the diffusion's stress, from "
                    "SKY130's coefficients",
                ]
            )
        line = table.spec_line(reports.spec, reports.postlayout, _listed(), layout=True)
        self.assertEqual(
            line.resting,
            "before layout, without Ledare's rough estimate of the diffusion's "
            "stress; after layout, with Ledare's rough estimate of the diffusion's "
            "resistance where a source's or a drain's contacts don't span its "
            "width, in its transistor, adding at most 28 mΩ a terminal and with "
            "Ledare's rough estimate of the diffusion's stress, from SKY130's "
            "coefficients",
        )

    def test_the_spec_line_says_why_the_block_declines_or_scales_the_stress(
        self,
    ) -> None:
        """What the block declines or scales of Ledare's estimate of a
        finger's stress, which its extracted fingers take, its result says
        with the block's reason, after the rating's words; one that nothing
        rests on, or a scale of 1, fails the line, as it fails the spec
        test."""
        reports = _reports()
        for report in reports.postlayout:
            report.resting.append(
                "without Ledare's roughly estimated diffusion's stress"
            )
            report.stressed.add(
                estimate="estimated_diffusion_stress",
                phrase="diffusion's stress",
                firmness="Ledare's rough estimate",
                estimated="Ledare's roughly estimated",
                basis="another PDK's figure",
                source="SKY130's coefficients",
                missing="GF's cards set it to 0",
                fingers=6,
                declined=True,
                sessions=1,
                instances=6,
                scaled=6,
                scales=[0.0],
                read_back_sessions=1,
                read_back_instances=6,
                read_back_fingers=6,
                read_back_scales=[0.0],
            )
        listed = _listed(estimates={"estimated_diffusion_stress": "why | not"})
        line = table.spec_line(reports.spec, reports.postlayout, listed, layout=True)
        self.assertEqual(line.status, table.OK)
        self.assertEqual(
            line.resting,
            "after layout, without Ledare's roughly estimated diffusion's stress",
        )
        self.assertIn(
            "After layout its 6 extracted fingers are left without Ledare's rough "
            "estimate of the diffusion's stress, from another PDK's figure, "
            "SKY130's coefficients, as GF's cards set it to 0. Its BUILD.bazel "
            "declines it: why | not",
            line.result,
        )
        for report in reports.postlayout:
            report.stressed[0].declined = False
            report.stressed[0].own_scale = 0.5
            report.stressed[0].scales[:] = [0.5]
            report.stressed[0].read_back_scales[:] = [0.5]
        line = table.spec_line(reports.spec, reports.postlayout, listed, layout=True)
        self.assertIn(
            "After layout its 6 extracted fingers take the block's own scale, 0.5 "
            "times the coefficients of Ledare's rough estimate of the diffusion's "
            "stress, from another PDK's figure, SKY130's coefficients, as GF's "
            "cards set it to 0. Its BUILD.bazel gives that scale: why | not",
            line.result,
        )
        for report in reports.postlayout:
            report.stressed[0].own_scale = 1
            report.stressed[0].scales[:] = [1.0]
            report.stressed[0].read_back_scales[:] = [1.0]
        line = table.spec_line(reports.spec, reports.postlayout, listed, layout=True)
        self.assertEqual(line.status, table.NOT_OK)
        self.assertIn("which is Ledare's rough estimate's own scale", line.result)
        for report in reports.postlayout:
            report.stressed[0].own_scale = 0
            report.stressed[0].scales[:] = [0.0]
            report.stressed[0].read_back_scales[:] = [0.0]
            report.stressed[0].declined = True
            report.stressed[0].fingers = 0
        line = table.spec_line(reports.spec, reports.postlayout, listed, layout=True)
        self.assertEqual(line.status, table.NOT_OK)
        self.assertIn("no extracted finger is of its classes", line.result)

    def test_the_spec_line_names_what_the_block_declines_or_overrides(
        self,
    ) -> None:
        """Ledare's estimate that the block declines follows the rating as
        what its results don't rest on, and its own figure as the block's,
        each with the block's reason in its result; and a decline or an
        override that nothing rests on fails the line, as it fails the spec
        test, which says so after the rating all the same."""
        reports = _reports()
        for report in (*reports.spec, *reports.postlayout):
            report.chosen.add(
                estimate="estimated_resistor_mismatch",
                phrase="resistor mismatch",
                firmness="Ledare's estimate",
                estimated="Ledare's estimated",
                basis="another PDK's figure",
                source="SKY130's res_high_po",
                missing="GF publishes none",
                device_class="poly_high",
                cell="ppolyf_u_1k",
                coefficient_percent_um=3.47,
                tests=["test_delay"],
                declined=True,
            )
            report.chosen.add(
                device_class="mim",
                cell="cap_mim_2f0fF",
                coefficient_percent_um=5.27,
                tests=["test_delay"],
            )
        listed = _listed(estimates={"estimated_resistor_mismatch": "why | not"})
        line = table.spec_line(reports.spec, reports.postlayout, listed, layout=True)
        self.assertEqual(line.status, table.OK)
        self.assertEqual(
            line.resting,
            "with the `mim` mismatch that Ledare reads from the PDK's documented "
            "matching; without Ledare's estimated resistor mismatch",
        )
        self.assertIn(
            "Its Monte Carlo tests leave `poly_high` at nominal, declining "
            "Ledare's estimate, 3.47 % µm, from another PDK's figure, SKY130's "
            "res_high_po, as GF publishes none: `delay`. Its BUILD.bazel declines "
            "it: why | not. ",
            line.result,
        )
        for report in (*reports.spec, *reports.postlayout):
            report.chosen[0].declined = False
            report.chosen[0].own_percent_um = 2.5
        line = table.spec_line(reports.spec, reports.postlayout, listed, layout=True)
        self.assertEqual(
            line.resting,
            "with the `mim` mismatch that Ledare reads from the PDK's documented "
            "matching; with the block's own resistor mismatch, in place of "
            "Ledare's estimate",
        )
        self.assertIn(
            "Its Monte Carlo tests vary `poly_high` by the block's own figure, "
            "2.5 % µm, in place of Ledare's estimate, 3.47 % µm, from another "
            "PDK's figure, SKY130's res_high_po, as GF publishes none: `delay`. "
            "Its BUILD.bazel gives that figure: why | not. ",
            line.result,
        )
        for report in (*reports.spec, *reports.postlayout):
            del report.chosen[0].tests[:]
        line = table.spec_line(reports.spec, reports.postlayout, listed, layout=True)
        self.assertEqual(line.status, table.NOT_OK)
        self.assertIn(
            "before layout, estimate_overrides gives 2.5 % µm for "
            "estimated_resistor_mismatch on sky130A, but nothing in the block "
            "rests on it on sky130A",
            line.result,
        )
        self.assertTrue(
            line.resting.endswith(
                "with the block's own resistor mismatch, in place of Ledare's estimate"
            )
        )

    def test_a_block_without_a_spec(self) -> None:
        found = _results(_reports(), spec=False)
        self.assertEqual(
            found["Spec"].result,
            "None: nothing judges the block, so no other block can use it",
        )

    def test_a_hazard_that_the_pdk_leaves_unchecked_isn_t_listed(self) -> None:
        """Though a check of Ledare's reports on it, as gf180mcuD's sign-off
        file answers it unchecked, nor counted in the heading."""
        found = table.lines(
            _BLOCK,
            "gf180mcuD",
            signoff_lib.load(pdk_lib.load("gf180mcuD")),
            _reports(),
            _listed(unfinishing=_UNFINISHING),
            layout=True,
            spec=True,
        )
        self.assertNotIn("High-voltage wells", [line.check for line in found])
        self.assertNotIn(";", table.heading("gf180mcuD", found))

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
            signoff_lib.load(pdk_lib.load("sky130A")),
            reports,
            _listed(("matching|M1/M2: dummies||no room",), (), frozenset({"matching"})),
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
            )["Voltages: gate and channel"].result.startswith(
                "Worst 1.0 of 1.95 V, `M9: V_DS` and `M10: V_DS`"
            )
        )

    def test_a_not_ok_lines_worst_is_of_what_falls_short(self) -> None:
        """A line with an item over its figure gives the worst of those
        that are, not an item that meets its figure within the tolerance of
        the analysis that gave it at a higher ratio, as a PMOS's forward bias
        at 1.07 of 0.1 V does on gf180mcuD (!341)."""
        reports = _reports()
        assert reports.voltages is not None
        reports.voltages.terminals.add(
            item="M9: V_DS",
            quantity="V_DS",
            volts=2.0,
            limit_v=1.95,
            ratio=1.02,
            over=True,
        )
        reports.voltages.terminals.add(
            item="M3: forward V_DB",
            quantity="forward V_DB",
            volts=0.107,
            limit_v=0.1,
            ratio=1.07,
            over=False,
        )
        line = _results(reports, known=("voltages|M9: V_DS|1.05|kicked",))[
            "Voltages: gate and channel"
        ]
        self.assertEqual(line.status, table.NOT_OK)
        self.assertTrue(
            line.result.startswith("Worst 1.0 of 1.95 V, `M9: V_DS`. Accepts"),
            line.result,
        )
        self.assertNotIn("forward V_DB", line.result)

    def test_a_worst_within_its_tolerance_says_that_it_meets_it(self) -> None:
        """An item above its figure that meets it within the tolerance of the
        analysis that gave it says so where a line names it at the worst:
        alone at a ratio that reads above 1, or beside items at most their
        figures at one that reads 1.0; and a Not OK line names it nowhere."""
        reports = _reports()
        assert reports.voltages is not None
        within = reports.voltages.terminals.add(
            item="M3: forward V_DB",
            quantity="forward V_DB",
            volts=0.107,
            limit_v=0.1,
            ratio=1.07,
            over=False,
        )
        line = _results(reports)["Voltages: junctions"]
        self.assertEqual(line.status, table.OK)
        self.assertTrue(
            line.result.startswith(
                "Worst 1.1 of 0.1 V, `M3: forward V_DB`, which meets it within the "
                "tolerance of the analysis that gave it. "
            ),
            line.result,
        )
        within.volts, within.ratio = 0.1004, 1.004
        line = _results(reports)["Voltages: junctions"]
        self.assertTrue(
            line.result.startswith(
                "Worst 1.0 of their figures, `M1: reverse V_DB` and `M3: forward V_DB`; "
                "`M3: forward V_DB` meets it within the "
                "tolerance of the analysis that gave it. "
            ),
            line.result,
        )
        within.volts, within.ratio = 0.107, 1.07
        over = reports.voltages.terminals.add()
        over.CopyFrom(within)
        over.item, over.ratio, over.over = "M4: forward V_DB", 1.12, True
        line = _results(reports, known=("voltages|M4: forward V_DB|1.15|kicked",))[
            "Voltages: junctions"
        ]
        self.assertEqual(line.status, table.NOT_OK)
        self.assertTrue(
            line.result.startswith("Worst 1.1 of 0.1 V, `M4: forward V_DB`. Accepts"),
            line.result,
        )
        self.assertNotIn("M3: forward V_DB", line.result)

    def test_a_node_and_its_cause_that_the_block_accepts(self) -> None:
        """Of the switching blocks' listing (proposals/done/signoff.md, step
        7c): the node that puts items over their figures, by a cause, with its
        why and bound."""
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
            found["Voltages: gate and channel"].result,
        )

    def test_transients_against_the_blocks_own_figure(self) -> None:
        """The items of a class over their DC figures over the activities'
        periods that the block's own figure for its transients holds: rated
        against it where they meet it, said apart with the figure and why,
        and counted in the process's heading; a line Not OK for what the
        figure doesn't hold, a forward bias, plainly; one Not OK for an item
        beyond the figure, against it."""
        figure = ("sky130A|core|1.1|0.05|the models a little past them",)

        def kicked(longest: float = 0.02, forward: bool = False) -> table.Reports:
            """The toy block's reports, its activity putting two items past
            their DC figures, the second for `longest` of a period, and,
            where `forward`, a PMOS's forward bias."""
            reports = _reports()
            assert reports.voltages is not None
            kicks = [
                ("M3: V_GS", 2.1, 1.95, 0.03),
                ("M4: V_DS", 2.0, 1.95, longest),
            ]
            if forward:
                kicks.append(("M5: forward V_DB", 0.15, 0.1, 0.01))
            for item, volts, limit, fraction in kicks:
                device, _, quantity = item.partition(": ")
                reports.voltages.transients.add(
                    item=item,
                    device=device,
                    device_class="core",
                    kind="pmos" if device == "M5" else "nmos",
                    quantity=quantity,
                    volts=volts,
                    beyond_v=volts - 0.004,
                    limit_v=limit,
                    ratio=volts / limit,
                    over=True,
                    state="cycling",
                    condition="ss",
                    time_s=1e-9,
                    past=voltages_report_pb2.TimePast(
                        fraction=fraction, seconds=fraction * 2e-9, state="cycling"
                    ),
                )
            return reports

        found = _results(kicked(), transient_figures=figure)
        line = found["Voltages: transients"]
        self.assertEqual(
            (line.status, line.resting),
            (table.OK, "transients against the block's own figure"),
        )
        self.assertIn(
            "Its activities put 2 items past 1.95 V, within the block's own "
            "figure for `core`'s transients, at most 1.1 of the figure that holds "
            "each at DC for at most 5 % of a period: worst 1.08 of 1.95 V, "
            "`M3: V_GS`, and past it for at most 3 % of a period, `M3: V_GS`. "
            "Its BUILD.bazel gives it in place of the DC figure: the models a "
            "little past them",
            line.result,
        )
        self.assertNotIn("Worst 1.1", line.result)
        self.assertTrue(
            line.by.endswith(
                "; the transients of `core` by the block's own figure, in place "
                "of the figures that hold them at DC"
            ),
            line.by,
        )
        self.assertIn(
            "OK (1 with transients against the block's own figure)",
            table.heading("sky130A", list(found.values())),
        )
        # One item, said so.
        alone = kicked()
        assert alone.voltages is not None
        del alone.voltages.transients[1]
        self.assertIn(
            "Its activities put 1 item past 1.95 V,",
            _results(alone, transient_figures=figure)["Voltages: transients"].result,
        )
        # Without its figure, the same report fails, its items unlisted.
        self.assertEqual(
            _results(kicked())["Voltages: gate and channel"].status, table.NOT_OK
        )
        listed = ("voltages|M5: forward V_DB|1.6|a forward bias",)
        found = _results(kicked(forward=True), known=listed, transient_figures=figure)
        self.assertEqual(found["Voltages: junctions"].status, table.NOT_OK)
        self.assertEqual(found["Voltages: junctions"].resting, "")
        line = found["Voltages: transients"]
        self.assertEqual(line.status, table.OK)
        self.assertIn("within the block's own figure", line.result)
        self.assertIn(
            "1 with transients against the block's own figure",
            table.heading("sky130A", list(found.values())),
        )
        line = _results(
            kicked(longest=0.08, forward=True),
            known=(*listed, "voltages|M4: V_DS|1.03|longer"),
            transient_figures=figure,
        )["Voltages: transients"]
        self.assertEqual(
            (line.status, line.resting),
            (table.NOT_OK, "transients against the block's own figure"),
        )
        self.assertIn(
            "`M4: V_DS` beyond the block's own figure for `core`'s transients",
            line.result,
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
        self.assertEqual(found["Well bias"].status, table.NOT_OK)

    def test_a_report_that_the_block_has_must_be_there(self) -> None:
        reports = _reports()
        reports.lvs = None
        with self.assertRaisesRegex(ValueError, "no report of lvs"):
            _results(reports)


class ParseTest(unittest.TestCase):
    def test_a_process_holds_the_lines_after_it(self) -> None:
        options, block = table.parse(
            [
                f"--target={_TARGET}",
                "--output=tables/toy_signoff.md",
                f"--block={_BLOCK}",
                "--layout",
                "--diagram",
                "--check=drc",
                "--unfinishing=drc",
                "--transient-figure=sky130A|core|1.1|0.05|why, with | in it",
                "--process=gf180mcuD",
                "--report=spec|a_0.txtpb",
                "--report=spec|a_1.txtpb",
                "--listed=drc|drc.binpb",
                "--listed-guidelines=guidelines.binpb",
                "--process=sky130A",
                "--report=drc|b.binpb",
            ]
        )
        self.assertEqual(
            (options.target, options.output), (_TARGET, "tables/toy_signoff.md")
        )
        self.assertEqual(
            (block.label, block.layout, block.spec, block.diagram),
            (_BLOCK, True, False, True),
        )
        self.assertEqual(block.checks, {"drc"})
        self.assertEqual(block.unfinishing, {"drc"})
        # The block's own figures for its transients, of every process, as
        # its sign-off table reads them, whole.
        self.assertEqual(
            block.transient_figures, ["sky130A|core|1.1|0.05|why, with | in it"]
        )
        self.assertEqual(
            [
                (p.pdk, p.reports, p.listed, p.listed_guidelines)
                for p in block.processes
            ],
            [
                (
                    "gf180mcuD",
                    {"spec": ["a_0.txtpb", "a_1.txtpb"]},
                    ["drc|drc.binpb"],
                    ["guidelines.binpb"],
                ),
                ("sky130A", {"drc": ["b.binpb"]}, [], []),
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


class EstimatesTest(unittest.TestCase):
    """The lines of checks that hold Ledare's estimates of what sky130A
    leaves out, on the toy block's reports as its checks write them with
    the estimates, against the catalogue that they fill (`answers_of`)."""

    def _lines(
        self,
        declined: tuple[str, ...] = (),
        overridden: tuple[str, ...] = (),
        figures: tuple[str, ...] = (),
        reports: table.Reports | None = None,
    ) -> dict[str, table.Line]:
        found = table.lines(
            _BLOCK,
            "sky130A",
            table.answers_of(pdk_lib.load("sky130A")),
            reports or _estimated_reports(),
            _listed(
                (),
                (),
                _UNFINISHING,
                taken=listing.taken(declined, overridden, figures, "sky130A"),
            ),
            True,
            True,
        )
        return {line.check: line for line in found}

    def test_each_is_rated_against_ledares_estimate(self) -> None:
        """A hazard that sky130A answers unchecked and Ledare estimates is
        listed and rated by its check, against the estimate, which checked
        it, with why the PDK has none; a figure of a line, in its part."""
        found = self._lines()
        self.assertEqual(
            found["Well bias"],
            table.Line(
                "Well bias",
                "Ledare's rough estimate, from another PDK's rule, GF180MCU's LU.9 "
                "and LU.10, as SkyWater's latch-up rules are under NDA (known_issues, "
                '"Latchup and soft design rules"); for reliability',
                "None falls short",
                table.OK,
                "against Ledare's rough estimate",
                basis="guideline",
            ),
        )
        self.assertEqual(
            found["Tap contacts"].result, "Worst 3.2 of at least 3 %, `n-well of M2`"
        )
        self.assertEqual(
            found["Tap contacts"].resting, "against Ledare's rough estimate"
        )
        self.assertEqual(
            found["Voltages: gate and channel"].resting,
            "V_GB against Ledare's rough estimate",
        )
        self.assertNotIn("unchecked", found["Voltages: gate and channel"].result)
        self.assertIn(
            "; `V_GB` by Ledare's rough estimate, from another PDK's rule, GF180MCU's "
            "gate maximum to any node, and IHP's VGB_MAX, as SkyWater's ranges give none",
            found["Voltages: gate and channel"].by,
        )
        self.assertEqual(
            found["Matched pair size"].resting,
            "non-minimum size against Ledare's rough estimate",
        )
        self.assertIn(
            "Non-minimum size holds 2 times each class's least L and W, by Ledare's "
            "rough estimate, from another PDK's rule, GF180MCU's MP.9",
            found["Matched pair size"].result,
        )
        self.assertEqual(
            table.heading("sky130A", list(found.values())),
            "## sky130A: 26 OK (4 against Ledare's estimates)",
        )

    def test_a_declined_estimate_leaves_its_line_unchecked(self) -> None:
        """Declined, the line is Unchecked, with the block's reason, and
        what checked it the estimate that it declines."""
        found = self._lines(declined=("estimated_well_bias|a test's",))
        self.assertEqual(
            found["Well bias"],
            table.Line(
                "Well bias",
                found["Well bias"].by,
                "Ledare's rough estimate declined, as its BUILD.bazel lists: a test's",
                table.UNCHECKED,
                basis="guideline",
            ),
        )
        self.assertTrue(
            found["Well bias"].by.startswith("Ledare's rough estimate, from")
        )
        found = self._lines(declined=("estimated_gate_body_voltage|a test's",))
        self.assertEqual(found["Voltages: gate and channel"].status, table.UNCHECKED)
        self.assertIn(
            "`V_GB` unchecked: Ledare's rough estimate declined, as its BUILD.bazel "
            "lists: a test's",
            found["Voltages: gate and channel"].result,
        )

    def test_the_speed_critical_fanout_against_ledare_s_estimate(self) -> None:
        """sky130A's speed-critical fanout, a guideline of GF180MCU's that
        SkyWater has none of, against Ledare's estimate: a block that states
        no net has nothing at risk, OK, its line no line against the
        estimate; one that states a net is rated against it, and, declining
        it, Unchecked, with the block's reason."""
        found = self._lines()
        line = found["Speed-critical fanout"]
        self.assertEqual(
            (line.result, line.status, line.resting, line.basis),
            ("No net stated speed-critical", table.OK, "", "guideline"),
        )
        self.assertTrue(line.by.startswith("Ledare's rough estimate, from"), line.by)
        self.assertTrue(line.by.endswith("; for reliability"), line.by)
        reports = _estimated_reports()
        signoff = reports.signoff
        assert signoff is not None
        signoff.findings.add(
            hazard="speed_critical_fanout",
            item="clk",
            value=5,
            limit=10,
            ratio=0.5,
            unit="devices",
            guideline=True,
            estimate="estimated_speed_critical_fanout",
        )
        (words,) = [e for e in signoff.estimated if e.hazard == "speed_critical_fanout"]
        words.held = 1
        line = self._lines(reports=reports)["Speed-critical fanout"]
        self.assertEqual(
            (line.result, line.status, line.resting),
            (
                "Worst 0.50 of 10 devices, `clk`",
                table.OK,
                "against Ledare's rough estimate",
            ),
        )
        line = self._lines(
            declined=("estimated_speed_critical_fanout|a test's",), reports=reports
        )["Speed-critical fanout"]
        self.assertEqual(
            (line.result, line.status),
            (
                "Ledare's rough estimate declined, as its BUILD.bazel lists: a test's",
                table.UNCHECKED,
            ),
        )

    def test_an_overridden_estimate_is_the_blocks_own_figure(self) -> None:
        """Overridden, the line is rated against the block's figure, which
        it gives with the estimate's and the reason."""
        found = self._lines(
            overridden=("sky130A|estimated_tap_contacts|a test's",),
            figures=("sky130A|estimated_tap_contacts||5",),
        )
        line = found["Tap contacts"]
        self.assertEqual(
            line.resting,
            "against the block's own figure, in place of Ledare's estimate",
        )
        self.assertEqual(
            line.result,
            "Worst 1.9 of at least 5 %, `n-well of M2`. Its BUILD.bazel gives 5 % in "
            "place of Ledare's rough estimate, 3 %: a test's",
        )
        self.assertTrue(line.by.startswith("The block's own figure, in place of"))
        found = self._lines(
            overridden=("sky130A|estimated_gate_body_voltage|a test's",),
            figures=("sky130A|estimated_gate_body_voltage|core: nmos|1.2",),
        )
        self.assertEqual(found["Voltages: gate and channel"].status, table.NOT_OK)
        self.assertIn("doesn't list", found["Voltages: gate and channel"].result)

    def test_an_errored_check_names_its_estimate(self) -> None:
        """A check that couldn't measure the cell fails its line, which
        names the estimate that it would have held, not the source of the
        estimate's basis."""
        reports = _estimated_reports()
        signoff = reports.signoff
        assert signoff is not None
        kept = [f for f in signoff.findings if f.hazard != "tap_contacts"]
        del signoff.findings[:]
        signoff.findings.extend(kept)
        signoff.checked.remove("tap_contacts")
        signoff.errors.add(hazard="tap_contacts", reason="a test's fingers")
        for found in signoff.estimated:
            if found.hazard == "tap_contacts":
                found.held = 0
        line = self._lines(reports=reports)["Tap contacts"]
        self.assertEqual(line.status, table.NOT_FOLLOWED)
        self.assertIn("a test's fingers", line.result)
        self.assertTrue(line.by.startswith("Ledare's rough estimate, from"), line.by)

    def test_a_decline_of_what_nothing_rests_on_fails(self) -> None:
        """A decline of an estimate that the check held nothing to, or an
        override of its own figure, fails the line."""
        reports = _estimated_reports()
        assert reports.signoff is not None
        for found in reports.signoff.estimated:
            if found.hazard == "well_bias":
                found.held = 0
        line = self._lines(declined=("estimated_well_bias|why",), reports=reports)[
            "Well bias"
        ]
        self.assertEqual(line.status, table.NOT_FOLLOWED)
        self.assertIn("held nothing in the block to it", line.result)
        line = self._lines(
            overridden=("sky130A|estimated_tap_contacts|why",),
            figures=("sky130A|estimated_tap_contacts||3",),
        )["Tap contacts"]
        self.assertEqual(line.status, table.NOT_FOLLOWED)
        self.assertIn("own figure, 3 %", line.result)


def _electromigration_reports() -> table.Reports:
    """The toy block's reports on sky130A at a use at 125 °C, its limits
    there Ledare's estimates: the column at 125 °C, which held its `via2`
    at 0.84 of its limit, and licon's figure, which held its `contact` at
    0.67 of 0.18 mA, as its check writes them."""
    reports = _reports()
    electromigration = reports.electromigration
    assert electromigration is not None
    electromigration.temperature_c = electromigration.limits_c = 125
    electromigration.estimated_derating = 0.374
    for net in electromigration.nets:
        via = net.layers[1]
        via.worst.value_ma = 0.15
        via.worst.limit_ma = 0.17952
        via.worst.ratio = 0.15 / 0.17952
        via.estimate = "estimated_electromigration_at_125c"
        contact = net.layers.add(
            layer="contact", estimate="estimated_licon_electromigration"
        )
        contact.worst.value_ma, contact.worst.cuts = 0.12, 1
        contact.worst.limit_ma, contact.worst.ratio = 0.18, 0.12 / 0.18
    pdk = pdk_lib.load("sky130A")
    listed = estimates.listed(electromigration_estimates_listing.ESTIMATES)
    found = estimates.load(pdk, sorted(listed), listed, estimates_pb2.PdkEstimate)
    filled = check_estimates.filled(signoff_lib.load(pdk), found)
    electromigration.estimated.extend(
        fill.words(2) for fill in filled.fills if fill.place[0] == "125 °C"
    )
    return reports


class ElectromigrationEstimatesTest(unittest.TestCase):
    """The electromigration line where Ledare's estimates give the limits
    that sky130A's source leaves out: the column at 125 °C, and licon's."""

    def _line(
        self,
        declined: tuple[str, ...] = (),
        overridden: tuple[str, ...] = (),
        figures: tuple[str, ...] = (),
    ) -> table.Line:
        found = table.lines(
            _BLOCK,
            "sky130A",
            table.answers_of(pdk_lib.load("sky130A")),
            _electromigration_reports(),
            _listed(
                (),
                (),
                _UNFINISHING,
                taken=listing.taken(declined, overridden, figures, "sky130A"),
            ),
            True,
            True,
        )
        return {line.check: line for line in found}["Electromigration"]

    def test_each_is_rated_against_ledares_estimate(self) -> None:
        line = self._line()
        self.assertEqual(line.status, table.OK)
        self.assertEqual(
            line.resting,
            "the 125 °C limits against Ledare's rough estimate; `contact` against "
            "Ledare's rough estimate",
        )
        self.assertEqual(
            line.result,
            "Worst 0.84 of its limit, `outn: via2` and `outp: via2`. `li` unchecked: "
            'no source limits it. No activity: "biased at DC", as the spec says',
        )
        self.assertIn(
            "; the 125 °C limits by Ledare's rough estimate, from another PDK's "
            "formula, GF180MCU's derating of its limits with temperature, as "
            "SKY130's standard cells' tech LEF, the one source of its limits, gives "
            "them at 90 C only; `contact` by Ledare's rough estimate, from another "
            "PDK's figure, GF180MCU's COMP contact",
            line.by,
        )

    def test_a_declined_licon_leaves_its_layer_unchecked(self) -> None:
        line = self._line(declined=("estimated_licon_electromigration|a test's",))
        self.assertEqual(line.status, table.UNCHECKED)
        self.assertIn(
            "`contact` unchecked: Ledare's rough estimate declined, as its "
            "BUILD.bazel lists: a test's",
            line.result,
        )
        self.assertEqual(
            line.resting, "the 125 °C limits against Ledare's rough estimate"
        )

    def test_the_blocks_own_figures(self) -> None:
        """Licon's, held by the test, stricter or looser; the column's
        derating, which the action held, named with Ledare's."""
        line = self._line(
            overridden=("sky130A|estimated_licon_electromigration|a test's",),
            figures=("sky130A|estimated_licon_electromigration||0.1",),
        )
        self.assertEqual(line.status, table.NOT_OK)
        self.assertIn("outn: contact is over its limit", line.result)
        line = self._line(
            overridden=("sky130A|estimated_licon_electromigration|a test's",),
            figures=("sky130A|estimated_licon_electromigration||0.3",),
        )
        self.assertEqual(line.status, table.OK)
        self.assertIn(
            "Its BUILD.bazel gives 0.3 mA a contact in place of Ledare's rough "
            "estimate, 0.18 mA a contact: a test's",
            line.result,
        )
        self.assertIn(
            "`contact` against the block's own figure, in place of Ledare's estimate",
            line.resting,
        )
        line = self._line(
            overridden=("sky130A|estimated_electromigration_at_125c|a test's",),
            figures=("sky130A|estimated_electromigration_at_125c||0.5",),
        )
        self.assertEqual(line.status, table.OK)
        self.assertIn(
            "Its BUILD.bazel gives 0.5 times the 90 °C limits in place of Ledare's "
            "rough estimate, 0.374 times the 90 °C limits: a test's",
            line.result,
        )
        line = self._line(
            overridden=("sky130A|estimated_electromigration_at_125c|a test's",),
            figures=("sky130A|estimated_electromigration_at_125c||0.374",),
        )
        self.assertEqual(line.status, table.NOT_OK)
        self.assertIn("own figure, 0.374", line.result)


class TwoPdksTest(unittest.TestCase):
    """A block on both PDKs that declines sky130A's estimates, whose
    declines hold on each PDK that has the estimate: they reach none of
    gf180mcuD's lines, which its own figures and rules hold."""

    def test_a_decline_of_another_pdks_estimate_reaches_no_line(self) -> None:
        gf180 = pdk_lib.load("gf180mcuD")
        answers = table.answers_of(gf180)
        declined = tuple(
            f"{name}|a test's"
            for name in (
                "estimated_gate_body_voltage",
                "estimated_matched_sizes",
                "estimated_tap_contacts",
                "estimated_well_bias",
            )
        )
        listed = _listed(
            (),
            (),
            _UNFINISHING,
            taken=listing.taken(declined, (), (), "sky130A"),
        )
        signoff = report_pb2.SignoffReport(
            cell="toy",
            pdk="gf180mcuD",
            checked=["well_bias", "tap_contacts"],
            findings=[
                report_pb2.SignoffFinding(
                    hazard="tap_contacts",
                    item="substrate",
                    value=9.6,
                    limit=3,
                    ratio=3 / 9.6,
                    unit="%",
                    at_least=True,
                    source="GF180MCU design manual, 14.3.1 (LU.7)",
                )
            ],
        )
        for hazard in ("well_bias", "tap_contacts"):
            with self.subTest(hazard=hazard):
                line = table.signoff_line(
                    hazard, getattr(answers, hazard), signoff, listed
                )
                self.assertEqual((line.status, line.resting), (table.OK, ""), line)
        reports = _reports()
        assert reports.voltages is not None and reports.matching is not None
        reports.voltages.pdk = reports.matching.pdk = "gf180mcuD"
        voltages = _voltage_row(reports.voltages, _BLOCK, listed)
        self.assertNotIn("Fails", voltages.result)
        matching = table.matching_line(reports.matching, listed)
        self.assertEqual(matching.status, table.OK, matching)

    def test_a_not_ok_line_is_against_an_estimate_where_its_items_fall_short(
        self,
    ) -> None:
        """A matching line Not OK for a rule of Ledare's own, the estimate's
        groups meeting it, is rated plainly and says, in the size's own
        sentence, which names the estimate, that they meet it; Not OK where
        a group falls short of the estimate, against it."""
        reports = _estimated_reports()
        matching = reports.matching
        assert matching is not None
        (group,) = [g for g in matching.groups if g.name == "M1/M2"]
        (dummies,) = [r for r in group.rules if r.rule == "dummies"]
        dummies.passed = False
        known = ("matching|M1/M2: dummies||a test's",)
        found = table.lines(
            _BLOCK,
            "sky130A",
            table.answers_of(pdk_lib.load("sky130A")),
            reports,
            _listed(known, (), _UNFINISHING),
            True,
            True,
        )
        line = {line.check: line for line in found}["Matching"]
        self.assertEqual((line.status, line.resting), (table.NOT_OK, ""))
        size_line = {line.check: line for line in found}["Matched pair size"]
        self.assertIn(
            "by Ledare's rough estimate, from another PDK's rule, GF180MCU's "
            "MP.9, as SkyWater publishes no matched-pair size guideline",
            size_line.result,
        )
        self.assertEqual(
            size_line.result.count("Ledare's rough estimate"), 1, size_line
        )
        self.assertNotIn("Not OK (", table.heading("sky130A", found))
        (size,) = [r for r in group.rules if r.rule == "non-minimum size"]
        size.passed = False
        known += ("matching|M1/M2: non-minimum size||a test's",)
        found = table.lines(
            _BLOCK,
            "sky130A",
            table.answers_of(pdk_lib.load("sky130A")),
            reports,
            _listed(known, (), _UNFINISHING),
            True,
            True,
        )
        line = {line.check: line for line in found}["Matched pair size"]
        self.assertEqual(
            (line.status, line.resting),
            (table.NOT_FOLLOWED, "non-minimum size against Ledare's rough estimate"),
        )
        self.assertIn(
            "1 Not OK, 1 Not followed (1 against Ledare's estimate)",
            table.heading("sky130A", found),
        )


def _hot_carriers_report() -> hot_carriers_report_pb2.HotCarriersReport:
    """M1, an NMOS at sky130A's least length, that conducts 50 uA at 1.5 V
    against half of 1.95 V, with sky130A's words of Ledare's estimates,
    each holding its one finding."""
    pdk = pdk_lib.load("sky130A")
    listed = estimates.listed(hot_carriers_estimates_listing.ESTIMATES)
    found = estimates.load(pdk, sorted(listed), listed, estimates_pb2.PdkEstimate)
    filled = check_estimates.filled(signoff_lib.load(pdk), found)
    point = hot_carriers_report_pb2.HotCarrierPoint(
        current_ua=50, volts=1.5, beyond_v=1.4985, state="cycling", condition="tt"
    )
    return hot_carriers_report_pb2.HotCarriersReport(
        cell="toy",
        pdk="sky130A",
        declared=["the activity cycling"],
        source=filled.answers.hot_carriers.source,
        guideline=True,
        conditions=_CONDITIONS,
        activities=["cycling"],
        fraction=0.5,
        na_per_square=100,
        mosfets=1,
        devices=[
            hot_carriers_report_pb2.HotCarrierDevice(
                device="M1",
                device_class="core",
                kind="nmos",
                length_um=0.15,
                width_um=1.0,
                floor_ua=0.1 / 0.15,
                forward=[point],
                drain=hot_carriers_report_pb2.HotCarrierFinding(
                    item="M1: V_DS",
                    value=1.5,
                    beyond_v=1.4985,
                    limit=0.975,
                    ratio=1.5 / 0.975,
                    over=True,
                    current_ua=50,
                    state="cycling",
                    condition="tt",
                ),
                bidirectional=hot_carriers_report_pb2.HotCarrierFinding(
                    item="M1: bidirectional", limit=0.975
                ),
            )
        ],
        estimated=[fill.words(2) for fill in filled.of("hot_carriers")],
    )


class HotCarriersTest(unittest.TestCase):
    """The hot carrier line, a guideline against Ledare's estimates."""

    def _line(self, listed: table.Listed) -> table.Line:
        return table.hot_carriers_line(_hot_carriers_report(), _BLOCK, listed)

    def test_a_listed_finding_is_not_ok_against_ledares_estimates(self) -> None:
        line = self._line(_listed(known=["hot_carriers|M1: V_DS|1.54|the least"]))
        self.assertEqual(line.status, table.NOT_OK)
        self.assertEqual(line.check, "Hot carriers")
        self.assertIn(
            "Worst 1.5 of its figure, 0.5 of its class's most V_DS, `M1: V_DS`",
            line.result,
        )
        self.assertIn("Accepts `M1: V_DS` (at most 1.54): the least", line.result)
        self.assertIn("Ledare's rough estimate, from another PDK's rule", line.by)
        self.assertIn("each MOSFET at its class's least length", line.by)
        self.assertEqual(
            line.resting,
            "the fraction against Ledare's rough estimate; "
            "the current against Ledare's rough estimate",
        )

    def test_an_unlisted_finding_fails(self) -> None:
        line = self._line(_listed())
        self.assertEqual(line.status, table.NOT_OK)
        self.assertIn("Fails: M1: V_DS is over its figure", line.result)

    def test_a_block_that_states_no_device_says_so(self) -> None:
        """No statement leaves the line as a's and e's findings rate it, and
        says that none is stated, as the speed-critical fanout's says of its
        nets."""
        line = self._line(_listed(known=["hot_carriers|M1: V_DS|1.54|the least"]))
        self.assertIn("No device stated aging-critical", line.result)
        self.assertEqual(line.status, table.NOT_OK)
        within = _hot_carriers_report()
        within.devices[0].drain.over = False
        within.devices[0].drain.ratio = 0.9
        line = table.hot_carriers_line(within, _BLOCK, _listed())
        self.assertEqual(line.status, table.OK)
        self.assertIn("No device stated aging-critical", line.result)

    def test_a_stated_device_is_named_and_its_finding_listed(self) -> None:
        report = _hot_carriers_report()
        report.aging_critical.append("M1")
        stated = report.devices[0].aging_critical
        stated.CopyFrom(report.devices[0].drain)
        stated.item = "M1: aging-critical"
        line = table.hot_carriers_line(
            report,
            _BLOCK,
            _listed(
                known=[
                    "hot_carriers|M1: V_DS|1.54|the least",
                    "hot_carriers|M1: aging-critical|1.54|stated, and the least",
                ]
            ),
        )
        self.assertEqual(line.status, table.NOT_OK)
        self.assertIn("Stated aging-critical: `M1`", line.result)
        self.assertIn(
            "Accepts `M1: aging-critical` (at most 1.54): stated, and the least",
            line.result,
        )
        self.assertNotIn("No device stated", line.result)

    def _stated(self, stated: list[str], held: bool) -> table.Line:
        """The line of a block of two MOSFETs, M1 and M2, that states
        `stated`, M1 at its class's least length where `held`, its findings
        within the figure, and M2 longer."""
        report = _hot_carriers_report()
        report.mosfets = 2
        report.aging_critical.extend(stated)
        device = report.devices[0]
        device.drain.over, device.drain.ratio = False, 0.9
        if held and "M1" in stated:
            device.aging_critical.CopyFrom(device.drain)
            device.aging_critical.item = "M1: aging-critical"
        if held:
            report.longer = 1
        else:
            report.longer = 2
            del report.devices[:]
        return table.hot_carriers_line(report, _BLOCK, _listed())

    def test_a_stated_longer_device_says_that_it_isnt_held(self) -> None:
        """M1 at the least length and M2 longer, both stated: the worst
        finding is M1's, and the line names M2 apart as one that the check
        doesn't hold, which no finding of it would show."""
        line = self._stated(["M1", "M2"], held=True)
        self.assertEqual(line.status, table.OK)
        self.assertIn("Worst 0.90 of its figure", line.result)
        self.assertIn(
            "Stated aging-critical: `M1` and `M2`; `M2` is longer than its "
            "class's least, which the check doesn't hold",
            line.result,
        )

    def test_stated_devices_all_longer_are_named_together(self) -> None:
        line = self._stated(["M1", "M2"], held=False)
        self.assertIn("No MOSFET at its class's least length: 2 longer", line.result)
        self.assertIn(
            "Stated aging-critical: `M1` and `M2`; `M1` and `M2` are longer than "
            "their classes' least, which the check doesn't hold",
            line.result,
        )

    def test_stated_devices_none_longer_say_nothing_more(self) -> None:
        line = self._stated(["M1"], held=True)
        self.assertIn("Stated aging-critical: `M1`", line.result)
        self.assertNotIn("longer than", line.result)

    def test_a_decline_is_shown_with_its_reason(self) -> None:
        line = self._line(
            _listed(
                taken=listing.Taken(
                    {"estimated_hot_carriers": "the least is needed for speed"}, {}, {}
                )
            )
        )
        self.assertEqual(line.status, table.UNCHECKED)
        self.assertEqual(
            line.result,
            "Ledare's rough estimate declined, as its BUILD.bazel lists: the least "
            "is needed for speed",
        )

    def test_the_blocks_own_fraction_is_said_with_its_reason(self) -> None:
        line = self._line(
            _listed(
                taken=listing.Taken(
                    {},
                    {"estimated_hot_carriers": "a test's"},
                    {"estimated_hot_carriers": {"": 0.8}},
                )
            )
        )
        self.assertEqual(line.status, table.OK)
        self.assertIn(
            "Its BUILD.bazel gives 0.8 of the most V_DS in place of Ledare's rough "
            "estimate, 0.5 of the most V_DS: a test's",
            line.result,
        )
        self.assertIn(
            "Worst 0.96 of its figure, 0.8 of its class's most V_DS", line.result
        )
        self.assertIn("The block's own figure, in place of Ledare's rough", line.by)
        self.assertIn("the fraction against the block's own figure", line.resting)


def _diode_bias_report() -> diode_bias_report_pb2.DiodeBiasReport:
    """D1, an N+ diode in the substrate, 0.45 V forward-biased in an
    activity against gf180mcuD's estimate of the core NMOS's forward
    bias, 0.3 V, and D2 reverse-biased, with its words of the estimate."""
    pdk = pdk_lib.load("gf180mcuD")
    listed = estimates.listed(voltages_estimates_listing.ESTIMATES)
    found = estimates.load(pdk, sorted(listed), listed, estimates_pb2.PdkEstimate)
    filled = check_estimates.filled(pdk.descriptor.signoff, found)
    nmos = next(
        fill.words(1)
        for fill in filled.of("voltages")
        if (fill.figure, fill.field) == ("core: nmos", "forward_bias")
    )
    finding = diode_bias_report_pb2.DiodeFinding
    return diode_bias_report_pb2.DiodeBiasReport(
        cell="toy",
        pdk="gf180mcuD",
        declared=["the activity cycling"],
        rule="ANT.16",
        source="GF180MCU design manual, ANT.16",
        kind=pdk_pb2.VoltageFigures.RELIABILITY,
        figures_source="GF180MCU design manual, 14.1",
        diodes=2,
        conditions=_CONDITIONS,
        activities=["cycling"],
        findings=[
            finding(
                item="D1",
                device_class="ndiode",
                junction="core: nmos",
                volts=0.45,
                state="cycling",
                condition="tt",
                time_s=1e-9,
                beyond_v=0.449,
                limit_v=0.3,
                ratio=1.5,
                over=True,
                estimate=nmos.estimate,
            ),
            finding(
                item="D2",
                device_class="ndiode",
                junction="core: nmos",
                volts=-1.65,
                state="cycling",
                condition="tt",
                time_s=0,
                beyond_v=-1e-6,
                limit_v=0.3,
                estimate=nmos.estimate,
            ),
        ],
        estimated=[nmos],
    )


class DiodeBiasTest(unittest.TestCase):
    """The diode bias line, a rule held to the voltage check's figure of
    each diode's junction, here Ledare's estimate."""

    def _line(self, listed: table.Listed) -> table.Line:
        return table.diode_bias_line(_diode_bias_report(), _BLOCK, listed)

    def test_a_forward_biased_diode_fails(self) -> None:
        line = self._line(_listed())
        self.assertEqual((line.check, line.status), ("Diode bias", table.NOT_OK))
        self.assertIn("Fails: D1 is forward-biased beyond its junction's", line.result)
        self.assertIn("against ANT.16's reverse bias on gf180mcuD", line.result)
        self.assertIn("cycling at tt, 1 ns into its period", line.result)
        self.assertIn(
            "each diode's anode at most its junction's forward bias above its "
            "cathode, by Ledare's rough estimate",
            line.by,
        )
        self.assertIn("which no block may exceed (`ANT.16`)", line.by)
        self.assertEqual(line.resting, "against Ledare's rough estimate")

    def test_a_listed_diode_still_fails(self) -> None:
        line = self._line(_listed(known=["diode_bias|D1|2|a kick of the bench"]))
        self.assertEqual(line.status, table.NOT_OK)
        self.assertIn(
            "the target lists D1 for diode_bias, a rule whose shortfall no block "
            "accepts: remove it",
            line.result,
        )
        self.assertIn("D1 is forward-biased", line.result)

    def test_a_declined_estimate_fails(self) -> None:
        line = self._line(
            _listed(taken=listing.Taken({"estimated_forward_bias": "measured"}, {}, {}))
        )
        self.assertEqual(line.status, table.NOT_OK)
        self.assertIn(
            "the target declines estimated_forward_bias on gf180mcuD, which holds "
            "1 diode to ANT.16's reverse bias, a rule that no block declines",
            line.result,
        )

    def test_the_blocks_own_figure(self) -> None:
        line = self._line(
            _listed(
                taken=listing.Taken(
                    {},
                    {"estimated_forward_bias": "its diodes' leakage measured"},
                    {"estimated_forward_bias": {"core: nmos": 0.5}},
                )
            )
        )
        self.assertEqual(line.status, table.OK)
        self.assertIn("Worst 0.90 of 0.5 V, `D1`", line.result)
        self.assertIn(
            "Its BUILD.bazel gives 0.5 V for core: nmos in place of Ledare's rough "
            "estimate, 0.3 V for core: nmos: its diodes' leakage measured",
            line.result,
        )
        self.assertIn(
            "by the block's own figure, in place of Ledare's rough estimate", line.by
        )

    def test_no_diode(self) -> None:
        reports = _reports()
        assert reports.diode_bias is not None
        line = table.diode_bias_line(reports.diode_bias, _BLOCK, _listed())
        self.assertEqual(
            (line.status, line.result, line.by),
            (table.OK, "No diode", "Circuit inventory: no diode"),
        )


class MainTest(unittest.TestCase):
    def setUp(self) -> None:
        self.root = Path(tempfile.mkdtemp())
        reports = _estimated_reports()
        self.arguments = [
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
            "preferred_resistor_currents",
            "high_voltage_wells",
            "poly_currents",
            "narrow_poly",
            "hot_carriers",
            "diode_bias",
        ):
            path = self.root / f"{check}.binpb"
            path.write_bytes(getattr(reports, check).SerializeToString())
            self.arguments.append(f"--report={check}|{path}")
        for check, found in (
            ("spec", reports.spec),
            ("postlayout", reports.postlayout),
        ):
            path = self.root / f"{check}.txtpb"
            path.write_text(text_format.MessageToString(found[0]))
            self.arguments.append(f"--report={check}|{path}")
        self.table = self.root / "tables/blocks/toy/toy_signoff.md"

    def _main(self, *output: str) -> tuple[int, str]:
        """The exit code and what it prints, as the binary runs from `bazel
        run` in the test's directory, with `output` (`--output=<path>`)."""
        printed = io.StringIO()
        with (
            mock.patch.dict(os.environ, {"BUILD_WORKING_DIRECTORY": str(self.root)}),
            contextlib.redirect_stdout(printed),
            contextlib.redirect_stderr(printed),
        ):
            code = table.main([*self.arguments, *output])
        return code, printed.getvalue()

    def test_it_prints_the_table_of_the_reports(self) -> None:
        code, text = self._main()
        self.assertEqual(code, 0)
        self.assertTrue(
            text.startswith(
                f"<!-- Rendered by `bazel run {_TARGET}`. -->\n\n# Sign-off of {_BLOCK}\n"
            )
        )
        self.assertRegex(
            text,
            r"## sky130A rules: \d+ OK(?: \(\d against Ledare's estimates?\))?\n\n"
            r"\| Check \| Result \| What checked it \|\n\|---\|---\|---\|\n",
        )
        self.assertIn("## sky130A guidelines:", text)
        self.assertIn("| Tap distance: OK | Worst 0.32 of 15 µm, `M3` | ", text)
        self.assertNotIn(table.UNLISTED, text)

    def test_the_introduction_sends_the_reader_to_the_exceptions_file(
        self,
    ) -> None:
        """What the block accepts of a rule, declines of a guideline and
        leaves unchecked is in its exceptions file, as the introduction
        says; what its BUILD.bazel leaves out of the spec's tests is there."""
        _, text = self._main()
        self.assertIn(
            "Not OK where a rule's check identified one, also one that the "
            "block accepts in its exceptions file;",
            text,
        )
        self.assertIn(
            "declined guidelines, with their reason and exact finding pin in "
            "its exceptions file;",
            text,
        )
        self.assertIn(
            "Unchecked where the block leaves it unchecked, as its exceptions "
            "file lists,",
            text,
        )
        self.assertIn("Unchecked where the block's BUILD.bazel leaves the rest", text)

    def test_rendered_table_uses_not_ok_in_rules_and_not_followed_in_guidelines(
        self,
    ) -> None:
        """The rendered table's Rules heading and rows use Not OK, while its
        Guidelines heading (with estimate counts preserved) and rows use
        Not followed, matching the introduction's legend."""
        reports = _estimated_reports()
        assert reports.matching is not None
        (group,) = [g for g in reports.matching.groups if g.name == "M1/M2"]
        for rule in group.rules:
            if rule.rule in ("dummies", "non-minimum size"):
                rule.passed = False
        (self.root / "matching.binpb").write_bytes(reports.matching.SerializeToString())
        listed_path = self.root / "matching_listed.binpb"
        listed_path.write_bytes(
            exceptions_pb2.CheckExceptions(
                check="matching",
                items=[
                    exceptions_pb2.ExtractedItem(name="M1/M2: dummies", why="a rule's"),
                    exceptions_pb2.ExtractedItem(
                        name="M1/M2: non-minimum size", why="a guideline's"
                    ),
                ],
            ).SerializeToString()
        )
        self.arguments.extend(["--check=matching", f"--listed=matching|{listed_path}"])
        code, text = self._main()
        self.assertEqual(code, 0)
        self.assertIn("Not OK where a rule's check identified one", text)
        self.assertIn("Not followed where a guideline's check identified one", text)
        self.assertIn("within OK, Not OK and Not followed.", text)
        self.assertRegex(
            text,
            r"## sky130A rules: \d+ OK(?: \([^)]+\))?, 1 Not OK\n",
        )
        self.assertRegex(
            text,
            r"## sky130A guidelines: \d+ OK(?: \([^)]+\))?, 1 Not followed \(1 against Ledare's estimate\)\n",
        )
        self.assertIn("| Matching: Not OK | ", text)
        self.assertIn(
            "| Matched pair size: Not followed, non-minimum size against Ledare's rough estimate | ",
            text,
        )

    def test_it_writes_the_table_where_output_says(self) -> None:
        """A path from where `bazel run` started, its directories made; the
        file is what it prints."""
        _, printed = self._main()
        self.assertEqual(
            self._main("--output=tables/blocks/toy/toy_signoff.md"), (0, "")
        )
        self.assertEqual(self.table.read_text(), printed)

    def test_it_needs_its_target(self) -> None:
        self.arguments.remove(f"--target={_TARGET}")
        code, printed = self._main()
        self.assertEqual(code, 2)
        self.assertIn("give --target", printed)

    def test_a_pipe_in_a_reason_is_escaped(self) -> None:
        drops_path = self.root / "drops.binpb"
        drops_path.write_bytes(
            exceptions_pb2.CheckExceptions(
                check="drops", unchecked_why="a | in it"
            ).SerializeToString()
        )
        self.arguments.extend(["--check=drops", f"--listed=drops|{drops_path}"])
        code, printed = self._main()
        self.assertEqual(code, 0)
        self.assertIn("a \\| in it", printed)
        self.assertNotIn("a | in it", printed)

    def test_guideline_decline_argument_has_a_process(self) -> None:
        with self.assertRaisesRegex(ValueError, "names no process"):
            table.parse(["--listed-guidelines=guidelines.binpb"])
        _, block = table.parse(
            ["--process=gf180mcuD", "--listed-guidelines=guidelines.binpb"]
        )
        self.assertEqual(
            block.processes[0].listed_guidelines,
            ["guidelines.binpb"],
        )

    def test_listed_rejects_unknown_check_key(self) -> None:
        with self.assertRaisesRegex(ValueError, "requires --check"):
            table.parse(["--process=sky130A", "--listed=drc|/tmp/drc.binpb"])
        with self.assertRaisesRegex(ValueError, "names 'bogus'"):
            table.parse(
                [
                    "--check=drc",
                    "--check=electromigration",
                    "--process=sky130A",
                    "--listed=bogus|/tmp/bogus.binpb",
                ]
            )
        _, block = table.parse(
            [
                "--check=drc",
                "--check=electromigration",
                "--process=sky130A",
                "--listed=drc|/tmp/drc.binpb",
            ]
        )
        self.assertEqual(block.checks, {"drc", "electromigration"})
        self.assertEqual(block.processes[0].listed, ["drc|/tmp/drc.binpb"])
        # Direct Block construction with an unknown --listed key also fails in render.
        bad_block = table.Block(
            label=_BLOCK,
            layout=True,
            spec=True,
            checks={"drc"},
            processes=[table.Process(pdk="sky130A", listed=["bogus|/tmp/bogus.binpb"])],
        )
        with self.assertRaisesRegex(ValueError, "names 'bogus'"):
            table.render(bad_block, _TARGET)


class PurposesTest(unittest.TestCase):
    def test_the_package_s_reading_is_marked_where_the_manual_states_none(
        self,
    ) -> None:
        """A purpose that the DRC package reads into a guideline is marked as
        its reading, and one that the manual's own words state isn't, as
        DFM.10's "matching" beside the package's manufacturing yield."""
        read = drc_rules_pb2.PurposeAttribution(
            purpose=drc_rules_pb2.manufacturing_yield,
            source=drc_rules_pb2.package_reading,
            reason="the DFM guideline context",
        )
        stated = drc_rules_pb2.PurposeAttribution(
            purpose=drc_rules_pb2.matching_variation,
            source=drc_rules_pb2.stated,
            manual_words="matching",
        )
        self.assertEqual(
            table._purposes([read, stated, read]),
            "manufacturing yield (the DRC package's reading) and matching variation",
        )
        # A purpose that one entry states and another reads is the manual's.
        both = drc_rules_pb2.PurposeAttribution()
        both.CopyFrom(stated)
        both.purpose = drc_rules_pb2.manufacturing_yield
        self.assertEqual(table._purposes([read, both]), "manufacturing yield")


class PackageGuidelineTextTest(unittest.TestCase):
    def test_guideline_names_and_sources(self) -> None:
        for pdk, outputs, title, rule in (
            ("gf180mcuD", ("DF.1b",), "Diffusion resistor width", "DF.1b"),
            (
                "gf180mcuD",
                ("PL.3b_LV", "PL.3b_MV"),
                "Gate spacing for low diffusion resistance",
                "PL.3b",
            ),
            (
                "sky130A",
                ("PRECISION_ROUTING_diff", "PRECISION_ROUTING_m2"),
                "Precision resistor routing keep-out",
                "PRECISION_ROUTING",
            ),
        ):
            with self.subTest(pdk=pdk, rule=rule):
                report = verification_pb2.DrcReport(cell="toy", pdk=pdk)
                for output in outputs:
                    report.guidelines.add(
                        name=output,
                        guideline=rule,
                        title=title,
                        description=f"{output}: the deck's description",
                        kind=drc_rules_pb2.guideline,
                        purposes=[drc_rules_pb2.electrical_performance],
                    )
                (line,) = table._package_guidelines(report, {}, ())
                self.assertEqual(line.check, title)
                self.assertEqual(
                    line.by,
                    f"The DRC package's guideline deck ({rule}); for electrical performance",
                )
                self.assertEqual(line.status, table.OK)

    def test_an_untitled_guideline_uses_its_report_description(self) -> None:
        report = verification_pb2.DrcReport(cell="toy", pdk="another")
        report.guidelines.add(
            name="DF.1b",
            guideline="DF.1b",
            description="Diffusion spacing",
            kind=drc_rules_pb2.guideline,
        )
        (line,) = table._package_guidelines(report, {}, ())
        self.assertEqual(line.check, "Diffusion spacing")
        self.assertIn("(DF.1b)", line.by)

    def test_a_guideline_that_ledare_judges_has_no_line_of_its_own(self) -> None:
        report = verification_pb2.DrcReport(cell="toy", pdk="toy")
        report.guidelines.add(
            name="DMF.3_Via1", guideline="DMF.3", kind=drc_rules_pb2.guideline
        )
        self.assertEqual(table._package_guidelines(report, {}, {"DMF.3"}), [])
        self.assertEqual(len(table._package_guidelines(report, {}, ())), 1)

    def _report(self, source: int) -> verification_pb2.DrcReport:
        report = verification_pb2.DrcReport(
            cell="toy", pdk="gf180mcuD", guideline_findings=1
        )
        output = report.guidelines.add(
            name="DMF.5_Via1_Metal1",
            guideline="DMF.5",
            title="Route end pads",
            kind=drc_rules_pb2.guideline,
        )
        output.violations.add().places.add(cell="toy", value="cut at (1,2)")
        report.guideline_origins.add(source=source)
        return report

    def test_block_unknown_and_generated_provenance_text(self) -> None:
        for source, phrase in (
            (cell_pb2.Shape.BLOCK, "block-drawn landings"),
            (cell_pb2.Shape.UNKNOWN, "untraceable landing provenance"),
            (cell_pb2.Shape.GENERATED, "no recorded blocker"),
        ):
            with self.subTest(source=source):
                line = table._package_guidelines(
                    self._report(source), {}, (), None, (), _END_PADS
                )[0]
                self.assertIn(phrase, line.result)
                self.assertEqual(line.check, "Route end pads")
                self.assertIn("(DMF.5)", line.by)
                self.assertEqual(line.basis, "guideline")
                self.assertEqual(line.status, table.NOT_FOLLOWED)

    def test_undeclined_finding_text(self) -> None:
        report = self._report(cell_pb2.Shape.BLOCK)
        report.guidelines[0].name = "DFM.2_Metal3"
        report.guidelines[0].guideline = "DFM.2"
        line = table._package_guidelines(report, {}, ())[0]
        self.assertIn("no block decline", line.result)
        self.assertIn("cut at (1,2)", line.result)
        self.assertEqual(line.status, table.NOT_FOLLOWED)

    def test_declined_guideline_keeps_its_name_and_rule_source(self) -> None:
        report = self._report(cell_pb2.Shape.BLOCK)
        report.guidelines[0].name = "DFM.2_Metal3"
        report.guidelines[0].guideline = "DFM.2"
        report.guidelines[0].title = "Metal routing width and spacing"
        (line,) = table._package_guidelines(
            report, {"DFM.2": ({"DFM.2_Metal3": 1}, "Keep the compact routing")}, ()
        )
        self.assertEqual(line.check, "Metal routing width and spacing")
        self.assertIn("(DFM.2)", line.by)
        self.assertIn("declined by the block: Keep the compact routing", line.result)
        self.assertEqual(line.status, table.NOT_FOLLOWED)

    def test_g13_end_caps_and_enclosures_have_lines_of_their_own(self) -> None:
        """An end cap's and an enclosure's findings show on lines of their
        own kinds, each with its statement or the pass's outcome, apart
        from the widths'."""
        signoff = report_pb2.SignoffReport(cell="toy", pdk="gf180mcuD")
        signoff.g13_lines.add(
            cell="toy",
            net="clk",
            layer="poly",
            kind="end_cap",
            statement="least_end_caps",
            why="measured gate load",
        )
        signoff.g13_lines.add(
            cell="toy",
            net="a",
            layer="m2",
            kind="enclosure",
            statement="outcome",
            why="a neighbouring cut's pad wants the same room, and neither takes it",
        )
        caps = table._g13_line(signoff, {}, 10, _G13_SOURCE, "end_cap")
        self.assertEqual(caps.check, "Relaxed gate end cap")
        self.assertEqual(caps.result, "Accepts least_end_caps (1): measured gate load")
        self.assertIn("10 % above the least end cap", caps.by)
        cuts = table._g13_line(signoff, {}, 10, _G13_SOURCE, "enclosure")
        self.assertEqual(cuts.check, "Relaxed cut enclosure")
        self.assertIn("1 cut with room left at the least enclosure: a ", cuts.result)
        widths = table._g13_line(signoff, {}, 10, _G13_SOURCE)
        self.assertEqual((widths.result, widths.status), ("No findings", table.OK))

    def test_the_rows_least_spaces_are_visible_with_their_scope(self) -> None:
        """A cell's statement that its rows keep a figure at the PDK's least
        shows Not followed on that figure's line, with the cells whose rows it
        keeps and its reason; a line with none is OK."""
        signoff = report_pb2.SignoffReport(cell="toy", pdk="gf180mcuD")
        signoff.stated_least_rows.add(
            path="", layers=["diff"], why="the picture's columns pin the rows"
        )
        signoff.stated_least_rows.add(
            path="X1", layers=["diff"], why="the picture's columns pin the rows"
        )
        steps = table._rows_line(signoff, 10, _G13_SOURCE, "diff")
        self.assertEqual(steps.check, "Relaxed step gate end")
        self.assertEqual(
            steps.result,
            "Accepts least_spaces (layers=diff, the block's rows, X1's rows): "
            "the picture's columns pin the rows",
        )
        self.assertEqual(steps.status, table.NOT_FOLLOWED)
        self.assertIn("10 % above the least end of the wider gate", steps.by)
        poly = table._rows_line(signoff, 10, _G13_SOURCE, "poly")
        self.assertEqual(poly.check, "Relaxed poly-to-diffusion space")
        self.assertEqual(poly.status, table.OK)

    def test_gaps_held_equal_are_listed_with_their_widths_and_reason(self) -> None:
        """A cell's statement that gaps between its rows are held equal is
        listed with its gaps, their width as the cell measured them and its
        reason, those of one cell and reason together: OK where each
        statement's gaps stand equal, Not OK where one's don't; Unlisted
        where no cell states one."""
        signoff = report_pb2.SignoffReport(cell="toy", pdk="gf180mcuD")
        self.assertEqual(table.gaps_alike_line(signoff).status, table.UNLISTED)
        for upper, lower, other, width in (("a", "b", "c", 600), ("b", "e", "f", 900)):
            held = signoff.stated_gaps_alike.add(path="", why="images")
            held.gaps.add(upper=upper, lower=lower, width=width)
            held.gaps.add(upper=other, lower=other + "2", width=width)
        line = table.gaps_alike_line(signoff)
        self.assertEqual(
            (line.check, line.result, line.status),
            (
                "Gaps held equal",
                "a to b and c to c2, 0.6 um; b to e and f to f2, 0.9 um: images",
                table.OK,
            ),
        )
        self.assertIn("between the rows' envelopes in the cell", line.by)
        self.assertIn("as the drawing step states", line.by)
        apart = signoff.stated_gaps_alike.add(path="X1", why="images")
        apart.gaps.add(upper="a", lower="b", width=600)
        apart.gaps.add(upper="c", lower="d", width=700)
        line = table.gaps_alike_line(signoff)
        self.assertEqual(line.status, table.NOT_OK)
        self.assertTrue(
            line.result.startswith(
                "X1's a to b 0.6 um and c to d 0.7 um stand apart: images. "
            ),
            line.result,
        )

    def test_gaps_held_equal_follow_the_drops_where_a_cell_states_them(
        self,
    ) -> None:
        """The table lists the gaps held equal on a line of their own after
        the drops, where a cell states them, and none where none does."""
        reports = _reports()
        self.assertNotIn("Gaps held equal", _results(reports))
        assert reports.signoff is not None
        held = reports.signoff.stated_gaps_alike.add(path="X1", why="images")
        held.gaps.add(upper="a", lower="b", width=600)
        held.gaps.add(upper="c", lower="d", width=600)
        found = _results(reports)
        checks = list(found)
        self.assertEqual(checks[checks.index("Drops") + 1], "Gaps held equal")
        self.assertEqual(found["Gaps held equal"].status, table.OK)

    def test_g13_statements_are_visible_as_accepted_guidelines(self) -> None:
        signoff = report_pb2.SignoffReport(cell="toy", pdk="gf180mcuD")
        signoff.g13_lines.add(
            cell="toy",
            net="clk",
            layer="m3",
            line=cell_pb2.Rect(x0=0, y0=0, x1=280, y1=2000),
            target_width_nm=310,
            drawn_width_nm=280,
            statement="least_widths",
            why="measured clock coupling",
        )
        line = table._g13_line(signoff, {}, 10, _G13_SOURCE)
        self.assertIn("Accepts least_widths (1): measured clock coupling", line.result)
        self.assertEqual(line.status, table.NOT_FOLLOWED)
        self.assertIn("10 % above the least width", line.by)
        self.assertIn("(Ledare's reading of the low end of a range)", line.by)
        self.assertIn(
            "20 % above the least width",
            table._g13_line(signoff, {}, 20, _G13_SOURCE).by,
        )
        sparse = report_pb2.SignoffReport(cell="toy", pdk="gf180mcuD")
        sparse.stated_least_widths.add(
            cell="toy",
            net="clk",
            layer="m3",
            line=cell_pb2.Rect(x0=0, y0=0, x1=280, y1=2000),
            why="measured clock coupling",
        )
        accepted_without_room = table._g13_line(sparse, {}, 10, _G13_SOURCE)
        self.assertEqual(accepted_without_room.result, "No findings")
        self.assertEqual(accepted_without_room.status, table.OK)
        self.assertEqual(
            table._g13_line(report_pb2.SignoffReport(), {}, 10, _G13_SOURCE).status,
            table.OK,
        )
        signoff.g13_lines[0].statement = "outcome"
        signoff.g13_lines[0].why = "its mirror image has no room for the same addition"
        explained = table._g13_line(signoff, {}, 10, _G13_SOURCE)
        self.assertEqual(
            explained.result,
            "1 line with room left at the least width: its mirror image has no "
            "room for the same addition",
        )
        self.assertEqual(explained.status, table.NOT_FOLLOWED)
        signoff.g13_lines[0].statement = ""
        signoff.g13_lines[0].why = ""
        uncovered = table._g13_line(signoff, {}, 10, _G13_SOURCE)
        self.assertEqual(uncovered.result, "1 line with room and no recorded outcome")
        self.assertEqual(uncovered.status, table.NOT_FOLLOWED)
        declined = table._g13_line(
            signoff, {"G13": ({"G13_m3": 1}, "measured load")}, 10, _G13_SOURCE
        )
        self.assertEqual(
            declined.result, "Accepts guideline_decline (1): measured load"
        )
        self.assertEqual(declined.status, table.NOT_FOLLOWED)
        signoff.g13_lines[0].statement = "least_widths"
        signoff.g13_lines[0].why = "measured clock coupling"

        report = self._report(cell_pb2.Shape.BLOCK)
        report.guidelines[0].violations[0].places[0].bounds_nm.x0 = 1
        report.guidelines[0].violations[0].places[0].bounds_nm.y0 = 2
        report.guidelines[0].violations[0].places[0].bounds_nm.x1 = 2
        report.guidelines[0].violations[0].places[0].bounds_nm.y1 = 3
        cut = cell_pb2.Shape(
            layer="via1", net="clk", rect=cell_pb2.Rect(x0=1, y0=2, x1=2, y1=3)
        )
        signoff.stated_no_end_pads.add(
            cell="toy", net="clk", metal="m1", cut=cut, why="measured clock coupling"
        )
        signoff.end_pad_landings.add(cell="toy", cut=cut, metal="m1", along="y")
        (pad,) = table._package_guidelines(report, {}, (), signoff, (), _END_PADS)
        self.assertIn("Accepts no_end_pads (1): measured clock coupling", pad.result)
        self.assertEqual(pad.status, table.NOT_FOLLOWED)

    def test_generated_pad_blocker_matches_polys_and_rounded_cut_boxes(self) -> None:
        for output, metal in (
            ("DMF.5_Via1_Metal1", "m1"),
            ("DMF.5_Contact_Poly2", "poly"),
        ):
            report = self._report(cell_pb2.Shape.GENERATED)
            report.guidelines[0].name = output
            place = report.guidelines[0].violations[0].places[0]
            place.bounds_nm.x0 = 0
            place.bounds_nm.y0 = 0
            place.bounds_nm.x1 = 261
            place.bounds_nm.y1 = 261
            signoff = report_pb2.SignoffReport(cell="toy", pdk="gf180mcuD")
            signoff.end_pads.add(
                cell="toy",
                metal=metal,
                cut=cell_pb2.Shape(
                    layer="via1" if metal == "m1" else "contact",
                    net="clk",
                    rect=cell_pb2.Rect(x0=0, y0=0, x1=260, y1=260),
                ),
                blocker="same-net notch spacing",
            )
            (line,) = table._package_guidelines(report, {}, (), signoff, (), _END_PADS)
            self.assertIn("same-net notch spacing", line.result)

    def test_a_pad_that_no_notch_fill_keeps_out_shows_its_reason(self) -> None:
        """A generated landing whose pad a `no_notch_fill` statement keeps
        out, as it needs a same-net fill, shows as the statement's, Not
        followed with its reason."""
        report = self._report(cell_pb2.Shape.GENERATED)
        place = report.guidelines[0].violations[0].places[0]
        place.bounds_nm.x0, place.bounds_nm.y0 = 0, 0
        place.bounds_nm.x1, place.bounds_nm.y1 = 260, 260
        signoff = report_pb2.SignoffReport(cell="toy", pdk="gf180mcuD")
        signoff.end_pads.add(
            cell="toy",
            metal="m1",
            cut=cell_pb2.Shape(
                layer="via1", net="clk", rect=cell_pb2.Rect(x0=0, y0=0, x1=260, y1=260)
            ),
            blocker="no_notch_fill",
            statement_why="measured clock coupling",
        )
        (line,) = table._package_guidelines(report, {}, (), signoff, (), _END_PADS)
        self.assertEqual(
            line.result, "Accepts no_notch_fill (1): measured clock coupling"
        )
        self.assertEqual(line.status, table.NOT_FOLLOWED)

    def test_g13s_guidelines_are_the_pdks(self) -> None:
        """The guidelines that G13 answers are the PDK's answer: gf180mcuD
        names DFM.2 and DMF.5, sky130A neither. Where the PDK names no end
        pads' guideline, a generated landing's finding is as any
        guideline's; under another ID that a PDK names, it is G13's."""
        found = {
            name: table.answers_of(pdk_lib.load(name)).package_guidelines
            for name in ("gf180mcuD", "sky130A")
        }
        self.assertEqual(
            (
                list(found["gf180mcuD"].relaxed_widths),
                list(found["gf180mcuD"].end_pads),
            ),
            (["DFM.2"], ["DMF.5"]),
        )
        self.assertEqual(
            (list(found["sky130A"].relaxed_widths), list(found["sky130A"].end_pads)),
            ([], []),
        )
        report = self._report(cell_pb2.Shape.GENERATED)
        (plain,) = table._package_guidelines(report, {}, ())
        self.assertIn("1 finding; no block decline", plain.result)
        self.assertNotIn("no recorded blocker", plain.result)
        report.guidelines[0].name = "XP.5_Via1_Metal1"
        report.guidelines[0].guideline = "XP.5"
        (other,) = table._package_guidelines(report, {}, (), None, (), {"XP.5"})
        self.assertIn("no recorded blocker", other.result)
        self.assertIn("(XP.5)", other.by)


def _poly_report(
    hazard: str,
    ratio: float,
    over: bool,
    limit: float,
    estimated: bool = False,
    drop_mv: float = 2.0,
) -> poly_currents_report_pb2.PolyCurrentsReport:
    """A poly check's report on gf180mcuD of one net, vdd, whose worst run
    is at `ratio` of `limit`, by Ledare's estimates where `estimated`, of
    narrow poly's width and drop, 1 mV, along which its run drops
    `drop_mv`."""
    narrow = hazard == "narrow_poly"
    run = poly_currents_report_pb2.PolyRun(
        ma=0.1, ma_per_um=0.5, width_um=0.2, narrowest_um=0.2, ratio=ratio, over=over
    )
    if narrow:
        run.drop_mv = drop_mv
        run.critical = drop_mv >= 1.0
    report = poly_currents_report_pb2.PolyCurrentsReport(
        cell="toy",
        pdk="gf180mcuD",
        poly_shapes=4,
        declared=_DECLARED,
        source="GF180MCU design manual",
        guideline=estimated,
        conditions=_CONDITIONS,
        states=["midway"],
        least_um=0.18 if narrow else 0.0,
        drop_limit_mv=1.0 if narrow else 0.0,
        nets=[
            poly_currents_report_pb2.PolyNet(
                item="vdd",
                runs=[run],
                limit=limit,
                ratio=ratio if run.critical or not narrow else 0.0,
                over=over,
            )
        ],
    )
    if estimated:
        report.estimated.extend(
            [
                estimated_figure_pb2.EstimatedFigure(
                    hazard=hazard,
                    field="figure",
                    estimate="estimated_narrow_poly",
                    firmness="Ledare's rough estimate",
                    basis="the same PDK's figure",
                    source="GF180MCU's MP.9",
                    missing="it gives no width",
                    held=1,
                ),
                estimated_figure_pb2.EstimatedFigure(
                    hazard=hazard,
                    field="drop",
                    estimate="estimated_narrow_poly_drop",
                    firmness="Ledare's rough estimate",
                    basis="a rule of thumb",
                    source="a tenth of a small matched pair's offset",
                    missing="it gives no drop",
                    held=1,
                ),
            ]
        )
    return report


class PolyLinesTest(unittest.TestCase):
    """The poly checks' lines: the current per um against the PDK's figure,
    and the narrowest width of a run whose drop is critical against
    Ledare's estimates, a least."""

    def test_the_current_against_the_pdk_s_figure(self) -> None:
        line = table.poly_currents_line(
            _poly_report("poly_currents", 0.3, False, 1.0), "//t", _listed()
        )
        self.assertEqual((line.check, line.status), ("Poly currents", table.OK))
        self.assertIn("Worst 0.30 of 1 mA per µm, `vdd`", line.result)
        self.assertIn("each run of poly's current per µm of its width", line.by)
        self.assertEqual(line.resting, "")

    def test_a_run_over_the_figure_unlisted_fails(self) -> None:
        line = table.poly_currents_line(
            _poly_report("poly_currents", 1.5, True, 1.0), "//t", _listed()
        )
        self.assertEqual(line.status, table.NOT_OK)
        self.assertIn("vdd's poly is over its figure", line.result)

    def test_the_narrowest_width_against_ledare_s_estimates(self) -> None:
        """A least, its ratio the width's to the figure, below 1 where it
        falls short, against Ledare's estimates of the width and of the
        drop, each named for what it holds."""
        listed = _listed(known=["narrow_poly|vdd|2|w"])
        line = table.poly_currents_line(
            _poly_report("narrow_poly", 1.8, True, 0.36, estimated=True),
            "//t",
            listed,
            "narrow_poly",
        )
        self.assertEqual((line.check, line.status), ("Narrow poly", table.NOT_OK))
        self.assertIn("Worst 0.56 of at least 0.36 µm, `vdd`", line.result)
        self.assertIn("Accepts `vdd`", line.result)
        self.assertEqual(
            line.resting,
            "the width against Ledare's rough estimate; "
            "the drop against Ledare's rough estimate",
        )
        self.assertIn(
            "Ledare's rough estimate, from the same PDK's figure, GF180MCU's "
            "MP.9, as it gives no width; Ledare's rough estimate, from a rule "
            "of thumb",
            line.by,
        )
        self.assertIn(
            "by its narrowest width where its DC drop is 1 mV or more", line.by
        )

    def test_no_run_whose_drop_is_critical(self) -> None:
        """A narrow run whose drop is below the figure is no shortfall."""
        line = table.poly_currents_line(
            _poly_report("narrow_poly", 1.8, False, 0.36, True, drop_mv=0.5),
            "//t",
            _listed(),
            "narrow_poly",
        )
        self.assertEqual(line.status, table.OK)
        self.assertIn("No run of poly whose DC drop is 1 mV or more", line.result)

    def test_the_block_s_own_drop(self) -> None:
        """The block's own drop, 3 mV, in place of the estimate's, leaves the
        run that drops 2 mV uncritical, and the line says what it gives."""
        listed = _listed(
            taken=listing.Taken(
                {},
                {"estimated_narrow_poly_drop": "why"},
                {"estimated_narrow_poly_drop": {"": 3.0}},
            )
        )
        line = table.poly_currents_line(
            _poly_report("narrow_poly", 1.8, True, 0.36, estimated=True),
            "//t",
            listed,
            "narrow_poly",
        )
        self.assertEqual(line.status, table.OK)
        self.assertIn("No run of poly whose DC drop is 3 mV or more", line.result)
        self.assertIn(
            "Its BUILD.bazel gives 3 mV in place of Ledare's rough estimate, 1 mV: why",
            line.result,
        )
        self.assertIn(
            "the drop against the block's own figure, in place of Ledare's estimate",
            line.resting,
        )

    def test_a_declined_estimate_leaves_the_line_unchecked(self) -> None:
        for estimate in ("estimated_narrow_poly", "estimated_narrow_poly_drop"):
            with self.subTest(estimate=estimate):
                listed = _listed(taken=listing.Taken({estimate: "why"}, {}, {}))
                line = table.poly_currents_line(
                    _poly_report("narrow_poly", 0.5, False, 0.36, estimated=True),
                    "//t",
                    listed,
                    "narrow_poly",
                )
                self.assertEqual(line.status, table.UNCHECKED)
                self.assertIn("declined, as its BUILD.bazel lists: why", line.result)


# The guidelines that only a spec's limit holds, of the test's own, on no
# PDK's sources.
_HELD = signoff_pb2.SpecHeldGuideline
_TOP_METAL = _HELD(
    title="Top metal",
    source="A manual, 1",
    purposes=[
        drc_rules_pb2.PurposeAttribution(
            purpose=drc_rules_pb2.electrical_performance,
            source=drc_rules_pb2.stated,
        )
    ],
    holds=holds_pb2.SUPPLY_WIRING,
)
_SIZE = _HELD(
    title="Resistor size",
    source="A manual, 2",
    purposes=[
        drc_rules_pb2.PurposeAttribution(
            purpose=drc_rules_pb2.electrical_performance,
            source=drc_rules_pb2.stated,
        )
    ],
    holds=holds_pb2.RESISTOR_SIZE,
)
# A descriptor whose models draw the mismatch of one resistor's cell,
# `drawn_res`, and not of `estimated_res`, whose is Ledare's estimate, or
# of `fixed_res`, which no test of the reports deals.
_DESCRIPTOR = pdk_pb2.Pdk(
    simulation=pdk_pb2.Simulation(
        mismatch_cells=[pdk_pb2.MismatchCell(cell="drawn_res", parameters=["rsh"])]
    )
)


def _circuit(
    *resistors: tuple[str, str], ports: tuple[str, ...] = ("vdd", "vss")
) -> circuit_pb2.Package:
    """A toy block's circuit: its ports, the first a supply's and the
    second a ground's, beside a signal, `out`; and a child, which it
    places, of a resistor of each class and cell of `resistors`."""
    port = circuit_pb2.Port
    roles = [port.SUPPLY, port.GROUND]
    child = circuit_pb2.Module(
        name="child_0123",
        netlist=circuit_pb2.Netlist(
            devices=[
                circuit_pb2.Device(
                    name=f"R{index}",
                    pdk_resistor=circuit_pb2.PdkResistor(
                        a="a", b="b", device_class=device_class, cell=cell
                    ),
                )
                for index, (device_class, cell) in enumerate(resistors)
            ]
        ),
    )
    top = circuit_pb2.Module(
        name="toy_0123",
        ports=[port(name="out", role=port.SIGNAL)]
        + [port(name=name, role=role) for name, role in zip(ports, roles)],
        netlist=circuit_pb2.Netlist(
            instances=[circuit_pb2.Instance(name="X1", module="child_0123")]
        ),
    )
    return circuit_pb2.Package(modules=[child, top], top="toy_0123")


def _measured(
    test: str,
    label: str,
    value: float,
    at_most: float,
    sampled: bool = False,
    holds: holds_pb2.Holds = holds_pb2.HOLDS_UNSPECIFIED,
) -> measurement_pb2.Measurement:
    """A measurement of `label` of `test` against `at_most`, a statistic of
    Monte Carlo samples where `sampled`, its bound `value`, whose limit
    holds what `holds` says."""
    return measurement_pb2.Measurement(
        test=test,
        label=label,
        holds=holds,
        value=value,
        passed=value <= at_most,
        relative_margin=(at_most - value) / at_most,
        limit=measurement_pb2.Limit(at_most=at_most),
        sampled=measurement_pb2.Sampled(
            estimate=0.8 * value, samples=64, confidence=0.95
        )
        if sampled
        else None,
    )


def _held_reports(
    spread: float = 0.01,
    drop: float | None = 0.05,
    tests: tuple[str, ...] = ("test_spread",),
    declined: bool = False,
    label: str = "ratio_3sigma",
    holds: bool = True,
) -> tuple[list[spec_report_pb2.SpecReport], list[spec_report_pb2.SpecReport]]:
    """A toy block's spec's reports before and after layout: a statistic of
    Monte Carlo samples, `spread`, at most 0.02, labelled `label`, which
    states `holds=RESISTOR_SIZE` where `holds`, as `expect` takes on a
    spread's bound alone, whose samples vary `estimated_res`'s units by
    Ledare's estimate in `tests`, or leave them at nominal (`declined`);
    and, after layout, a drop, `drop_budget`, at most 0.1 V, where `drop`
    gives one, which states `holds=SUPPLY_WIRING` where `holds`."""
    kinds = (
        (holds_pb2.RESISTOR_SIZE, holds_pb2.SUPPLY_WIRING)
        if holds
        else (holds_pb2.HOLDS_UNSPECIFIED,) * 2
    )
    reports = []
    for netlist in (
        spec_report_pb2.SpecReport.SCHEMATIC,
        spec_report_pb2.SpecReport.EXTRACTED,
    ):
        measured = [_measured("test_spread", label, spread, 0.02, True, kinds[0])]
        if drop is not None and netlist == spec_report_pb2.SpecReport.EXTRACTED:
            measured.append(
                _measured("test_drop", "drop_budget", drop, 0.1, holds=kinds[1])
            )
        report = spec_report_pb2.SpecReport(
            block=_BLOCK, pdk="toy", module="toy_0123", netlist=netlist
        )
        report.measurements.extend(measured)
        report.chosen.add(
            estimate="estimated_resistor_mismatch",
            phrase="resistor mismatch",
            firmness="Ledare's estimate",
            estimated="Ledare's estimated",
            device_class="estimated",
            cell="estimated_res",
            coefficient_percent_um=3.47,
            tests=list(tests),
            declined=declined,
        )
        reports.append(report)
    return reports[:1], reports[1:]


def _held_lines(
    circuit: circuit_pb2.Package,
    reports: tuple[list[spec_report_pb2.SpecReport], list[spec_report_pb2.SpecReport]],
    listed: table.Listed = _listed(),
    spec: bool = True,
) -> dict[str, table.Line]:
    before, after = reports
    found = table.spec_held_lines(
        [_TOP_METAL, _SIZE], circuit, _DESCRIPTOR, before, after, listed, spec
    )
    return {line.check: line for line in found}


# What a resistor's line says where its spec states no limit that holds
# it, of the class `estimated`.
_NONE_STATED = (
    "Its spec states no limit with `holds=RESISTOR_SIZE` on a spread of Monte "
    "Carlo samples that vary `estimated`: it could state one of the spread "
    "that their mismatch gives what its use requires, as a divider's of its "
    "ratio"
)
# And a supply's, of its ports `vdd` and `vss`.
_NO_DROP_STATED = (
    "Its spec states no limit with `holds=SUPPLY_WIRING` on a drop of `vdd` or "
    "`vss`: it could state one from port to port, at the current that its use "
    "draws, as a power switch's of a supply that it passes on, but none yet "
    "of a drop within a net's wiring, which no bench measures"
)


class SpecHeldTest(unittest.TestCase):
    """The guidelines that only a spec's limit holds
    (proposals/done/pdk_rules.md, G28): a line each in the Guidelines part
    of a block that has what the guideline is of, OK where its spec states
    a limit that holds it, by what it states with the limit (`expect`'s
    `holds`), never by its label, Unchecked where it states none, never Not
    OK for that."""

    def test_a_spec_that_states_the_holding_limits(self) -> None:
        found = _held_lines(_circuit(("estimated", "estimated_res")), _held_reports())
        self.assertEqual(list(found), ["Top metal", "Resistor size"])
        self.assertEqual(
            found["Resistor size"],
            table.Line(
                "Resistor size",
                "Its spec's limits that state `holds=RESISTOR_SIZE`, on a spread "
                "of Monte Carlo samples that vary its resistors, before and "
                "after layout; A manual, 2, a guideline; for electrical "
                "performance",
                "Held by `spread: ratio_3sigma`, a spread of Monte Carlo "
                "samples that vary `estimated`",
                table.OK,
                "with Ledare's estimated resistor mismatch",
                "guideline",
            ),
        )
        self.assertEqual(found["Top metal"].status, table.OK)
        self.assertEqual(found["Top metal"].result, "Held by `drop: drop_budget`")
        self.assertEqual(found["Top metal"].basis, "guideline")
        self.assertEqual(
            found["Top metal"].by,
            "Its spec's limit, after layout, that states `holds=SUPPLY_WIRING`, "
            "on a drop of its supply or ground from port to port, which its "
            "wiring's extracted resistance adds to; A manual, 1, a guideline; "
            "for electrical performance",
        )

    def test_a_class_that_the_models_vary_is_held_by_every_holding_spread(
        self,
    ) -> None:
        found = _held_lines(_circuit(("drawn", "drawn_res")), _held_reports(tests=()))
        self.assertEqual(found["Resistor size"].status, table.OK)
        self.assertEqual(
            found["Resistor size"].result,
            "Held by `spread: ratio_3sigma`, a spread of Monte Carlo samples "
            "that vary `drawn`",
        )
        # It rests on no mismatch of Ledare's choosing.
        self.assertEqual(found["Resistor size"].resting, "")

    def test_a_spec_that_states_none_leaves_them_unchecked(self) -> None:
        """Unchecked, not Not OK, its result saying what the spec could
        state: no Monte Carlo test varies the resistors, and no limit bounds
        a drop."""
        found = _held_lines(
            _circuit(("estimated", "estimated_res")),
            _held_reports(drop=None, tests=()),
        )
        self.assertEqual(found["Resistor size"].status, table.UNCHECKED)
        self.assertEqual(
            found["Resistor size"].result,
            f"{_NONE_STATED}. `spread: ratio_3sigma` varies none of its resistors",
        )
        # Nothing that it holds rests on Ledare's estimate.
        self.assertEqual(found["Resistor size"].resting, "")
        self.assertEqual(found["Top metal"].status, table.UNCHECKED)
        self.assertEqual(found["Top metal"].result, _NO_DROP_STATED)

    def test_only_a_limit_that_states_it_holds_them(self) -> None:
        """A limit holds a guideline where it states `holds`, whatever its
        label: a statistic of samples that vary the resistors holds nothing
        of their accuracy unless the spec says so, as one that their
        mismatch moves may bound what it doesn't, an offset that a resistor
        without DC current leaves alone, and a label, even the one that
        once said so, `resistor_spread`, holds nothing; nor does a drop's
        `drop_budget` alone. Each Unchecked, saying what the spec could
        state. The core refuses `holds=RESISTOR_SIZE` on a mean
        (recording_tests.rs), so the table trusts it."""
        circuit = _circuit(("estimated", "estimated_res"))
        for label in ("resistor_spread", "ratio_3sigma", "offset_mean"):
            with self.subTest(label=label):
                found = _held_lines(circuit, _held_reports(label=label, holds=False))
                self.assertEqual(found["Resistor size"].status, table.UNCHECKED)
                self.assertEqual(found["Resistor size"].result, _NONE_STATED)
                self.assertEqual(found["Top metal"].status, table.UNCHECKED)
                self.assertEqual(found["Top metal"].result, _NO_DROP_STATED)
        # And a limit that states it holds it, whatever its label.
        found = _held_lines(circuit, _held_reports(label="offset_3sigma"))
        self.assertEqual(found["Resistor size"].status, table.OK)
        self.assertEqual(
            found["Resistor size"].result,
            "Held by `spread: offset_3sigma`, a spread of Monte Carlo samples "
            "that vary `estimated`",
        )

    def test_a_limit_must_state_it_at_every_evaluation(self) -> None:
        """An expectation that states `holds` at only some of its
        evaluations holds nothing, whichever passes: one stage's statement
        doesn't cover the other's evaluations, nor one condition's
        another's. Not followed, saying when it states it, as a spec that
        states it on a limit that holds nothing at the other evaluations is
        wrong."""
        circuit = _circuit(("estimated", "estimated_res"))
        unset = holds_pb2.HOLDS_UNSPECIFIED
        # The drop stated before layout and not after, where it holds.
        before, after = _held_reports()
        before[0].measurements.append(
            _measured(
                "test_drop", "drop_budget", 0.05, 0.1, holds=holds_pb2.SUPPLY_WIRING
            )
        )
        for measurement in after[0].measurements:
            if measurement.test == "test_drop":
                measurement.holds = unset
        found = _held_lines(circuit, (before, after))
        self.assertEqual(found["Top metal"].status, table.NOT_FOLLOWED)
        self.assertEqual(
            found["Top metal"].result,
            "`drop: drop_budget` states `holds=SUPPLY_WIRING` at only some of its "
            "evaluations (before layout, at every one; after layout, at none), "
            "so it holds nothing: a spec states it with every evaluation of the "
            "limit",
        )
        # The spread stated before layout and not after.
        before, after = _held_reports()
        for measurement in after[0].measurements:
            if measurement.test == "test_spread":
                measurement.holds = unset
        found = _held_lines(circuit, (before, after))
        self.assertEqual(found["Resistor size"].status, table.NOT_FOLLOWED)
        self.assertEqual(
            found["Resistor size"].result,
            "`spread: ratio_3sigma` states `holds=RESISTOR_SIZE` at only some of "
            "its evaluations (before layout, at every one; after layout, at "
            "none), so it holds nothing: a spec states it with every evaluation "
            "of the limit",
        )
        self.assertEqual(found["Top metal"].status, table.OK)
        # The drop stated at one condition after layout and not at another.
        before, after = _held_reports()
        other = _measured("test_drop", "drop_budget", 0.05, 0.1)
        other.condition.corner = "ss"
        after[0].measurements.append(other)
        found = _held_lines(circuit, (before, after))
        self.assertEqual(found["Top metal"].status, table.NOT_FOLLOWED)
        self.assertIn("(after layout, at some)", found["Top metal"].result)

    def test_what_leaves_them_unchecked_is_the_blocks(self) -> None:
        """A block without a spec, one whose target leaves its Monte Carlo
        tests out, and one that declines Ledare's estimate of its resistors'
        mismatch: each Unchecked, with why."""
        circuit = _circuit(("estimated", "estimated_res"))
        found = _held_lines(circuit, ([], []), spec=False)
        for line in found.values():
            self.assertEqual(line.status, table.UNCHECKED)
            self.assertEqual(
                line.result,
                "None: it has no spec, which would state the limit that holds it",
            )
        found = _held_lines(
            circuit,
            _held_reports(),
            _listed(unsimulated=("monte_carlo|slow",)),
        )
        self.assertEqual(found["Resistor size"].status, table.UNCHECKED)
        self.assertEqual(
            found["Resistor size"].result,
            "Its tests of Monte Carlo samples aren't simulated, as its BUILD.bazel "
            "lists: slow",
        )
        found = _held_lines(
            circuit,
            _held_reports(declined=True),
            _listed(estimates={"estimated_resistor_mismatch": "why"}),
        )
        self.assertEqual(found["Resistor size"].status, table.UNCHECKED)
        self.assertEqual(
            found["Resistor size"].result,
            "`spread: ratio_3sigma` varies none of its resistors. Its Monte "
            "Carlo tests leave `estimated` at nominal, as its BUILD.bazel "
            "declines Ledare's estimate: why",
        )
        self.assertEqual(
            found["Resistor size"].resting,
            "without Ledare's estimated resistor mismatch",
        )

    def test_a_resistor_that_no_monte_carlo_test_varies(self) -> None:
        """Unchecked, as the spec could state a limit of samples that vary
        it: a class that the models don't vary and that `chosen` doesn't
        name, as a spec without Monte Carlo tests deals no estimate."""
        found = _held_lines(_circuit(("fixed", "fixed_res")), _held_reports())
        self.assertEqual(found["Resistor size"].status, table.UNCHECKED)
        self.assertIn("vary `fixed`: it could state", found["Resistor size"].result)

    def test_a_holding_limit_that_falls_short(self) -> None:
        """Not followed, naming the limit, and what the block accepts of it
        after layout."""
        found = _held_lines(
            _circuit(("estimated", "estimated_res")),
            _held_reports(spread=0.03, drop=0.2),
            _listed(("postlayout|drop: drop_budget||a long feed",)),
        )
        self.assertEqual(found["Resistor size"].status, table.NOT_FOLLOWED)
        self.assertEqual(
            found["Resistor size"].result,
            "`spread: ratio_3sigma` falls short before layout. "
            "`spread: ratio_3sigma` falls short after layout",
        )
        self.assertEqual(found["Top metal"].status, table.NOT_FOLLOWED)
        self.assertEqual(
            found["Top metal"].result,
            "`drop: drop_budget` falls short after layout, which its exceptions "
            "file accepts: a long feed",
        )

    def test_a_limit_must_hold_at_every_stage_and_condition(self) -> None:
        """A spread that passes before layout and whose test errs after it,
        before it records a measurement, as the guard against samples that
        don't spread does, and a drop that passes at one condition while its
        test errs at another: each Not followed, with its test's error. A
        stage that doesn't evaluate a holding limit, with no error of its
        test, leaves the line Unchecked, saying so."""
        circuit = _circuit(("estimated", "estimated_res"))
        before, after = _held_reports()
        (extracted,) = after
        spread = [m for m in extracted.measurements if m.test == "test_spread"]
        for measurement in spread:
            extracted.measurements.remove(measurement)
        extracted.errors.add(
            test="test_spread",
            condition=measurement_pb2.Condition(
                corner="tt",
                temperature=Quantity(value=27, unit="degC"),
                vdd=Quantity(value=1.8, unit="V"),
            ),
            message="the samples don't spread",
        )
        extracted.errors.add(
            test="test_drop",
            condition=measurement_pb2.Condition(
                corner="ss",
                temperature=Quantity(value=125, unit="degC"),
                vdd=Quantity(value=1.62, unit="V"),
            ),
            message="no operating point",
        )
        found = _held_lines(circuit, (before, after))
        self.assertEqual(found["Resistor size"].status, table.NOT_FOLLOWED)
        self.assertEqual(
            found["Resistor size"].result,
            "`spread` [tt, 27 °C, vdd 1.8 V] errs after layout: the samples don't spread",
        )
        self.assertEqual(found["Top metal"].status, table.NOT_FOLLOWED)
        self.assertEqual(
            found["Top metal"].result,
            "`drop` [ss, 125 °C, vdd 1.62 V] errs after layout: no operating point",
        )
        del extracted.errors[:]
        found = _held_lines(circuit, (before, after))
        self.assertEqual(found["Resistor size"].status, table.UNCHECKED)
        self.assertEqual(
            found["Resistor size"].result,
            "Held by `spread: ratio_3sigma`, a spread of Monte Carlo samples "
            "that vary `estimated`. `spread: ratio_3sigma` isn't evaluated "
            "after layout",
        )
        drops = [m for m in extracted.measurements if m.test == "test_drop"]
        for measurement in drops:
            extracted.measurements.remove(measurement)
        before[0].measurements.append(
            _measured(
                "test_drop", "drop_budget", 0.05, 0.1, holds=holds_pb2.SUPPLY_WIRING
            )
        )
        found = _held_lines(circuit, (before, after))
        self.assertEqual(found["Top metal"].status, table.UNCHECKED)
        self.assertEqual(
            found["Top metal"].result,
            "`drop: drop_budget` isn't evaluated after layout",
        )

    def test_a_block_without_what_they_are_of_has_no_lines(self) -> None:
        """No resistor, no resistor's line; no port of supply or ground, no
        top metal's."""
        self.assertEqual(list(_held_lines(_circuit(), _held_reports())), ["Top metal"])
        self.assertEqual(
            list(
                _held_lines(_circuit(("drawn", "drawn_res"), ports=()), _held_reports())
            ),
            ["Resistor size"],
        )

    def test_the_guidelines_heading_counts_them(self) -> None:
        """In the Guidelines part of the table's lines, after the other
        guidelines, and counted in its heading by their ratings."""
        answers = signoff_pb2.Signoff()
        answers.CopyFrom(signoff_lib.load(pdk_lib.load("sky130A")))
        answers.spec_held_guidelines.extend([_TOP_METAL, _SIZE])
        reports = _reports()
        # A class whose cell sky130A's models vary.
        reports.circuit = _circuit(("poly_high", "sky130_fd_pr__res_high_po_0p35"))
        reports.spec, reports.postlayout = _held_reports(drop=None)
        found = table.lines(
            _BLOCK,
            "sky130A",
            answers,
            reports,
            _listed(unfinishing=_UNFINISHING),
            layout=True,
            spec=True,
        )
        guidelines = [line for line in found if line.basis == "guideline"]
        self.assertEqual(
            [(line.check, line.status) for line in guidelines[-2:]],
            [("Top metal", table.UNCHECKED), ("Resistor size", table.OK)],
        )
        ok = sum(line.status == table.OK for line in guidelines)
        self.assertEqual(
            table.heading("sky130A", guidelines, "guidelines"),
            f"## sky130A guidelines: {ok} OK, 1 Unchecked",
        )
        reports.circuit = None
        with self.assertRaisesRegex(ValueError, "no report of circuit"):
            table.lines(
                _BLOCK,
                "sky130A",
                answers,
                reports,
                _listed(unfinishing=_UNFINISHING),
                layout=True,
                spec=True,
            )


if __name__ == "__main__":
    unittest.main()
