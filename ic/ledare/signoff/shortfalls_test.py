"""Tests of what a sweep counts of the reports of the checks that read the
electromigration check's pool beside it: each report's shortfalls as the
target's known_violations keys them."""

from __future__ import annotations

import unittest

from ic.ledare import listing
from ic.ledare.signoff import shortfalls
from ic.ledare.signoff.high_voltage_wells import high_voltage_wells_report_pb2
from ic.ledare.signoff.poly_currents import poly_currents_report_pb2
from ic.ledare.signoff.resistor_currents import resistor_currents_report_pb2
from ic.ledare.signoff.voltages import voltages_report_pb2


def _kicked(
    item: str, volts: float, limit: float, *nodes: tuple[str, float, float]
) -> voltages_report_pb2.VoltageFinding:
    """An item at `volts` against `limit` over an activity's period, which
    each of `nodes`, a node, how far beyond its rail and its voltage, may
    put there: a forward bias a PMOS's, as a node kicked above vdd puts it
    there, and any other quantity an NMOS's."""
    device, _, quantity = item.partition(": ")
    return voltages_report_pb2.VoltageFinding(
        item=item,
        device=device,
        kind="pmos" if quantity.startswith("forward") else "nmos",
        quantity=quantity,
        volts=volts,
        limit_v=limit,
        ratio=volts / limit,
        over=volts > limit,
        state="cycling",
        condition="ss, 90 °C, vdd 1.949 V",
        time_s=0.25e-9,
        causes=[
            voltages_report_pb2.VoltageCause(node=node, beyond_v=beyond, volts=at)
            for node, beyond, at in nodes
        ],
    )


class VoltagesTest(unittest.TestCase):
    def test_by_the_node_and_the_cause_as_the_target_lists_them(self) -> None:
        """Five items over their figures are four entries: `y`'s overshoot,
        which puts two there, one of them with `x`, as far, a PMOS's forward
        bias by `y`, `z`'s overshoot, and an item that no node puts there,
        by its item; an item within its figure is none."""
        report = voltages_report_pb2.VoltagesReport(
            cell="block",
            pdk="sky130A",
            supply_v=1.9494,
            transients=[
                _kicked("M1: V_GS", 2.2, 1.95, ("y", 0.25, 2.199)),
                _kicked("M1: V_GD", 2.1, 1.95, ("x", 0.15, 2.099), ("y", 0.151, 2.099)),
                _kicked("M2: V_DS", 2.0, 1.95, ("z", 0.3, -0.3)),
                _kicked("M3: forward V_DB", 0.15, 0.1, ("y", 0.2, 2.149)),
                _kicked("M4: V_GS", 1.0, 1.95),
                _kicked("M5: V_DS", 2.05, 1.95),
            ],
        )
        self.assertEqual(
            shortfalls.voltages(report, {}),
            ["y: PMOS forward bias", "y: overshoot", "z: overshoot", "M5: V_DS"],
        )

    def test_an_item_that_no_entry_accepts_by_its_item(self) -> None:
        """An item infinitely over its figure, which no node's entry
        accepts, and a class's supply over its figure, which no node puts
        there, each by its item."""
        report = voltages_report_pb2.VoltagesReport(
            cell="block",
            pdk="sky130A",
            supply_v=1.98,
            supplies=[
                voltages_report_pb2.VoltageFinding(
                    item="core: supply",
                    quantity="supply",
                    volts=1.98,
                    limit_v=1.95,
                    ratio=1.98 / 1.95,
                    over=True,
                )
            ],
            transients=[_kicked("M1: forward V_DB", 0.2, 0.1, ("y", 0.2, 2.2))],
        )
        report.transients[0].ratio = float("inf")
        report.transients[0].over = True
        self.assertEqual(
            shortfalls.voltages(report, {}), ["M1: forward V_DB", "core: supply"]
        )

    def test_held_to_the_blocks_own_figure_for_its_transients(self) -> None:
        """An item that the block's own figure for its class's transients
        holds and that meets it counts no entry, as the voltage test needs
        none for it; a forward bias, which no such figure holds, still
        counts; and the report that the sweep records is the check's, the
        figure applied to a copy."""
        report = voltages_report_pb2.VoltagesReport(
            cell="block",
            pdk="sky130A",
            supply_v=1.9494,
            transients=[
                _kicked("M1: V_GS", 2.1, 1.95, ("y", 0.15, 2.099)),
                _kicked("M3: forward V_DB", 0.15, 0.1, ("y", 0.2, 2.149)),
            ],
        )
        for finding in report.transients:
            finding.device_class = "core"
            finding.beyond_v = finding.volts - 0.004
            finding.past.CopyFrom(
                voltages_report_pb2.TimePast(fraction=0.03, seconds=6e-11)
            )
        self.assertEqual(
            shortfalls.voltages(report, {}), ["y: PMOS forward bias", "y: overshoot"]
        )
        figures = {"core": listing.TransientFigure(1.1, 0.05, "a test's")}
        self.assertEqual(shortfalls.voltages(report, figures), ["y: PMOS forward bias"])
        self.assertTrue(report.transients[0].over)
        self.assertFalse(report.transients[0].HasField("transient_figure"))

    def test_none_within_the_figures(self) -> None:
        report = voltages_report_pb2.VoltagesReport(
            supply_v=1.8, transients=[_kicked("M4: V_GS", 1.0, 1.95)]
        )
        self.assertEqual(shortfalls.voltages(report, {}), [])


class ResistorCurrentsTest(unittest.TestCase):
    def test_each_resistor_over_its_figure_at_a_dc_state(self) -> None:
        """Not their peaks over the activities, which the check leaves
        unchecked."""
        finding = resistor_currents_report_pb2.ResistorCurrentFinding
        report = resistor_currents_report_pb2.ResistorCurrentsReport(
            resistors=[
                finding(item="R1", ratio=3.9, over=True),
                finding(item="R2", ratio=0.5),
            ],
            transients=[finding(item="R2", ratio=2.0, over=True)],
        )
        self.assertEqual(shortfalls.resistor_currents(report, {}), ["R1"])


class HighVoltageWellsTest(unittest.TestCase):
    def test_each_net_whose_wells_the_marker_doesnt_cover(self) -> None:
        finding = high_voltage_wells_report_pb2.WellFinding
        report = high_voltage_wells_report_pb2.HighVoltageWellsReport(
            wells=[
                finding(item="vdd", high=True, falls_short=True),
                finding(item="vhv", high=True),
                finding(item="vss"),
            ]
        )
        self.assertEqual(shortfalls.high_voltage_wells(report, {}), ["vdd"])

    def test_each_net_whose_poly_is_over_its_figure(self) -> None:
        report = poly_currents_report_pb2.PolyCurrentsReport(
            nets=[
                poly_currents_report_pb2.PolyNet(item="vdd", over=True),
                poly_currents_report_pb2.PolyNet(item="vss", over=False),
            ]
        )
        self.assertEqual(shortfalls.poly_currents(report, {}), ["vdd"])


if __name__ == "__main__":
    unittest.main()
