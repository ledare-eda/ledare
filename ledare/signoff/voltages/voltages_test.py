"""Tests voltages.py, the check through its extension, of what Python that
stays gives it: of the use's highest supply against each class, that every
kind of device that the check holds has its classes held
(circuit/devices.py's `KINDS`) and that the cap on a test's supplies
(spec/conditions.py's `supply_cap`) is its figure; how an item names a
placed block's device (items.py's `device`); the report of a target of a
spec, of the inverter of Ledare's electromigration tests, with voltages made
up for it or simulated in process, and of Ledare's estimates; the junctions
that a block's modules state forward-biased; that the crate's constants are
Python's; what the crate's binding takes as the Python did, of what passes
through it; and the action's program (voltages_report.rs), through
programs.py. A device's quantities, the figures that hold them on both
PDKs, the use's highest supply against each class, `held`, each device's
worst at the DC states and over the periods, the nodes that put a quantity
where it is, its time past its figure, parts 1 to 3 at once, the report of a
block without a spec or without a device, and what the Python did that the
crate does itself, on plain data, are voltages_tests.rs's."""

from __future__ import annotations

import dataclasses
import struct
import unittest
from collections.abc import Callable, Sequence
from typing import Any

import numpy as np
from google.protobuf.message import DecodeError

from ledare.circuit import circuit_pb2
from ledare.circuit import devices as circuit_devices
from ledare.layout.tech import Tech
from ledare.pdk import (
    answers_files,
    check_estimates,
    estimate_part_pb2,
    pdk_pb2,
    voltages_estimates_listing,
)
from ledare.pdk import pdk as pdk_lib
from ledare.quantity.quantity import Quantity, QuantityError, value_in
from ledare.schematic.intents import ForwardBiased
from ledare.schematic.schematic import Block, Netlist, ground, inp, out
from ledare.signoff import items, pool_readings, programs
from ledare.signoff.electromigration.at import At
from ledare.signoff.electromigration.shapes import ElectromigrationError
from ledare.signoff.electromigration.simulation import (
    VoltageReadings,
    VoltageWaveforms,
    conditions_of,
    simulated_voltages,
)
from ledare.signoff.electromigration.testing import (
    BiasedSpec,
    LogicSpec,
    inverter_spec,
)
from ledare.signoff.electromigration.testing_pb2 import Use
from ledare.signoff.readings import Readings
from ledare.signoff.readings_pb2 import PoolReadings
from ledare.signoff.voltages import (
    _voltages,
    voltages,
    voltages_program,
    voltages_report_pb2,
)
from ledare.sim.tolerances import TRANSIENT_RELTOL
from ledare.spec.conditions import SUPPLY_CLASS, Condition, supply_cap
from ledare.spec.spec import Spec

GF180 = pdk_lib.load("gf180mcuD")
SKY130 = pdk_lib.load("sky130A")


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
        "voltages",
        voltages=read,
    )


def _mosfet(
    polarity: circuit_pb2.Polarity, device_class: str = "core"
) -> circuit_pb2.Device:
    return circuit_pb2.Device(
        name="M1",
        mosfet=circuit_pb2.Mosfet(
            d="d", g="g", s="s", b="b", device_class=device_class, polarity=polarity
        ),
    )


NMOS = _mosfet(circuit_pb2.NMOS)
PMOS = _mosfet(circuit_pb2.PMOS)
RESISTOR = circuit_pb2.Device(
    name="R1", pdk_resistor=circuit_pb2.PdkResistor(device_class="poly_high")
)
CAPACITOR = circuit_pb2.Device(
    name="C1", pdk_capacitor=circuit_pb2.PdkCapacitor(device_class="mim")
)
DIODE = circuit_pb2.Device(
    name="D1", pdk_diode=circuit_pb2.PdkDiode(device_class="ndiode")
)


def _limits(pdk: pdk_lib.Pdk) -> pdk_pb2.VoltageFigures:
    return pdk.descriptor.signoff.voltages.limits


class SupplyTest(unittest.TestCase):
    """Part 1: the use's highest supply against each class of the block's
    devices, of what Python that stays holds."""

    def test_every_kind_that_the_check_holds_has_its_classes_held(self) -> None:
        """Each kind of device that the check holds (`DEVICES`) names a field
        of the voltage figures, by which part 1 holds its classes, and each
        field of classes' figures is a kind's, so that a new kind of the
        PDK's devices can't go unheld; a device of each reaches part 1."""
        descriptor = pdk_pb2.VoltageFigures.DESCRIPTOR
        assert descriptor is not None
        classes = {f.name for f in descriptor.fields if f.message_type is not None}
        fields = [circuit_devices.KINDS[k].voltage_figures for k in voltages.DEVICES]
        self.assertNotIn(None, fields)
        self.assertEqual(set(fields), classes)
        found = voltages.supply_findings(
            _limits(SKY130), [NMOS, RESISTOR, CAPACITOR, DIODE], 1.8
        )
        self.assertEqual(
            [f.device_class for f in found], ["core", "poly_high", "mim", "ndiode"]
        )

    def test_the_cap_on_a_tests_supplies_is_this_figure(self) -> None:
        """On each PDK, the cap on the supplies that a test states
        (`conditions.supply_cap`) is the figure to which this part holds a
        use's highest supply, of the core class's NMOS and PMOS alike."""
        for pdk in (SKY130, GF180):
            with self.subTest(pdk=pdk.name):
                cap = supply_cap(pdk, SUPPLY_CLASS)
                assert cap is not None
                (found,) = voltages.supply_findings(
                    _limits(pdk), [NMOS, PMOS], cap.highest
                )
                self.assertEqual(found.limit_v, cap.highest)
                self.assertFalse(found.over)


class TerminalsTest(unittest.TestCase):
    """Part 2's items, of what Python that stays holds."""

    def test_a_placed_blocks_device_is_named_by_its_instances(self) -> None:
        """As the matching test names a placed block's group: the path of its
        instances, "/" between them, and ":" (items.py's `device`, which a
        finding of a placed block's device is named by in
        voltages_tests.rs)."""
        self.assertEqual(items.device((), "M3"), "M3")
        self.assertEqual(items.device(("X1",), "M3"), "X1:M3")
        self.assertEqual(items.device(("X1", "X3"), "M3"), "X1/X3:M3")


def _midway(spec: Spec[Any, Any], conditions: Sequence[Condition]) -> VoltageReadings:
    """The inverter's input at half the supply at every condition, its
    output at a third of it."""
    return VoltageReadings(
        {
            At("midway", c.describe()): {
                "MP": {"d": c.vdd / 3, "g": c.vdd / 2, "s": c.vdd, "b": c.vdd},
                "MN": {"d": c.vdd / 3, "g": c.vdd / 2, "s": 0.0, "b": 0.0},
            }
            for c in conditions
        },
        {},
    )


class MeasureTargetTest(unittest.TestCase):
    """A target's report, as its action writes it."""

    def test_a_dc_state_on_gf180mcuD(self) -> None:
        """Every condition of the electromigration check's pool, the highest
        supply 3.63 V, within its figures; the MOSFETs' figures, the
        junctions' unchecked."""
        spec = inverter_spec()
        report = voltages.measure_target(
            spec.dut.package,
            GF180,
            _read(spec, "//t:inverter", _midway),
            "//t:inverter",
        )
        self.assertEqual((report.error, report.unchecked), ("", ""))
        self.assertEqual(list(report.declared), ["the DC state midway"])
        self.assertEqual(report.no_activity, "the inverter held midway, biased at DC")
        self.assertEqual(report.kind, pdk_pb2.VoltageFigures.RELIABILITY)
        self.assertIn("GF180MCU design manual, 14.1", report.source)
        self.assertTrue(
            all(
                "6.2(c)" not in source for f in report.terminals for source in f.sources
            )
        )
        self.assertAlmostEqual(report.supply_v, 3.63)
        self.assertEqual(list(report.states), ["midway"])
        self.assertEqual(list(report.activities), [])
        self.assertEqual([f.item for f in report.supplies], ["core: supply"])
        self.assertEqual(len(report.terminals), 2 * len(voltages.MOSFET))
        self.assertEqual(report.terminals[0].item, "MN: V_GS")
        self.assertFalse(any(f.over for f in [*report.supplies, *report.terminals]))
        gs = report.terminals[0]
        self.assertEqual(gs.condition, "tt, 125 °C, vdd 3.63 V")
        self.assertEqual(gs.kind, "nmos")
        self.assertIn("vdd 2.97, 3.3 and 3.63 V", report.conditions)

    def test_sky130A_at_1_1_of_its_supply(self) -> None:
        """Part 1 fails a use at 1.1 of 1.8 V, which part 2's states don't
        reach; the gate to body is unchecked."""
        spec = inverter_spec(celsius=90, pdk=SKY130)
        report = voltages.measure_target(
            spec.dut.package,
            SKY130,
            _read(spec, "//t:inverter", _midway),
            "//t:inverter",
        )
        (core,) = report.supplies
        self.assertTrue(core.over)
        self.assertEqual(report.kind, pdk_pb2.VoltageFigures.MODEL_VALIDITY)
        over = [f.item for f in report.terminals if f.over]
        self.assertEqual(over, [])
        gb = next(f for f in report.terminals if f.item == "MN: V_GB")
        self.assertEqual(gb.unchecked, "SkyWater's ranges give none")

    def test_an_estimate_holds_each_device_and_part_1_the_pdks_figures(
        self,
    ) -> None:
        """Where the answers that the check reads are filled from one of
        Ledare's estimates, as sky130A's |V_GB|: each device's quantity that
        the filled figure holds is held to it and names it, with its value
        beyond its tolerance, which no other finding keeps; the report names
        the estimate by each figure that it fills, with how many items it
        held; and the use's highest supply is held to the PDK's figures
        alone, as the cap of a test's supplies is."""
        part = estimate_part_pb2.EstimatePart(
            name="estimated_gate_body_voltage",
            phrase="gate-to-body voltage",
            firmness=estimate_part_pb2.ROUGH,
            basis=estimate_part_pb2.OTHER_PDK_RULE,
        )
        core = part.signoff.voltages.limits.mosfets.add(device_class="core")
        for polarity in (core.nmos, core.pmos):
            polarity.gate_body.at_most.CopyFrom(Quantity(value=0.5, unit="V"))
        filled = check_estimates.filled(SKY130.descriptor.signoff, [part])
        spec = inverter_spec(celsius=90, pdk=SKY130)
        report = voltages.measure_target(
            spec.dut.package,
            SKY130,
            _read(spec, "//t:inverter", _midway),
            "//t:inverter",
            filled,
        )
        self.assertEqual(report.error, "")
        (supply,) = report.supplies
        self.assertEqual((supply.limit_v, supply.estimate), (1.95, ""))
        self.assertNotIn("V_GB", supply.bound)
        held = {f.item: f for f in report.terminals if f.estimate}
        self.assertEqual(sorted(held), ["MN: V_GB", "MP: V_GB"])
        for found in held.values():
            self.assertEqual(found.estimate, "estimated_gate_body_voltage")
            self.assertEqual((found.limit_v, found.unchecked), (0.5, ""))
            self.assertGreater(found.beyond_v, 0)
        self.assertTrue(any(f.over for f in held.values()))
        others = [f for f in [*report.supplies, *report.terminals] if not f.estimate]
        self.assertTrue(others)
        self.assertEqual({f.beyond_v for f in others}, {0.0})
        self.assertEqual(
            [(e.figure, e.field, e.held, e.firmness) for e in report.estimated],
            [
                ("core: nmos", "gate_body", 1, "Ledare's rough estimate"),
                ("core: pmos", "gate_body", 1, "Ledare's rough estimate"),
            ],
        )

    def test_gf180mcuDs_estimates_hold_the_devices_and_never_the_cap(
        self,
    ) -> None:
        """gf180mcuD's estimates of the junctions' forward bias and the poly
        resistors' voltage, loaded from their libraries as the check's
        program loads them (voltages_report.rs): each device's forward bias is
        held to its class's and polarity's figure, the PMOS's 0.1 V falling
        short where the NMOS's 0.3 V holds the same 0.2 V, its reverse bias
        unchecked still, and each poly resistor class's V_AB to 5 V; the
        use's highest supply names no estimate; and the descriptor that
        `pdk.load` reads answers both unchecked, though the estimates are in
        the runfiles. The cap on a test's supplies (`Conditions.resolve`)
        reads neither figure whatever the descriptor says, as
        `SUPPLY_BOUNDED` leaves out the forward bias and every passive's, and
        block code imports nothing of the estimates (estimates_imports_test),
        so no assertion of the cap here could fail."""
        estimated = check_estimates.load(
            GF180, voltages_estimates_listing.ESTIMATES, estimate_part_pb2.EstimatePart
        )
        filled = check_estimates.filled(GF180.descriptor.signoff, estimated)

        def kicked(
            spec: Spec[Any, Any], conditions: Sequence[Condition]
        ) -> VoltageReadings:
            """The inverter's output 0.2 V above vdd, under the PMOS's
            n-well, in one DC state, and 0.2 V below ground, over the
            NMOS's substrate, in another."""
            return VoltageReadings(
                {
                    At(state, c.describe()): {
                        "MP": {"d": y, "g": c.vdd / 2, "s": c.vdd, "b": c.vdd},
                        "MN": {"d": y, "g": c.vdd / 2, "s": 0.0, "b": 0.0},
                    }
                    for c in conditions
                    for state, y in (("above", c.vdd + 0.2), ("below", -0.2))
                },
                {},
            )

        spec = inverter_spec()
        report = voltages.measure_target(
            spec.dut.package,
            GF180,
            _read(spec, "//t:inverter", kicked),
            "//t:inverter",
            filled,
        )
        self.assertEqual(report.error, "")
        found = {f.item: f for f in report.terminals}
        pmos, nmos = found["MP: forward V_DB"], found["MN: forward V_DB"]
        self.assertAlmostEqual(pmos.volts, 0.2, delta=1e-6)
        self.assertAlmostEqual(nmos.volts, 0.2, delta=1e-6)
        self.assertEqual(
            (pmos.estimate, pmos.limit_v, pmos.over),
            ("estimated_forward_bias", 0.1, True),
        )
        self.assertEqual(
            (nmos.estimate, nmos.limit_v, nmos.over),
            ("estimated_forward_bias", 0.3, False),
        )
        reverse = found["MN: reverse V_DB"]
        self.assertEqual(reverse.estimate, "")
        self.assertIn("no figure for a junction's bias", reverse.unchecked)
        self.assertEqual(
            [(e.figure, e.field, e.held) for e in report.estimated],
            [
                ("core: nmos", "forward_bias", 2),
                ("core: pmos", "forward_bias", 2),
                ("thick_oxide: nmos", "forward_bias", 0),
                ("thick_oxide: pmos", "forward_bias", 0),
                ("poly_high", "across", 0),
                ("poly_p", "across", 0),
            ],
        )
        (supply,) = report.supplies
        self.assertEqual((supply.limit_v, supply.estimate), (3.63, ""))
        for device_class in ("poly_high", "poly_p"):
            resistor = circuit_pb2.Device(
                name="R1",
                pdk_resistor=circuit_pb2.PdkResistor(device_class=device_class),
            )
            held = voltages.figures(filled.answers.voltages.limits, resistor)
            self.assertEqual(value_in(held["V_AB"].at_most, "V"), 5.0)
        descriptor = _limits(pdk_lib.load("gf180mcuD"))
        for mosfets in descriptor.mosfets:
            for polarity in (mosfets.nmos, mosfets.pmos):
                self.assertTrue(polarity.forward_bias.HasField("unchecked"))
        for resistors in descriptor.resistors:
            self.assertTrue(resistors.across.HasField("unchecked"))

    def test_an_activity_alone(self) -> None:
        """Part 1 and part 3: the activity's every time, its output kicked
        0.4 V above the rail, beyond the figures of both drains to their low
        gates and of the NMOS's drain to its source at the highest supply,
        which part 1 alone can't see; no DC state."""

        def kicked(
            spec: Spec[Any, Any], conditions: Sequence[Condition]
        ) -> VoltageReadings:
            times = np.array([1e-9, 1.5e-9, 2e-9])
            found: dict[At, VoltageWaveforms] = {}
            for c in conditions:
                low, rail = np.zeros(3), np.full(3, c.vdd)
                output = np.array([0.0, c.vdd + 0.4, c.vdd])
                found[At("cycling", c.describe())] = VoltageWaveforms(
                    times,
                    {
                        "MP": {"d": output, "g": low, "s": rail, "b": rail},
                        "MN": {"d": output, "g": low, "s": low, "b": low},
                    },
                )
            return VoltageReadings({}, found)

        logic = inverter_spec(cls=LogicSpec)
        report = voltages.measure_target(
            logic.dut.package,
            GF180,
            _read(logic, "//t:inverter", kicked),
            "//t:inverter",
        )
        self.assertEqual(report.error, "")
        self.assertEqual(list(report.activities), ["cycling"])
        self.assertEqual(list(report.states), [])
        self.assertEqual([f.item for f in report.supplies], ["core: supply"])
        self.assertEqual(list(report.terminals), [])
        self.assertEqual(len(report.transients), 2 * len(voltages.MOSFET))
        over = {f.item: f for f in report.transients if f.over}
        self.assertEqual(sorted(over), ["MN: V_DS", "MN: V_GD", "MP: V_GD"])
        ds = over["MN: V_DS"]
        self.assertAlmostEqual(ds.volts, 3.63 + 0.4)
        self.assertEqual(
            (ds.state, ds.condition), ("cycling", "tt, 125 °C, vdd 3.63 V")
        )
        self.assertAlmostEqual(ds.time_s, 0.5e-9)
        # One node puts all three there: the output, 0.4 V above the
        # condition's supply.
        self.assertEqual(
            {tuple(c.node for c in f.causes) for f in over.values()}, {("y",)}
        )
        self.assertAlmostEqual(ds.causes[0].volts, 3.63 + 0.4)
        self.assertAlmostEqual(ds.causes[0].beyond_v, 0.4)
        # Over its figure over a period, it keeps its value beyond its
        # tolerance and its time past the figure, by which its test holds it
        # to a block's own figure for its class's transients; a finding
        # within its figure keeps neither, so that a block without one
        # writes the report that it wrote.
        self.assertAlmostEqual(ds.beyond_v, 4.03 - (TRANSIENT_RELTOL * 4.03 + 2e-6))
        self.assertEqual(
            (ds.past.state, ds.past.condition), ("cycling", "tt, 125 °C, vdd 3.63 V")
        )
        self.assertGreater(ds.past.fraction, 0)
        within = next(f for f in report.transients if not f.over)
        self.assertFalse(within.HasField("past"))
        self.assertEqual(within.beyond_v, 0.0)

    def test_a_block_without_a_device_reads_nothing(self) -> None:
        """Nothing is at risk, whatever the spec declares: the check reads
        nothing of a block without a device of the inverter's spec, and
        reports no reason that it has nothing to read. A block without a
        spec too, and a descriptor that gives no figures, its error all the
        same, are voltages_tests.rs's."""

        def nothing(
            spec: Spec[Any, Any], conditions: Sequence[Condition]
        ) -> VoltageReadings:
            raise AssertionError("read")

        bare = circuit_pb2.Package(
            top="t", modules=[circuit_pb2.Module(name="t", netlist={})]
        )
        report = voltages.measure_target(
            bare, GF180, _read(inverter_spec(), "//t", nothing), "//t"
        )
        self.assertEqual(
            (report.device_count, report.unchecked, report.error), (0, "", "")
        )
        self.assertEqual((list(report.supplies), list(report.terminals)), ([], []))

    def test_a_class_without_figures_fails_before_the_pool_is_read(self) -> None:
        """A descriptor that answers with voltage figures, but none of the
        inverter's class: the report says so, as part 1 finds it, before it
        records a DC state or reads the pool, whose own failure would hide
        it."""
        classless = pdk_pb2.Pdk()
        classless.CopyFrom(GF180.descriptor)
        mosfets = classless.signoff.voltages.limits.mosfets
        kept = [m for m in mosfets if m.device_class != "core"]
        self.assertLess(len(kept), len(mosfets))
        del mosfets[:]
        mosfets.extend(kept)
        reads: list[Sequence[Condition]] = []

        def reading(
            spec: Spec[Any, Any], conditions: Sequence[Condition]
        ) -> VoltageReadings:
            reads.append(conditions)
            return _midway(spec, conditions)

        spec = inverter_spec()
        report = voltages.measure_target(
            spec.dut.package,
            pdk_lib.Pdk(classless),
            _read(spec, "//t:inverter", reading),
            "//t:inverter",
        )
        self.assertEqual(
            report.error,
            "the descriptor gives no voltage figures of class core (signoff.voltages)",
        )
        self.assertEqual(list(report.states), [])
        self.assertEqual(reads, [])
        self.assertEqual((list(report.supplies), list(report.terminals)), ([], []))

    def test_unchecked_and_what_keeps_it_from_measuring(self) -> None:
        """Unchecked as signoff/pool_measuring_test.py holds it, by the
        voltages'
        answer; what keeps the check from measuring is its error."""
        lifeless = BiasedSpec(
            inverter_spec().dut, GF180, inverter_spec().parameters, requirements=Use()
        )
        report = voltages.measure_target(
            lifeless.dut.package,
            GF180,
            _read(lifeless, "//t:inverter", _midway),
            "//t:inverter",
        )
        self.assertIn("lifetime", report.error)
        self.assertEqual((list(report.supplies), list(report.terminals)), ([], []))
        bare = pdk_pb2.Pdk()
        bare.CopyFrom(GF180.descriptor)
        bare.signoff.voltages.unchecked.reason = "no figures"
        spec = inverter_spec()
        unanswered = voltages.measure_target(
            spec.dut.package,
            pdk_lib.Pdk(bare),
            _read(spec, "//t:inverter", _midway),
            "//t:inverter",
        )
        self.assertEqual(
            unanswered.unchecked, "gf180mcuD answers it unchecked: no figures"
        )
        bare.signoff.voltages.Clear()
        unset = voltages.measure_target(
            spec.dut.package,
            pdk_lib.Pdk(bare),
            _read(spec, "//t:inverter", _midway),
            "//t:inverter",
        )
        self.assertIn("signoff.voltages) is unanswered", unset.error)
        self.assertEqual(list(unset.supplies), [])

    def test_an_activity_simulated_in_process(self) -> None:
        """The inverter's input cycling, as the pool's benches simulate it,
        at two conditions: its gates from rail to rail, its sources and
        bodies on the rails, every quantity measured over the period."""
        spec = inverter_spec(cls=LogicSpec)
        conditions = conditions_of(spec, Tech(GF180), "//t:inverter")[:2]

        def two(spec: Spec[Any, Any], _: Sequence[Condition]) -> VoltageReadings:
            return simulated_voltages(spec, conditions)

        report = voltages.measure_target(
            spec.dut.package, GF180, _read(spec, "//t:inverter", two), "//t:inverter"
        )
        self.assertEqual(report.error, "")
        found = {f.item: f for f in report.transients}
        self.assertEqual(len(found), 2 * len(voltages.MOSFET))
        self.assertAlmostEqual(found["MN: V_GS"].volts, 3.3, delta=1e-6)
        self.assertEqual(found["MN: V_GS"].condition, "tt, 125 °C, vdd 3.3 V")
        self.assertAlmostEqual(found["MP: reverse V_SB"].volts, 0, delta=1e-6)
        self.assertGreater(found["MN: V_DS"].volts, 3.3)

    def test_simulated_in_process(self) -> None:
        """The inverter at its input's half the supply, as the pool's benches
        simulate it, at two conditions: its gates at half the supply, its
        sources and bodies on the rails."""
        spec = inverter_spec()
        conditions = conditions_of(spec, Tech(GF180), "//t:inverter")[:2]

        def two(spec: Spec[Any, Any], _: Sequence[Condition]) -> VoltageReadings:
            return simulated_voltages(spec, conditions)

        report = voltages.measure_target(
            spec.dut.package, GF180, _read(spec, "//t:inverter", two), "//t:inverter"
        )
        found = {f.item: f for f in report.terminals}
        self.assertAlmostEqual(found["MN: V_GS"].volts, 3.3 / 2, delta=1e-6)
        self.assertAlmostEqual(found["MP: reverse V_SB"].volts, 0, delta=1e-6)
        self.assertEqual(found["MN: V_GS"].condition, "tt, 125 °C, vdd 3.3 V")


class MainTest(unittest.TestCase):
    """The action's program, given no pool, simulating the DC state itself."""

    def test_the_report_of_the_inverter(self) -> None:
        """The program's report, run as the action runs it, on the files
        that it reads (programs.py)."""
        spec = inverter_spec(scales=(1.0,))
        # Its readings, simulated in process, as a sweep reads them.
        readings = pool_readings.in_process(
            spec, "//t:inverter", "gf180mcuD", "voltages", None
        ).complete()
        found = programs.run(
            voltages_program.PROGRAM,
            [
                "report",
                "--circuit={circuit}",
                "--pdk=gf180mcuD",
                "--descriptor={descriptor}",
                "--block=//t:inverter",
                "--readings={readings}",
                f"--pool-answers={answers_files.path('gf180mcuD', 'pool')}",
                f"--answers={answers_files.path('gf180mcuD', 'voltages')}",
                "--report={report}",
            ],
            {
                "circuit": spec.dut.package.SerializeToString(),
                "descriptor": GF180.descriptor.SerializeToString(),
                "readings": readings.SerializeToString(deterministic=True),
            },
            ["report"],
        )
        report = voltages_report_pb2.VoltagesReport.FromString(found["report"])
        self.assertEqual(
            (report.cell, report.pdk, report.error),
            (spec.dut.package.top, "gf180mcuD", ""),
        )
        self.assertEqual(len(report.terminals), 2 * len(voltages.MOSFET))
        self.assertEqual(report.terminals[0].condition, "tt, 125 °C, vdd 3.3 V")


def _stating(pdk: pdk_lib.Pdk) -> Block:
    """A block of M1, an NMOS from a to vss, its drain stated forward-
    biased, and X1, a placed block of M3, an NMOS from c to vss, its source
    stated forward-biased in its own module."""
    core = pdk.device_class("core")
    nmos = core.nmos(w=1000, l=core.min_length_nm)
    child = Netlist()
    child.add("M3", nmos, d="c", g="g", s="vss", b="vss")
    child.add_intents(ForwardBiased("M3", "s", "the child's"))
    inner = child.build("stating_child", [inp("g"), out("c"), ground("vss")])
    parent = Netlist()
    parent.add("M1", nmos, d="a", g="g", s="vss", b="vss")
    parent.add("X1", inner, g="g", c="c", vss="vss")
    parent.add_intents(ForwardBiased("M1", "d", "the parent's"))
    return parent.build("stating", [inp("g"), out("a"), out("c"), ground("vss")])


class ForwardBiasedTest(unittest.TestCase):
    """The junctions that a block's modules state forward-biased, each by
    the voltage check's item, a placed block's by its instance's path, which
    the test holds the findings to (voltages_reading_test's
    ForwardBiasTest)."""

    def test_statements_by_their_items(self) -> None:
        self.assertEqual(
            voltages.forward_biased(_stating(GF180)),
            {
                "M1: forward V_DB": "the parent's",
                "X1:M3: forward V_SB": "the child's",
            },
        )


class RustTest(unittest.TestCase):
    def test_the_crates_constants_are_pythons(self) -> None:
        """The crate's reltols and vntol are tolerances.py's, its supply's
        bounded figures conditions.py's, and its devices the circuit's
        PDK devices, so that an edit of either side fails here."""
        from ledare.signoff.voltages import _voltages
        from ledare.sim import tolerances
        from ledare.spec import conditions

        self.assertEqual(_voltages.STATIC_RELTOL, tolerances.STATIC_RELTOL)
        self.assertEqual(_voltages.TRANSIENT_RELTOL, tolerances.TRANSIENT_RELTOL)
        self.assertEqual(_voltages.VNTOL, tolerances.VNTOL)
        self.assertEqual(tuple(_voltages.SUPPLY_BOUNDED), conditions.SUPPLY_BOUNDED)
        self.assertEqual(tuple(_voltages.DEVICES), voltages.DEVICES)

    def test_a_negative_zero_as_upb_writes_it(self) -> None:
        """A proto3 double that is -0.0 is written, its bits not 0, as the
        crate's buffa writes it (voltages_tests.rs), and reads back."""
        found = voltages_report_pb2.VoltageFinding(volts=-0.0)
        written = found.SerializeToString()
        self.assertEqual(written, b"\x31" + struct.pack("<d", -0.0))
        read = voltages_report_pb2.VoltageFinding.FromString(written)
        self.assertEqual(struct.pack("<d", read.volts), struct.pack("<d", -0.0))


def _poolless(device_count: int = 1) -> tuple[circuit_pb2.Package, PoolReadings]:
    """A block of NMOSes and its readings as a file holds them, of a DC
    state and an activity at one condition, with no reading yet."""
    package = circuit_pb2.Package(top="top")
    module = package.modules.add(name="top")
    for k in range(device_count):
        device = module.netlist.devices.add()
        device.CopyFrom(NMOS)
        device.name = f"M{k}"
    condition = Condition(pdk=GF180, temperature_c=125)
    message = PoolReadings(spec=True, read=True, dut=package)
    message.declared.states.add(name="held")
    message.declared.activities.add(name="period")
    message.use.temperature_c = 125
    message.use.conditions.add(
        corner=condition.corner,
        passive_corner=condition.passive_corner,
        temperature_c=condition.temperature_c,
        supply_scale=condition.supply_scale,
        supply_class=condition.supply_class,
        vdd=condition.vdd,
        described=condition.describe(),
    )
    return package, message


def _unworded(
    filled: check_estimates.Filled[pdk_pb2.DescriptorSignoff],
) -> check_estimates.Filled[pdk_pb2.DescriptorSignoff]:
    """`filled` with each estimate of a firmness that Ledare doesn't know,
    whose words check_estimates.py's `Fill.record` refuses, a KeyError."""
    fills = []
    for fill in filled.fills:
        estimate = None
        if fill.estimate is not None:
            estimate = type(fill.estimate)()
            estimate.CopyFrom(fill.estimate)
            setattr(estimate, "firmness", 32000)
        fills.append(dataclasses.replace(fill, estimate=estimate))
    return check_estimates.Filled(filled.answers, tuple(fills))


class TakenAsBaseTest(unittest.TestCase):
    """What the Python did that the crate's binding does too, of what
    passes through the binding: what reading the pool raises in process, an
    estimate's words that its callback refuses, and bytes that don't
    decode. A quantity of no device, what `held` records before it raises,
    figures of unknown fields alone, a count past int32, where the crate
    reads late, a report of two NaNs of other payloads, and the one
    departure, a hierarchy deeper than Python's recursion, are
    voltages_tests.rs's."""

    def test_a_refusal_in_process_reported(self) -> None:
        """What reading the pool raises in process that the check reports,
        an ElectromigrationError or a VoltagesError, is its report's error,
        with the DC states read recorded first; anything else is raised
        again."""
        package, message = _poolless()
        # In process, the readings hold no part of the pool until it's read.
        message.read = False
        # A part read in process that records the pool's error, which the
        # check reports, though it says that it read nothing: readings.py's
        # `_pool_part` holds a file's readings alone to that.
        returned = Readings(message, lambda: PoolReadings(error="returned refusal"))
        report = voltages.measure_target(package, GF180, returned, "//t:b")
        self.assertEqual(report.error, "returned refusal")
        self.assertEqual(list(report.states), ["held"])
        for error in (ElectromigrationError, voltages.VoltagesError, ValueError):

            def raising(error: type[Exception] = error) -> PoolReadings:
                raise error("in-process refusal")

            read = Readings(message, raising)
            with self.subTest(error=error.__name__):
                if error is ValueError:
                    with self.assertRaisesRegex(ValueError, "^in-process refusal$"):
                        voltages.measure_target(package, GF180, read, "//t:b")
                    continue
                report = voltages.measure_target(package, GF180, read, "//t:b")
                self.assertEqual(report.error, "in-process refusal")
                self.assertEqual(list(report.states), ["held"])

    def test_late_reads_where_the_python_read(self) -> None:
        """An estimate's words are read after the devices are counted, and
        before anything else, whatever the check measures; the block under
        test before the pool. Through the binding, its callback the real
        `Fill.record` and its missing block under test the binding's own
        words, which voltages_tests.rs's crate test, of a callback of its
        own, can't hold: it stays until the binding goes."""
        filled = _unworded(
            check_estimates.filled(
                GF180.descriptor.signoff,
                check_estimates.load(
                    GF180,
                    voltages_estimates_listing.ESTIMATES,
                    estimate_part_pb2.EstimatePart,
                ),
            )
        )
        package, message = _poolless()
        lost = circuit_pb2.Package()
        lost.CopyFrom(package)
        lost.modules[0].netlist.instances.add(name="X1", module="lost")
        with self.assertRaises(KeyError) as counted:
            voltages.measure_target(lost, GF180, Readings(message), "//t:b", filled)
        self.assertEqual(counted.exception.args, ("lost",))
        with self.assertRaises(KeyError) as worded:
            voltages.measure_target(
                package, GF180, Readings(PoolReadings()), "//t:b", filled
            )
        self.assertEqual(worded.exception.args, (32000,))
        message.read = False
        message.ClearField("dut")
        reads: list[bool] = []

        def pool() -> PoolReadings:
            reads.append(True)
            message.dut.CopyFrom(package)
            return PoolReadings(read=True)

        with self.assertRaisesRegex(
            ValueError, "^the readings have no block under test$"
        ):
            voltages.measure_target(package, GF180, Readings(message, pool), "//t:b")
        self.assertEqual(reads, [])

    def test_held_records_its_source_before_it_raises(self) -> None:
        """A figure in amperes raises the QuantityError of its unit after
        its source is recorded on the finding, as the Python's did: the
        binding's copy of the crate's finding to the caller's before it
        raises, which stays tested until the binding goes."""
        found = voltages_report_pb2.VoltageFinding()
        figure = pdk_pb2.VoltageFigure(
            at_most=Quantity(value=1, unit="A"), source="origin"
        )
        with self.assertRaises(QuantityError):
            voltages.held(found, figure, "gate", 0.0)
        self.assertEqual(list(found.sources), ["origin"])

    def test_a_class_without_figures_is_the_bindings_error(self) -> None:
        """A device of a class that the figures don't name raises the
        binding's VoltagesError, in the crate's words, which
        voltages_tests.rs's `a_class_without_figures` holds of the crate
        alone: the class stays tested until the binding goes."""
        with self.assertRaisesRegex(
            voltages.VoltagesError,
            "^the descriptor gives no voltage figures of class native's nmos",
        ):
            voltages.figures(_limits(GF180), _mosfet(circuit_pb2.NMOS, "native"))

    def test_bytes_that_dont_decode(self) -> None:
        """Bytes that the binding can't decode raise protobuf's
        DecodeError, in upb's words, which name the message's type."""
        with self.assertRaises(DecodeError) as raised:
            _voltages.placed(bytes([10, 2, 1]))
        self.assertEqual(
            str(raised.exception), "Error parsing message with type 'ledare.Package'"
        )
        with self.assertRaises(DecodeError) as upb:
            circuit_pb2.Package.FromString(bytes([10, 2, 1]))
        self.assertEqual(str(raised.exception), str(upb.exception))


if __name__ == "__main__":
    unittest.main()
