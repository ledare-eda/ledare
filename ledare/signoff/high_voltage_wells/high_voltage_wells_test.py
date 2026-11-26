"""Tests high_voltage_wells.py: a cell's wells and the nets that their
shapes carry, which `Layout.finish` gives an n-well from the taps in it,
whether a marker covers them, each net's voltage from the
devices' terminals at a DC state and over an activity's period, each net
against the rule, and the report of a target, with voltages made up for it
and with an activity simulated in process; and the action's program
(high_voltage_wells_report.rs, through programs.py), on the inverter of
Ledare's electromigration tests on sky130A, simulated in process, and on
the cells of another top."""

from __future__ import annotations

import unittest
import unittest.mock
from collections.abc import Callable, Iterator, Mapping, Sequence
from typing import Any

import numpy as np

from ledare import units
from ledare.circuit import circuit_pb2
from ledare.layout import cell_pb2
from ledare.layout.cell import Cell
from ledare.layout.geometry import Rect
from ledare.layout.tech import Tech
from ledare.pdk import answers_files, pdk_pb2, signoff_pb2
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import signoff as signoff_lib
from ledare.pdk.pdk import PdkError
from ledare.signoff import fixtures, pool, pool_readings, programs
from ledare.signoff.electromigration.at import At
from ledare.signoff.electromigration.shapes import ElectromigrationError
from ledare.signoff.electromigration.simulation import (
    VoltageReadings,
    Voltages,
    VoltageWaveforms,
    conditions_of,
    simulated_voltages,
)
from ledare.signoff.electromigration.testing import (
    LogicSpec,
    inverter_layout,
    inverter_spec,
)
from ledare.signoff.high_voltage_wells import (
    high_voltage_wells,
    high_voltage_wells_program,
    high_voltage_wells_report_pb2,
)
from ledare.signoff.readings import Readings
from ledare.signoff.readings_pb2 import PoolReadings
from ledare.signoff.symmetry import operating_point
from ledare.spec.conditions import Condition
from ledare.spec.spec import Spec

GF180 = pdk_lib.load("gf180mcuD")
SKY130 = pdk_lib.load("sky130A")
RULE = signoff_lib.load(SKY130).high_voltage_wells.limits


def _read(
    spec: Spec[Any, Any] | None,
    target: str,
    read: Callable[[Spec[Any, Any], Sequence[Condition]], VoltageReadings],
) -> Readings:
    """The check's readings of `spec`, `target`'s, the pool's part what
    `read` gives, as a test builds them in process
    (signoff/pool_readings.py's `of_spec`)."""
    return pool_readings.of_spec(
        spec,
        target,
        spec.pdk.name if spec is not None else "",
        "high_voltage_wells",
        voltages=read,
    )


def _inverter() -> tuple[Cell, circuit_pb2.Package]:
    drawn = inverter_layout.draw(units.um(2), SKY130)
    return drawn.cell, drawn.schematic.package


def _sky130_spec() -> Spec[Any, Any]:
    return inverter_spec(celsius=90, pdk=SKY130, scales=(0.9, 1.0, 1.083))


class WellsTest(unittest.TestCase):
    def test_each_well_on_its_taps_net(self) -> None:
        """The inverter's PMOS's well, which vdd's tap ties."""
        cell, package = _inverter()
        (well,) = high_voltage_wells.wells(cell, package, RULE.well)
        self.assertEqual(well.net, "vdd")

    def test_the_fixtures_well(self) -> None:
        fixture = fixtures.high_voltage_well(SKY130, RULE)
        (well,) = high_voltage_wells.wells(fixture.cell, fixture.package, "nwell")
        self.assertEqual(well.net, "w")

    def test_a_well_without_a_tap_is_an_error(self) -> None:
        """A well whose shapes carry no net, which `finish` gives none that
        no tap ties; the check reads the well's net, never the taps, so a
        tap in a well that carries none ties nothing here."""
        for tapped in (False, True):
            with self.subTest(tapped=tapped):
                cell = Cell("t")
                cell.add("nwell", Rect(0, 0, 1000, 1000))
                if tapped:
                    cell.add("tap", Rect(100, 100, 200, 200), "a")
                with self.assertRaisesRegex(
                    high_voltage_wells.HighVoltageWellsError,
                    r"t's nwell at \(0, 0\) um has no tap",
                ):
                    high_voltage_wells.wells(
                        cell, circuit_pb2.Package(top="t"), "nwell"
                    )

    def test_a_finished_well_whose_drawing_named_a_net_has_no_tap(self) -> None:
        """A well that no tap ties is the check's error though its drawing
        named w's net for it, a net that a tap of the cell ties another well
        to: `finish` gives it none, so that no net stands in for its missing
        tap. The well is written into the cell of the fixture's layout
        before it is finished."""
        layout = fixtures.high_voltage_well_layout(SKY130)
        layout.cell.add(
            "nwell", Rect(50_000, 0, 52_000, 2_000), "w", cell_pb2.Shape.BLOCK
        )
        cell = layout.finish()
        with self.assertRaisesRegex(
            high_voltage_wells.HighVoltageWellsError,
            r"nwell at \(50, 0\) um has no tap",
        ):
            high_voltage_wells.wells(cell, layout.schematic.package, RULE.well)

    def test_touching_shapes_are_one_well(self) -> None:
        """Each well on the net that its shapes carry, one of them at least,
        as `finish` gives an n-well its taps' net."""
        cell = Cell("t")
        cell.add("nwell", Rect(0, 0, 1000, 1000), "a")
        cell.add("nwell", Rect(1000, 0, 2000, 500))
        cell.add("nwell", Rect(3000, 0, 4000, 500), "b")
        found = high_voltage_wells.wells(cell, circuit_pb2.Package(top="t"), "nwell")
        self.assertEqual([(len(w.rects), w.net) for w in found], [(2, "a"), (1, "b")])

    def test_a_well_on_two_nets_is_an_error(self) -> None:
        cell = Cell("t")
        cell.add("nwell", Rect(0, 0, 1000, 1000), "a")
        cell.add("nwell", Rect(1000, 0, 2000, 500), "b")
        with self.assertRaisesRegex(
            high_voltage_wells.HighVoltageWellsError,
            r"t's nwell at \(0, 0\) um has taps of a, b",
        ):
            high_voltage_wells.wells(cell, circuit_pb2.Package(top="t"), "nwell")

    def test_a_placed_blocks_well_as_the_cell_names_it(self) -> None:
        """A placed block's well on its net as the cell names it (`Nets`):
        a port by the net that its instance joins it to, another net by its
        path; and a well of the cell's own that touches one of the block's,
        one well, on the net that both carry."""
        child = Cell("child")
        child.add("nwell", Rect(0, 0, 1000, 1000), "vdd")
        child.add("nwell", Rect(3000, 0, 4000, 1000), "body")
        child.freeze()
        top = Cell("t")
        top.place("X1", child)
        top.add("nwell", Rect(-1000, 0, 0, 1000), "vdda")
        top.freeze()
        joined = circuit_pb2.Instance(
            name="X1",
            module="child",
            connections=[circuit_pb2.Connection(port="vdd", net="vdda")],
        )
        package = circuit_pb2.Package(
            top="t",
            modules=[
                circuit_pb2.Module(
                    name="t", netlist=circuit_pb2.Netlist(instances=[joined])
                ),
                circuit_pb2.Module(name="child", netlist=circuit_pb2.Netlist()),
            ],
        )
        found = high_voltage_wells.wells(top, package, "nwell")
        self.assertEqual(
            [(len(w.rects), w.net) for w in found], [(2, "vdda"), (1, "X1/body")]
        )

    def test_every_well_that_the_check_counts(self) -> None:
        """Each well, of touching shapes one, tied by a tap or not, so that
        a well that no tap ties is the check's to find."""
        cell = Cell("t")
        self.assertEqual(high_voltage_wells.well_count(cell), 0)
        cell.add("nwell", Rect(0, 0, 1000, 1000))
        self.assertEqual(high_voltage_wells.well_count(cell), 1)
        cell.add("nwell", Rect(1000, 0, 2000, 500))
        self.assertEqual(high_voltage_wells.well_count(cell), 1)
        cell.add("nwell", Rect(3000, 0, 4000, 500))
        cell.add("tap", Rect(3100, 100, 3200, 200), "b")
        self.assertEqual(high_voltage_wells.well_count(cell), 2)
        inverter, _ = _inverter()
        self.assertEqual(high_voltage_wells.well_count(inverter), 1)

    def test_a_live_cell_of_two_cells_of_one_name(self) -> None:
        """Two different cells of one name, each with a well, placed in the
        live cell: each well counted, as `Cell.flat` gives their shapes,
        though no library could hold both."""
        top = Cell("t")
        for index in range(2):
            child = Cell("child")
            child.add("nwell", Rect(0, 0, 10 + index, 10), "w")
            child.freeze()
            top.place(f"X{index}", child).move(100 * index, 0)
        self.assertEqual(high_voltage_wells.well_count(top), 2)


class AtScaleTest(unittest.TestCase):
    def test_no_conditions_read_no_scale(self) -> None:
        """Of no conditions, none, whatever the scale, as the Python read
        none to compare."""
        self.assertEqual(high_voltage_wells.at_scale([], 10**400), [])


class CoveredTest(unittest.TestCase):
    def test_a_well_is_covered_where_the_markers_cover_every_shape(self) -> None:
        well = high_voltage_wells.Well(
            (Rect(0, 0, 1000, 1000), Rect(1000, 0, 2000, 500)), "w"
        )
        self.assertTrue(high_voltage_wells.covered(well, [Rect(-10, -10, 2010, 1010)]))
        self.assertTrue(
            high_voltage_wells.covered(
                well, [Rect(0, 0, 1500, 1000), Rect(1400, 0, 2000, 500)]
            )
        )
        self.assertFalse(high_voltage_wells.covered(well, [Rect(0, 0, 1990, 1000)]))
        self.assertFalse(high_voltage_wells.covered(well, []))

    def test_markers_pulled_until_the_well_is_covered(self) -> None:
        """No marker is pulled once the well is covered, as the Python's
        loop returned first: one that would raise is never reached."""
        well = high_voltage_wells.Well((Rect(0, 0, 20, 20),), "w")

        def markers() -> Iterator[Rect]:
            yield Rect(0, 0, 20, 20)
            raise ValueError("past the covering marker")

        self.assertTrue(high_voltage_wells.covered(well, markers()))

    def test_markers_iterated_once(self) -> None:
        """The markers' `__iter__` is called once, as the Python's `for`
        called it, of an iterator whose own counts."""
        well = high_voltage_wells.Well((Rect(0, 0, 20, 20),), "w")
        calls: list[int] = []

        class Counted:
            def __init__(self) -> None:
                self.left = [Rect(0, 0, 10, 20), Rect(10, 0, 20, 20)]

            def __iter__(self) -> Counted:
                calls.append(1)
                return self

            def __next__(self) -> Rect:
                if not self.left:
                    raise StopIteration
                return self.left.pop(0)

        self.assertTrue(high_voltage_wells.covered(well, Counted()))
        self.assertEqual(len(calls), 1)


def _at_nets(volts: Mapping[str, float]) -> dict[At, dict[str, float]]:
    return {At("midway", "tt"): dict(volts)}


class FindingsTest(unittest.TestCase):
    WELL = high_voltage_wells.Well((Rect(0, 0, 1000, 1000),), "w")

    def test_a_net_above_the_rule_without_the_marker_falls_short(self) -> None:
        (found,) = high_voltage_wells.findings(
            RULE, [self.WELL], [], _at_nets({"w": 3.3}), {}
        )
        self.assertEqual((found.item, found.wells, found.marked), ("w", 1, 0))
        self.assertTrue(found.high and found.falls_short)
        self.assertEqual((found.x_um, found.y_um, found.state), (0, 0, "midway"))

    def test_with_the_marker_or_within_the_rule_it_doesnt(self) -> None:
        (marked,) = high_voltage_wells.findings(
            RULE, [self.WELL], [Rect(0, 0, 1000, 1000)], _at_nets({"w": 3.3}), {}
        )
        self.assertTrue(marked.high)
        self.assertFalse(marked.falls_short)
        self.assertEqual(marked.marked, 1)
        # A 1.8 V well at the nominal supply, at the rule's voltage within
        # the operating point's tolerance.
        (within,) = high_voltage_wells.findings(
            RULE, [self.WELL], [], _at_nets({"w": 1.8 * (1 + 5e-7)}), {}
        )
        self.assertFalse(within.high or within.falls_short)
        self.assertFalse(within.HasField("time_s"))

    def test_over_a_period_its_highest_within_the_transients_tolerance(
        self,
    ) -> None:
        """A period's peak above a DC state's is the net's highest, with how
        far into the period it is; within the transient's reltol of the
        rule's voltage it is within the rule, as no DC state would be."""
        peak = high_voltage_wells.Peak(1.8 * (1 + 5e-4), 2e-9)
        (found,) = high_voltage_wells.findings(
            RULE,
            [self.WELL],
            [],
            _at_nets({"w": 1.7}),
            {At("cycling", "tt"): {"w": peak}},
        )
        self.assertEqual((found.state, found.time_s), ("cycling", 2e-9))
        self.assertAlmostEqual(found.volts, peak.volts)
        self.assertFalse(found.high or found.falls_short)
        (above,) = high_voltage_wells.findings(
            RULE,
            [self.WELL],
            [],
            {},
            {At("cycling", "tt"): {"w": high_voltage_wells.Peak(2.0, 1e-9)}},
        )
        self.assertTrue(above.high and above.falls_short)

    def test_a_net_that_no_state_gives_is_an_error(self) -> None:
        with self.assertRaisesRegex(
            high_voltage_wells.HighVoltageWellsError, "no voltage of w"
        ):
            high_voltage_wells.findings(RULE, [self.WELL], [], _at_nets({"v": 1.0}), {})
        with self.assertRaisesRegex(
            high_voltage_wells.HighVoltageWellsError, "no voltage of w"
        ):
            high_voltage_wells.findings(
                RULE,
                [self.WELL],
                [],
                {},
                {At("cycling", "tt"): {"v": high_voltage_wells.Peak(1.0, 0.0)}},
            )


class NetVoltagesTest(unittest.TestCase):
    def test_each_net_from_a_terminal_on_it(self) -> None:
        cell, package = _inverter()
        spec = _sky130_spec()
        devices = operating_point.flat_devices(spec.dut)
        volts: Voltages = {
            "MP": {"d": 0.9, "g": 0.9, "s": 1.8, "b": 1.8},
            "MN": {"d": 0.9, "g": 0.9, "s": 0.0, "b": 0.0},
        }
        found = high_voltage_wells.net_voltages(package, devices, cell, volts)
        self.assertEqual(found, {"y": 0.9, "a": 0.9, "vdd": 1.8, "vss": 0.0})

    def test_each_nets_highest_over_a_period(self) -> None:
        cell, package = _inverter()
        devices = operating_point.flat_devices(_sky130_spec().dut)
        times = np.array([1e-9, 1.5e-9, 2e-9])
        low, rail = np.zeros(3), np.full(3, 1.8)
        output = np.array([0.0, 2.0, 1.8])
        period = VoltageWaveforms(
            times,
            {
                "MP": {"d": output, "g": low, "s": rail, "b": rail},
                "MN": {"d": output, "g": low, "s": low, "b": low},
            },
        )
        found = high_voltage_wells.net_peaks(package, devices, cell, period)
        self.assertEqual(found["y"].volts, 2.0)
        self.assertAlmostEqual(found["y"].into_s, 0.5e-9, delta=1e-21)
        self.assertEqual(found["vdd"], high_voltage_wells.Peak(1.8, 0.0))


def _made_up(volts: float) -> Any:
    def read(spec: Spec[Any, Any], conditions: Sequence[Condition]) -> VoltageReadings:
        states: dict[At, Voltages] = {
            At("midway", condition.describe()): {
                "MP": {"d": 0.9, "g": 0.9, "s": volts, "b": volts},
                "MN": {"d": 0.9, "g": 0.9, "s": 0.0, "b": 0.0},
            }
            for condition in conditions
        }
        return VoltageReadings(states, {})

    return read


def _cycling(spec: Spec[Any, Any], conditions: Sequence[Condition]) -> VoltageReadings:
    """The inverter's input cycling at each of `conditions`, its supply at
    the condition's, and its output kicked 0.4 V above it."""
    times = np.array([1e-9, 1.5e-9, 2e-9])
    periods: dict[At, VoltageWaveforms] = {}
    for c in conditions:
        low, rail = np.zeros(3), np.full(3, c.vdd)
        output = np.array([0.0, c.vdd + 0.4, c.vdd])
        periods[At("cycling", c.describe())] = VoltageWaveforms(
            times,
            {
                "MP": {"d": output, "g": low, "s": rail, "b": rail},
                "MN": {"d": output, "g": low, "s": low, "b": low},
            },
        )
    return VoltageReadings({}, periods)


class MeasureTargetTest(unittest.TestCase):
    def test_a_cell_without_a_well_reads_nothing(self) -> None:
        """Nothing is at risk, whatever the spec declares, a block without
        one too: the check reads nothing, and reports no reason that it has
        nothing to read."""

        def nothing(
            spec: Spec[Any, Any], conditions: Sequence[Condition]
        ) -> VoltageReadings:
            raise AssertionError("read")

        answer = signoff_lib.load(SKY130).high_voltage_wells
        for spec in (None, _sky130_spec()):
            report = high_voltage_wells.measure_target(
                Cell("t"),
                circuit_pb2.Package(top="t"),
                SKY130,
                answer,
                _read(spec, "//t", nothing),
                "//t",
            )
            self.assertEqual(
                (report.well_count, report.unchecked, report.error), (0, "", "")
            )
            self.assertEqual((report.rule.well, list(report.wells)), ("nwell", []))

    def test_a_well_that_no_tap_ties_is_its_error(self) -> None:
        """A cell whose only well no tap ties has a well: with a DC state,
        the check finds it on no net, its error, which no count of zero
        hides."""
        cell = Cell("t")
        cell.add("nwell", Rect(0, 0, 1000, 1000))
        answer = signoff_lib.load(SKY130).high_voltage_wells
        report = high_voltage_wells.measure_target(
            cell,
            circuit_pb2.Package(top="t"),
            SKY130,
            answer,
            _read(_sky130_spec(), "//t", _made_up(1.8)),
            "//t",
        )
        self.assertEqual(report.well_count, 1)
        self.assertIn("t's nwell at (0, 0) um has no tap", report.error)

    def test_what_has_nothing_to_read_is_unchecked(self) -> None:
        """As signoff/pool_measuring_test.py holds it, by the check's
        answer:
        gf180mcuD's, unchecked."""
        cell, package = _inverter()
        report = high_voltage_wells.measure_target(
            cell,
            package,
            GF180,
            signoff_lib.load(GF180).high_voltage_wells,
            _read(inverter_spec(), "//t", _made_up(1.8)),
            "//t",
        )
        self.assertIn(
            "gf180mcuD answers it unchecked: GF180MCU marks", report.unchecked
        )

    def test_at_the_rules_supply(self) -> None:
        """vdd's well at the supply that sky130A's rule states, the use's
        nominal, 1.8 V, which the rule's 1.8 V doesn't hold; at 1.95 V, as
        at 1.083 of the supply, it would fall short."""
        cell, package = _inverter()
        answer = signoff_lib.load(SKY130).high_voltage_wells
        report = high_voltage_wells.measure_target(
            cell,
            package,
            SKY130,
            answer,
            _read(_sky130_spec(), "//t", _made_up(1.8)),
            "//t",
        )
        self.assertEqual(report.error, "")
        self.assertIn("vdd 1.8 V", report.conditions)
        self.assertNotIn("1.949", report.conditions)
        (vdd,) = report.wells
        self.assertEqual((vdd.item, vdd.high, vdd.falls_short), ("vdd", False, False))
        report = high_voltage_wells.measure_target(
            cell,
            package,
            SKY130,
            answer,
            _read(_sky130_spec(), "//t", _made_up(1.95)),
            "//t",
        )
        (vdd,) = report.wells
        self.assertTrue(vdd.falls_short)

    def test_it_reads_the_whole_pool_and_holds_the_rules_supply(self) -> None:
        """The pool's every condition is read, as it was planned, and the
        nets at the rule's supply alone are held: vdd's well at 1.95 V at
        1.083 of the supply is a 1.8 V well."""
        cell, package = _inverter()
        asked: list[int] = []

        def read(
            spec: Spec[Any, Any], conditions: Sequence[Condition]
        ) -> VoltageReadings:
            asked.append(len(conditions))
            states: dict[At, Voltages] = {
                At("midway", c.describe()): {
                    "MP": {"d": 0.9, "g": 0.9, "s": c.vdd, "b": c.vdd},
                    "MN": {"d": 0.9, "g": 0.9, "s": 0.0, "b": 0.0},
                }
                for c in conditions
            }
            return VoltageReadings(states, {})

        report = high_voltage_wells.measure_target(
            cell,
            package,
            SKY130,
            signoff_lib.load(SKY130).high_voltage_wells,
            _read(_sky130_spec(), "//t", read),
            "//t",
        )
        self.assertEqual(asked, [75])
        (vdd,) = report.wells
        self.assertAlmostEqual(vdd.volts, 1.8)
        self.assertFalse(vdd.high or vdd.falls_short)

    def test_the_activities_at_the_rules_supply(self) -> None:
        """A spec that declares an activity and no DC state: vdd's well at
        its highest over the period at the rule's supply, 1.8 V, within the
        rule, where at 1.083 of it, 1.95 V, it would be above; its output's
        kick above the supply is on no well."""
        cell, package = _inverter()
        spec = inverter_spec(
            cls=LogicSpec, celsius=90, pdk=SKY130, scales=(0.9, 1.0, 1.083)
        )
        report = high_voltage_wells.measure_target(
            cell,
            package,
            SKY130,
            signoff_lib.load(SKY130).high_voltage_wells,
            _read(spec, "//t", _cycling),
            "//t",
        )
        self.assertEqual(report.error, "")
        self.assertEqual(
            (list(report.states), list(report.activities)), ([], ["cycling"])
        )
        (vdd,) = report.wells
        self.assertEqual((vdd.item, vdd.state), ("vdd", "cycling"))
        self.assertAlmostEqual(vdd.volts, 1.8)
        self.assertFalse(vdd.high or vdd.falls_short)
        self.assertTrue(vdd.HasField("time_s"))

    def test_an_activity_simulated_in_process(self) -> None:
        """The inverter's input cycling, as the pool's benches simulate it,
        at two conditions of the rule's supply: vdd's well at the supply
        over the period."""
        cell, package = _inverter()
        spec = inverter_spec(cls=LogicSpec, celsius=90, pdk=SKY130, scales=(1.0,))
        two = conditions_of(spec, Tech(SKY130), "//t")[:2]

        def read(spec: Spec[Any, Any], _: Sequence[Condition]) -> VoltageReadings:
            return simulated_voltages(spec, two)

        report = high_voltage_wells.measure_target(
            cell,
            package,
            SKY130,
            signoff_lib.load(SKY130).high_voltage_wells,
            _read(spec, "//t", read),
            "//t",
        )
        self.assertEqual(report.error, "")
        (vdd,) = report.wells
        self.assertEqual(vdd.state, "cycling")
        self.assertAlmostEqual(vdd.volts, 1.8, delta=1e-3)
        self.assertFalse(vdd.falls_short)

    def test_a_use_without_the_rules_supply_is_an_error(self) -> None:
        cell, package = _inverter()
        spec = inverter_spec(celsius=90, pdk=SKY130, scales=(0.9, 1.083))
        report = high_voltage_wells.measure_target(
            cell,
            package,
            SKY130,
            signoff_lib.load(SKY130).high_voltage_wells,
            _read(spec, "//t", _made_up(1.8)),
            "//t",
        )
        self.assertIn("states no supply at 1 of its nominal", report.error)

    def test_a_rule_without_a_supply_is_an_error(self) -> None:
        cell, package = _inverter()
        answer = signoff_pb2.HighVoltageWells()
        answer.CopyFrom(signoff_lib.load(SKY130).high_voltage_wells)
        answer.limits.ClearField("supply_scale")
        report = high_voltage_wells.measure_target(
            cell,
            package,
            SKY130,
            answer,
            _read(_sky130_spec(), "//t", _made_up(1.8)),
            "//t",
        )
        self.assertIn("states no supply at which to read", report.error)

    def test_an_answer_by_a_deck_is_an_error(self) -> None:
        cell, package = _inverter()
        answer = signoff_pb2.HighVoltageWells(
            deck=pdk_pb2.DeckRules(deck=pdk_pb2.DeckRules.MAGIC_DRC)
        )
        report = high_voltage_wells.measure_target(
            cell,
            package,
            SKY130,
            answer,
            _read(_sky130_spec(), "//t", _made_up(1.8)),
            "//t",
        )
        self.assertIn("signoff.high_voltage_wells) is answered by a deck", report.error)


def _run(
    cells: bytes, circuit: bytes, readings: bytes
) -> high_voltage_wells_report_pb2.HighVoltageWellsReport:
    """The report that the action's program writes of `cells`, `circuit`
    and `readings` on sky130A, run as the action runs it (programs.py)."""
    found = programs.run(
        high_voltage_wells_program.PROGRAM,
        [
            "report",
            "--cells={cells}",
            "--circuit={circuit}",
            "--pdk=sky130A",
            "--descriptor={descriptor}",
            "--signoff={signoff}",
            "--block=//t",
            "--readings={readings}",
            f"--pool-answers={answers_files.path('sky130A', 'pool')}",
            "--report={report}",
        ],
        {
            "cells": cells,
            "circuit": circuit,
            "descriptor": SKY130.descriptor.SerializeToString(),
            "signoff": signoff_lib.file_of(SKY130).SerializeToString(),
            "readings": readings,
        },
        ["report"],
    )
    return high_voltage_wells_report_pb2.HighVoltageWellsReport.FromString(
        found["report"]
    )


class MainTest(unittest.TestCase):
    def test_the_action_on_the_inverter_simulated(self) -> None:
        """The action's program, given no pool, simulates the DC state in
        process at the nominal supply and writes the report: vdd's well at
        1.8 V, within the rule."""
        spec = inverter_spec(celsius=90, pdk=SKY130, scales=(1.0,))
        drawn = inverter_layout.draw(units.um(2), SKY130)
        # Its readings, simulated in process, as a sweep reads them,
        # written where its action would read them.
        readings = (
            pool_readings.in_process(spec, "//t", "sky130A", "high_voltage_wells", None)
            .complete()
            .SerializeToString(deterministic=True)
        )
        report = _run(
            drawn.cell.library("sky130A").SerializeToString(),
            spec.dut.package.SerializeToString(),
            readings,
        )
        self.assertEqual(report.error, "")
        (vdd,) = report.wells
        self.assertEqual((vdd.item, vdd.falls_short), ("vdd", False))
        self.assertAlmostEqual(vdd.volts, 1.8, places=4)

    def test_the_cells_of_another_top(self) -> None:
        """Cells of another top than the circuit's are refused, as pool.py's
        `_cells` refused them, before the readings are read."""
        cell = Cell("t")
        cell.add("nwell", Rect(0, 0, 1000, 1000), "a")
        package = circuit_pb2.Package(top="t")
        library = cell.library("sky130A")
        library.top = "other"
        with self.assertRaisesRegex(
            ValueError, r"/cells has the cells of other, not of t$"
        ):
            _run(library.SerializeToString(), package.SerializeToString(), b"\xff")

    def test_the_sign_off_file_before_the_cells(self) -> None:
        """A sweep's measure loads the PDK's sign-off file before it asks
        for the cells, as the Python's `measure` loaded its answer first:
        its refusal, not the missing cells'."""
        package = circuit_pb2.Package(top="t")
        given = pool.Given("//t", SKY130, package, None, Readings(PoolReadings()), None)
        refusal = PdkError("the sign-off file is refused")
        with (
            unittest.mock.patch.object(signoff_lib, "load", side_effect=refusal),
            self.assertRaisesRegex(PdkError, "the sign-off file is refused"),
        ):
            high_voltage_wells_program.measure(given)

    def test_an_uncovered_use_in_the_checks_own_words(self) -> None:
        """A sweep's report is the binding's, of what reading the pool
        raised that no source covers the use at a temperature: the check's
        error in its own words, which only the action's names a declined
        column in, of a number that `float` refuses too."""
        cell, package = _inverter()
        words = "no source covers sky130A at . °C"

        def raising(
            spec: Spec[Any, Any], conditions: Sequence[Condition]
        ) -> VoltageReadings:
            raise ElectromigrationError(words)

        readings = _read(_sky130_spec(), "//t", raising)
        given = pool.Given("//t", SKY130, package, cell, readings, None)
        found = high_voltage_wells_program.measure(given)
        expected = high_voltage_wells.measure_target(
            cell,
            package,
            SKY130,
            signoff_lib.load(SKY130).high_voltage_wells,
            _read(_sky130_spec(), "//t", raising),
            "//t",
        )
        self.assertEqual(found.error, words)
        self.assertEqual(found.SerializeToString(), expected.SerializeToString())


if __name__ == "__main__":
    unittest.main()
