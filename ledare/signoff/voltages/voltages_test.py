"""Tests voltages.py: a device's quantities, the figures that hold them on
both PDKs, the use's highest supply against each class, each device's worst
at the DC states and over the activities' periods, and the report of a
target, with voltages made up for it or, for the inverter of Ledare's
electromigration tests, simulated in process; and the action's program
(voltages_report.rs), through programs.py."""

from __future__ import annotations

import dataclasses
import importlib
import math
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
    Voltages,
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
from ledare.sim.tolerances import STATIC_RELTOL, TRANSIENT_RELTOL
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


def _top(device: circuit_pb2.Device) -> voltages.Placed:
    """`device` of the block's own module, on the nets that it names."""
    return voltages.Placed(
        device.name, (), device, dict(circuit_devices.terminals(device))
    )


# The supply at each condition of the made-up states and periods.
SUPPLIES = {"tt": 1.8, "ff": 1.8}

# The nets of a device that a block places, as `placed` would name them.
_NETS = {"d": "X1/X3:x", "g": "in", "s": "vss", "b": "vss"}


class QuantitiesTest(unittest.TestCase):
    """A device's quantities at its terminals' voltages, each a magnitude."""

    def test_an_nmos(self) -> None:
        """Its gate below its source, its drain and source swapped, and its
        body above its source, forward, and below its drain, reverse."""
        found = voltages.quantities(NMOS, {"d": 0.2, "g": 0.1, "s": 1.0, "b": 0.5})
        self.assertEqual(list(found), list(voltages.MOSFET))
        for quantity, volts in {
            "V_GS": 0.9,
            "V_GD": 0.1,
            "V_GB": 0.4,
            "V_DS": 0.8,
            "forward V_SB": 0.0,
            "forward V_DB": 0.3,
            "reverse V_SB": 0.5,
            "reverse V_DB": 0.0,
        }.items():
            self.assertAlmostEqual(found[quantity], volts, msg=quantity)

    def test_a_pmos_is_forward_biased_with_its_body_below(self) -> None:
        found = voltages.quantities(PMOS, {"d": 0.0, "g": 0.0, "s": 1.8, "b": 1.7})
        self.assertAlmostEqual(found["forward V_SB"], 0.1)
        self.assertAlmostEqual(found["reverse V_DB"], 1.7)
        self.assertEqual(found["reverse V_SB"], 0.0)
        self.assertEqual(found["forward V_DB"], 0.0)

    def test_a_passive_across_its_terminals(self) -> None:
        for device in (RESISTOR, CAPACITOR):
            self.assertEqual(
                voltages.quantities(device, {"a": 0.5, "b": 2.0, "body": 0.0}),
                {"V_AB": 1.5},
            )

    def test_a_diode_across_its_anode_and_cathode(self) -> None:
        """Its magnitude either way: reverse-biased, its anode below its
        cathode, and forward."""
        for a, c in ((0.0, 1.8), (0.7, 0.0)):
            found = voltages.quantities(DIODE, {"a": a, "c": c})
            self.assertEqual(list(found), list(voltages.DIODE))
            self.assertAlmostEqual(found["V_AC"], abs(a - c))


class FiguresTest(unittest.TestCase):
    """Each quantity's figure, as each descriptor gives it."""

    def test_sky130A_holds_its_models_ranges_but_the_gate_to_body(self) -> None:
        nmos = voltages.figures(_limits(SKY130), NMOS)
        self.assertEqual(list(nmos), list(voltages.MOSFET))
        self.assertEqual(value_in(nmos["V_GS"].at_most, "V"), 1.95)
        self.assertEqual(value_in(nmos["forward V_SB"].at_most, "V"), 0.3)
        self.assertEqual(value_in(nmos["reverse V_DB"].at_most, "V"), 1.95)
        self.assertEqual(nmos["V_GB"].unchecked.reason, "SkyWater's ranges give none")
        self.assertEqual(
            value_in(
                voltages.figures(_limits(SKY130), PMOS)["forward V_DB"].at_most, "V"
            ),
            0.1,
        )
        self.assertEqual(
            value_in(voltages.figures(_limits(SKY130), RESISTOR)["V_AB"].at_most, "V"),
            5.0,
        )

    def test_gf180mcuD_holds_the_gate_to_every_node_and_no_junction(self) -> None:
        nmos = voltages.figures(_limits(GF180), NMOS)
        for quantity in ("V_GS", "V_GD", "V_GB", "V_DS"):
            self.assertEqual(value_in(nmos[quantity].at_most, "V"), 3.63, quantity)
        for quantity in ("forward V_SB", "reverse V_DB"):
            self.assertIn("no figure", nmos[quantity].unchecked.reason)
        self.assertTrue(
            voltages.figures(_limits(GF180), RESISTOR)["V_AB"].HasField("unchecked")
        )
        self.assertEqual(
            value_in(voltages.figures(_limits(GF180), CAPACITOR)["V_AB"].at_most, "V"),
            6.6,
        )

    def test_a_diode_by_its_classs_figure(self) -> None:
        """sky130A's diodes where their models are valid, 5.0 V; on
        gf180mcuD, whose manual gives a junction no figure, unchecked."""
        self.assertEqual(
            value_in(voltages.figures(_limits(SKY130), DIODE)["V_AC"].at_most, "V"),
            5.0,
        )
        self.assertIn(
            "no figure",
            voltages.figures(_limits(GF180), DIODE)["V_AC"].unchecked.reason,
        )
        (found,) = voltages.supply_findings(_limits(SKY130), [DIODE], 1.98)
        self.assertEqual((found.item, found.over), ("ndiode: supply", False))

    def test_a_class_without_figures(self) -> None:
        with self.assertRaisesRegex(
            voltages.VoltagesError,
            "the descriptor gives no voltage figures of class native's nmos",
        ):
            voltages.figures(_limits(GF180), _mosfet(circuit_pb2.NMOS, "native"))


class SupplyTest(unittest.TestCase):
    """Part 1: the use's highest supply against each class of the block's
    devices."""

    def test_sources_follow_the_limiting_figures_and_passive_class(self) -> None:
        limits = pdk_pb2.VoltageFigures()
        limits.CopyFrom(_limits(GF180))
        nmos = limits.mosfets[0].nmos
        nmos.gate_body.source = "A separate gate-body rule"
        nmos.drain_source.at_most.CopyFrom(Quantity(value=4.0, unit="V"))
        nmos.drain_source.source = "A looser drain rule"
        core, capacitor = voltages.supply_findings(
            limits, [NMOS, CAPACITOR], 3.3, "Default MOS rules"
        )
        self.assertEqual(
            list(core.sources), ["Default MOS rules", "A separate gate-body rule"]
        )
        self.assertEqual(
            list(capacitor.sources),
            ["GF180MCU electrical specifications, 6.2(c), for the MIM capacitor"],
        )
        found = voltages.terminal_findings(
            limits,
            [_top(NMOS), _top(CAPACITOR)],
            {
                At("biased", "tt"): {
                    "M1": {"d": 1.0, "g": 1.0, "s": 0.0, "b": 0.0},
                    "C1": {"a": 1.0, "b": 0.0},
                }
            },
            {"tt": 3.3},
            "Default MOS rules",
        )
        by_quantity = {f.item: f for f in found}
        self.assertEqual(list(by_quantity["M1: V_GS"].sources), ["Default MOS rules"])
        self.assertEqual(
            list(by_quantity["M1: V_GB"].sources), ["A separate gate-body rule"]
        )
        self.assertEqual(list(by_quantity["M1: V_DS"].sources), ["A looser drain rule"])
        self.assertEqual(list(by_quantity["M1: forward V_DB"].sources), [])
        self.assertEqual(list(by_quantity["C1: V_AB"].sources), list(capacitor.sources))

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

    def test_sky130A_at_1_1_and_at_1_083_of_its_supply(self) -> None:
        """1.98 V is beyond the 1.95 V of the core devices' models, by the
        figures that the supply bounds, not their forward bias; 1.083 of
        1.8 V is within, as are the passives' 5 V."""
        devices = [NMOS, PMOS, RESISTOR, CAPACITOR]
        over, within = (
            voltages.supply_findings(_limits(SKY130), devices, scale * 1.8)
            for scale in (1.1, 1.083)
        )
        self.assertEqual(
            [f.item for f in over], ["core: supply", "poly_high: supply", "mim: supply"]
        )
        core = over[0]
        self.assertTrue(core.over)
        self.assertAlmostEqual(core.ratio, 1.98 / 1.95)
        self.assertEqual(core.limit_v, 1.95)
        self.assertEqual(
            list(core.bound),
            ["V_GS", "V_GD", "V_DS", "reverse V_SB", "reverse V_DB"],
        )
        self.assertEqual([f.over for f in over[1:]], [False, False])
        self.assertEqual([f.over for f in within], [False, False, False])
        self.assertAlmostEqual(within[0].ratio, 1.9494 / 1.95)

    def test_gf180mcuD_meets_its_figures_at_1_1_of_its_supply(self) -> None:
        """1.1 of 3.3 V is 3.63 V, the gate's figure exactly, which it meets
        within an operating point's tolerance; the resistor has none."""
        found = voltages.supply_findings(
            _limits(GF180), [NMOS, RESISTOR, CAPACITOR], 1.1 * 3.3
        )
        core, resistor, mim = found
        self.assertFalse(core.over)
        self.assertAlmostEqual(core.ratio, 1)
        # Held as a node at 3.63 V against ground, within 5.63 uV
        # (signoff/holding_test.py).
        nudged = voltages.supply_findings(_limits(GF180), [NMOS], 3.63 + 4e-6)
        self.assertFalse(nudged[0].over)
        self.assertTrue(
            voltages.supply_findings(_limits(GF180), [NMOS], 3.63 + 1e-5)[0].over
        )
        self.assertEqual(list(core.bound), ["V_GS", "V_GD", "V_GB", "V_DS"])
        self.assertIn("1 kOhm/sq poly resistor", resistor.unchecked)
        self.assertEqual((resistor.limit_v, resistor.over), (0, False))
        self.assertFalse(mim.over)
        self.assertEqual(
            [f.item for f in voltages.supply_findings(_limits(GF180), [PMOS], 4.0)],
            ["core: supply"],
        )
        self.assertTrue(voltages.supply_findings(_limits(GF180), [PMOS], 4.0)[0].over)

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

    def test_a_figure_of_0(self) -> None:
        """sky130A's 5 V devices' models allow no forward bias: any beyond
        its tolerance is infinitely over (signoff/holding_test.py); a
        figure that
        the descriptor leaves out is an error."""
        found = voltages.held
        zero = pdk_pb2.VoltageFigure(at_most=Quantity(value=0, unit="V"))
        finding = voltages_report_pb2.VoltageFinding(volts=0.01)
        found(finding, zero, "x", 0.01 - 2e-6)
        self.assertEqual((finding.over, finding.ratio), (True, math.inf))
        with self.assertRaisesRegex(voltages.VoltagesError, "no figure of x, nor why"):
            found(finding, pdk_pb2.VoltageFigure(), "x", 0.0)

    def test_a_difference_is_held_within_both_nodes_tolerance(self) -> None:
        """A quantity is the difference of two nodes' voltages, each
        converged to the Op's reltol of itself and its vntol: a gate at
        1.45 V over a drain at -0.5 V, 1.95 V apart, is held within 1e-6 of
        1.95 V and 2 uV, 3.95 uV, so that 3 uV over sky130A's 1.95 V meets
        it and 5 uV doesn't."""
        volts = {"d": -0.5, "g": 1.45, "s": 0.0, "b": 0.0}
        within = voltages.tolerances(
            NMOS, {t: np.array([v]) for t, v in volts.items()}, STATIC_RELTOL
        )
        self.assertAlmostEqual(float(within["V_GD"][0]), 3.95e-6)
        for over, expected in ((3e-6, False), (5e-6, True)):
            states: dict[At, Voltages] = {
                At("s", "tt"): {"M1": {**volts, "g": 1.45 + over}}
            }
            gd = next(
                f
                for f in voltages.terminal_findings(
                    _limits(SKY130), [_top(NMOS)], states, SUPPLIES
                )
                if f.quantity == "V_GD"
            )
            with self.subTest(over=over):
                self.assertEqual(gd.over, expected)


class TerminalsTest(unittest.TestCase):
    """Part 2: each device's worst of each quantity at the DC states."""

    def test_the_worst_and_where(self) -> None:
        """The worst of each quantity, the earliest where two are as bad,
        each held to its figure; an unchecked one with its reason."""
        states: dict[At, Voltages] = {
            At("low", "tt"): {"M1": {"d": 1.0, "g": 1.0, "s": 0.0, "b": 0.0}},
            At("high", "tt"): {"M1": {"d": 1.0, "g": 2.0, "s": 0.0, "b": 0.0}},
            At("high", "ff"): {"M1": {"d": 0.0, "g": 2.0, "s": 0.0, "b": 0.0}},
        }
        found = {
            f.quantity: f
            for f in voltages.terminal_findings(
                _limits(SKY130), [_top(NMOS)], states, SUPPLIES
            )
        }
        self.assertEqual(list(found), list(voltages.MOSFET))
        gs = found["V_GS"]
        self.assertEqual(
            (gs.item, gs.volts, gs.state, gs.condition, gs.over),
            ("M1: V_GS", 2.0, "high", "tt", True),
        )
        self.assertAlmostEqual(gs.ratio, 2 / 1.95)
        # The gate, 0.2 V above the supply in both states where V_GS is
        # worst, puts it there; the drain to the source is within the
        # supplies, which no node leaves.
        (cause,) = gs.causes
        self.assertEqual((cause.node, cause.volts), ("g", 2.0))
        self.assertAlmostEqual(cause.beyond_v, 0.2)
        ds = found["V_DS"]
        self.assertEqual((ds.state, ds.condition, ds.over), ("low", "tt", False))
        self.assertEqual(list(ds.causes), [])
        self.assertEqual(found["V_GB"].unchecked, "SkyWater's ranges give none")
        self.assertEqual((found["V_GB"].ratio, found["V_GB"].over), (0, False))
        self.assertEqual(
            (found["V_GB"].kind, found["V_GB"].device_class), ("nmos", "core")
        )

    def test_a_placed_blocks_device_is_named_by_its_instances(self) -> None:
        """As the matching test names a placed block's group: the path of its
        instances, "/" between them, and ":", never the flat netlist's
        name, which keys its voltages."""
        self.assertEqual(items.device((), "M3"), "M3")
        self.assertEqual(items.device(("X1",), "M3"), "X1:M3")
        self.assertEqual(items.device(("X1", "X3"), "M3"), "X1/X3:M3")
        states: dict[At, Voltages] = {
            At("s", "tt"): {"XX1.XX3.M1": {"d": 0.0, "g": 1.0, "s": 0.0, "b": 0.0}}
        }
        found = voltages.terminal_findings(
            _limits(SKY130),
            [voltages.Placed("XX1.XX3.M1", ("X1", "X3"), NMOS, _NETS)],
            states,
            SUPPLIES,
        )
        self.assertEqual(found[0].item, "X1/X3:M1: V_GS")
        self.assertEqual(found[0].device, "X1/X3:M1")

    def test_a_device_missing_from_a_state(self) -> None:
        with self.assertRaisesRegex(
            voltages.VoltagesError, "low at tt gives no voltages of M1's terminals"
        ):
            voltages.terminal_findings(
                _limits(SKY130), [_top(NMOS)], {At("low", "tt"): {}}, SUPPLIES
            )


def _hierarchy() -> Block:
    """A block that places X1, a stage that places X3, a pair: X3's M1
    drives its M2's gate through x, which no port of X3 carries out, and M2
    drives X1's own M4 through X1's m, X3's y."""
    core = GF180.device_class("core")
    size = {"w": core.min_width_nm, "l": core.min_length_nm}
    pair = Netlist()
    pair.add("M1", core.nmos(**size), d="x", g="a", s="vss", b="vss")
    pair.add("M2", core.nmos(**size), d="y", g="x", s="vss", b="vss")
    stage = Netlist()
    stage.add(
        "X3",
        pair.build("pair", [inp("a"), out("y"), ground("vss")]),
        a="a",
        y="m",
        vss="vss",
    )
    stage.add("M4", core.nmos(**size), d="y", g="m", s="vss", b="vss")
    block = Netlist()
    block.add(
        "X1",
        stage.build("stage", [inp("a"), out("y"), ground("vss")]),
        a="in",
        y="out",
        vss="vss",
    )
    return block.build("block", [inp("in"), out("out"), ground("vss")])


class NodesTest(unittest.TestCase):
    """The node that puts a quantity where it is, named in the block's
    terms."""

    def test_a_node_by_the_outermost_module_that_has_it(self) -> None:
        """A net of the block's own module by its name, a port's among them;
        one inside a placed block that no port carries out by the path of
        its instances; one that a port carries out by the name that the
        module placing the block gives it. Each device keyed by its name in
        the flat netlist, as `operating_point.flat_devices` gives it."""
        found = {
            (p.flat, p.instances, p.device.name): dict(p.nets)
            for p in voltages.placed(_hierarchy())
        }
        self.assertEqual(
            found,
            {
                ("XX1.M4", ("X1",), "M4"): {
                    "d": "out",
                    "g": "X1:m",
                    "s": "vss",
                    "b": "vss",
                },
                ("XX1.XX3.M1", ("X1", "X3"), "M1"): {
                    "d": "X1/X3:x",
                    "g": "in",
                    "s": "vss",
                    "b": "vss",
                },
                ("XX1.XX3.M2", ("X1", "X3"), "M2"): {
                    "d": "X1:m",
                    "g": "X1/X3:x",
                    "s": "vss",
                    "b": "vss",
                },
            },
        )

    def test_the_terminals_beyond_the_supplies(self) -> None:
        """Of the quantity's two terminals, each beyond 0 V and the supply,
        1.5 V, by more than its tolerance, and, where both are, as far as
        the other within both's tolerances: the further alone where it is
        beyond them, both where they are as far, none where neither is
        beyond the supplies; a transient's 1 mV over the supply is within
        its tolerance, an Op's isn't. At each time apart."""
        for volts, quantity, expected in (
            ({"g": 1.75, "s": 0.0}, "V_GS", {"g"}),
            ({"g": 1.5, "s": -0.25}, "V_GS", {"s"}),
            ({"g": 1.75, "s": -0.5}, "V_GS", {"s"}),
            ({"g": 2.0, "s": -0.25}, "V_GS", {"g"}),
            ({"g": 1.75, "s": -0.25}, "V_GS", {"g", "s"}),
            ({"g": 1.75, "s": -0.2505}, "V_GS", {"g", "s"}),
            ({"b": 1.75, "s": -0.25}, "forward V_SB", {"b", "s"}),
            ({"d": 1.75, "b": 0.0}, "reverse V_DB", {"d"}),
            ({"g": 1.5, "s": 0.0}, "V_GS", set()),
            ({"g": 1.5 + 1e-3, "s": 0.0}, "V_GS", set()),
        ):
            with self.subTest(volts=volts, quantity=quantity):
                self.assertEqual(_putting(quantity, volts, TRANSIENT_RELTOL), expected)
        self.assertEqual(
            _putting("V_GS", {"g": 1.5 + 1e-3, "s": 0.0}, STATIC_RELTOL), {"g"}
        )
        first, second = voltages.causing_terminals(
            "V_GS",
            {"g": np.array([1.75, 1.5, 1.0]), "s": np.array([0.0, -0.25, 0.0])},
            1.5,
            TRANSIENT_RELTOL,
        )
        self.assertEqual((list(first), list(second)), ([1, 0, 0], [0, 1, 0]))

    def test_a_placed_blocks_node(self) -> None:
        """A finding names its node as `placed` names the device's nets: a
        drain above the supply, on X1/X3's x, with how far above and its
        voltage, below a gate at 0 V; none for the gate to the source, both
        at 0 V."""
        states: dict[At, Voltages] = {
            At("s", "tt"): {"XX1.XX3.M1": {"d": 2.0, "g": 0.0, "s": 0.0, "b": 0.0}}
        }
        (gs, gd, *_) = voltages.terminal_findings(
            _limits(GF180),
            [voltages.Placed("XX1.XX3.M1", ("X1", "X3"), NMOS, _NETS)],
            states,
            SUPPLIES,
        )
        self.assertEqual(list(gs.causes), [])
        (cause,) = gd.causes
        self.assertEqual(
            (gd.item, cause.node, cause.volts), ("X1/X3:M1: V_GD", "X1/X3:x", 2.0)
        )
        self.assertAlmostEqual(cause.beyond_v, 0.2)

    def test_mirror_images_keep_both_nodes(self) -> None:
        """Where two activities put a quantity as far, within its tolerance,
        each by another node, the finding keeps both, each with the most
        that it stood beyond its rail where the quantity is that bad, and
        chooses neither: the gate to the drain at 2.1 V, the drain 0.3 V
        above the supply in one activity, the gate 0.3 V below ground and a
        picovolt more in its mirror image, the worst; a third activity, the
        gate further below ground but the quantity far from its worst,
        moves nothing."""
        times = np.array([0.0, 1e-9])
        zeros = np.zeros(2)

        def period(gate: Sequence[float], drain: Sequence[float]) -> VoltageWaveforms:
            return VoltageWaveforms(
                times,
                {
                    "M1": {
                        "d": np.array(drain),
                        "g": np.array(gate),
                        "s": zeros,
                        "b": zeros,
                    }
                },
            )

        periods = {
            At("positive", "tt"): period([0.0, 0.0], [1.8, 2.1]),
            At("negative", "tt"): period([0.0, -0.3 - 1e-12], [1.8, 1.8]),
            At("idle", "tt"): period([0.0, -0.5], [0.0, 0.5]),
        }
        gd = next(
            f
            for f in voltages.transient_findings(
                _limits(SKY130), [_top(NMOS)], periods, SUPPLIES
            )
            if f.quantity == "V_GD"
        )
        self.assertEqual(gd.state, "negative")
        self.assertEqual([c.node for c in gd.causes], ["d", "g"])
        drain, gate = gd.causes
        self.assertAlmostEqual(drain.beyond_v, 0.3)
        self.assertAlmostEqual(gate.beyond_v, 0.3)
        self.assertAlmostEqual(drain.volts, 2.1)
        self.assertAlmostEqual(gate.volts, -0.3)


def _putting(quantity: str, volts: dict[str, float], reltol: float) -> set[str]:
    """The terminals that put `quantity` where it is, at one time whose
    terminals' voltages are `volts`, in the quantity's order, first then
    second, at a supply of 1.5 V."""
    pair = list(volts)
    masks = voltages.causing_terminals(
        quantity, {t: np.array([v]) for t, v in volts.items()}, 1.5, reltol
    )
    return {terminal for terminal, mask in zip(pair, masks, strict=True) if mask[0]}


class TransientsTest(unittest.TestCase):
    """Part 3: each device's worst of each quantity over the activities'
    periods, at every time, held to the figure that holds it at DC."""

    # A period of 4 ns, at 0.5 ns steps from 2 ns.
    TIMES = np.arange(2e-9, 6.01e-9, 0.5e-9)

    def _period(
        self, gate: Sequence[float], drain: Sequence[float]
    ) -> VoltageWaveforms:
        zeros = np.zeros(len(self.TIMES))
        return VoltageWaveforms(
            self.TIMES,
            {"M1": {"d": np.array(drain), "g": np.array(gate), "s": zeros, "b": zeros}},
        )

    def test_the_worst_time_and_where(self) -> None:
        """The worst of each quantity over every time of every activity at
        every condition, the earliest where several are as bad, and how far
        into its period."""
        rising = [0.0, 0.0, 1.0, 1.9, 2.1, 1.95, 1.95, 1.0, 0.0]
        periods = {
            At("rising", "tt"): self._period(rising, [1.8] * 9),
            At("rising", "ff"): self._period(rising, [1.8] * 9),
            At("falling", "tt"): self._period([0.5] * 9, [1.0] * 8 + [2.0]),
        }
        found = {
            f.quantity: f
            for f in voltages.transient_findings(
                _limits(SKY130), [_top(NMOS)], periods, SUPPLIES
            )
        }
        self.assertEqual(list(found), list(voltages.MOSFET))
        gs = found["V_GS"]
        self.assertEqual(
            (gs.item, gs.volts, gs.state, gs.condition, gs.over),
            ("M1: V_GS", 2.1, "rising", "tt", True),
        )
        self.assertAlmostEqual(gs.time_s, 1e-9)
        self.assertAlmostEqual(gs.ratio, 2.1 / 1.95)
        self.assertEqual([(c.node, c.volts) for c in gs.causes], [("g", 2.1)])
        ds = found["V_DS"]
        self.assertEqual((ds.volts, ds.state, ds.over), (2.0, "falling", True))
        self.assertAlmostEqual(ds.time_s, 4e-9)
        self.assertEqual([(c.node, c.volts) for c in ds.causes], [("d", 2.0)])
        self.assertEqual(found["V_GB"].unchecked, "SkyWater's ranges give none")
        # The longest time past its figure in a period, which needn't be
        # where it is worst: the gate is past 1.95 V for as long at ff as at
        # tt, the earlier kept.
        self.assertEqual((gs.past.state, gs.past.condition), ("rising", "tt"))
        self.assertGreater(gs.past.seconds, 0.5e-9)
        self.assertAlmostEqual(gs.past.fraction, gs.past.seconds / 4e-9)
        self.assertEqual((ds.past.state, ds.past.condition), ("falling", "tt"))
        self.assertFalse(found["V_GD"].HasField("past"))

    def test_a_time_is_held_within_the_transients_tolerance(self) -> None:
        """A transient converges each node to its own reltol, 1e-3, not the
        Op's: a gate 1.9 mV over sky130A's 1.95 V, against a source at 0,
        meets it, within 1e-3 of 1.95 V and 2 uV, 1.952 mV; 2.1 mV over
        doesn't."""
        for over, expected in ((1.9e-3, False), (2.1e-3, True)):
            gate = [0.0] * 4 + [1.95 + over] + [0.0] * 4
            (gs, *_) = voltages.transient_findings(
                _limits(SKY130),
                [_top(NMOS)],
                {At("rising", "tt"): self._period(gate, [0.0] * 9)},
                SUPPLIES,
            )
            with self.subTest(over=over):
                self.assertEqual(gs.over, expected)

    def test_over_at_any_time_not_only_the_worsts(self) -> None:
        """A quantity is over its figure where it is beyond it by more than
        its tolerance at any time: a drain 1.9535 V over a source at 1 V
        meets sky130A's 1.95 V within its 3.96 mV, and 1.9525 V over a source
        at 0, lower, is beyond its 1.95 mV; the worst reported is the
        first."""
        times = np.array([0.0, 1e-9])
        period = VoltageWaveforms(
            times,
            {
                "M1": {
                    "d": np.array([2.9535, 1.9525]),
                    "g": np.zeros(2),
                    "s": np.array([1.0, 0.0]),
                    "b": np.zeros(2),
                }
            },
        )
        ds = next(
            f
            for f in voltages.transient_findings(
                _limits(SKY130), [_top(NMOS)], {At("rising", "tt"): period}, SUPPLIES
            )
            if f.quantity == "V_DS"
        )
        self.assertAlmostEqual(ds.volts, 1.9535)
        self.assertTrue(ds.HasField("time_s"))
        self.assertEqual(ds.time_s, 0.0)
        self.assertTrue(ds.over)

    def test_a_device_missing_from_a_period(self) -> None:
        with self.assertRaisesRegex(
            voltages.VoltagesError, "rising at tt gives no voltages of M1's terminals"
        ):
            voltages.transient_findings(
                _limits(SKY130),
                [_top(NMOS)],
                {At("rising", "tt"): VoltageWaveforms(self.TIMES, {})},
                SUPPLIES,
            )


class MeasureDevicesTest(unittest.TestCase):
    """Parts 1 to 3 at once, as the check's action measures a block's
    devices and the conformance test its fixture's (`measure_devices`)."""

    def test_the_three_parts(self) -> None:
        """The use's highest supply against the PDK's own figures alone, and
        the terminals at the DC states and over the periods against the
        figures given, here the PDK's with its gate to body filled; none of
        either where the readings give none."""
        own = _limits(SKY130)
        filled = pdk_pb2.VoltageFigures()
        filled.CopyFrom(own)
        (core,) = [m for m in filled.mosfets if m.device_class == "core"]
        core.nmos.gate_body.CopyFrom(
            pdk_pb2.VoltageFigure(at_most=Quantity(value=1.95, unit="V"))
        )
        states: dict[At, Voltages] = {
            At("high", "tt"): {"M1": {"d": 1.0, "g": 2.0, "s": 0.0, "b": 0.0}}
        }
        times = np.array([0.0, 1e-9])
        periods = {
            At("rising", "tt"): VoltageWaveforms(
                times,
                {
                    "M1": {
                        "d": np.array([0.0, 1.8]),
                        "g": np.array([2.1, 0.0]),
                        "s": np.zeros(2),
                        "b": np.zeros(2),
                    }
                },
            )
        }
        devices = [_top(NMOS)]
        found = voltages.measure_devices(
            own,
            filled,
            devices,
            lambda: VoltageReadings(states, periods),
            1.98,
            SUPPLIES,
            "a source",
        )
        self.assertEqual(
            found.supplies, voltages.supply_findings(own, [NMOS], 1.98, "a source")
        )
        self.assertEqual(
            found.terminals,
            voltages.terminal_findings(filled, devices, states, SUPPLIES, "a source"),
        )
        self.assertEqual(
            found.transients,
            voltages.transient_findings(filled, devices, periods, SUPPLIES, "a source"),
        )
        (gate_body,) = [f for f in found.terminals if f.quantity == "V_GB"]
        self.assertEqual((gate_body.unchecked, gate_body.limit_v), ("", 1.95))
        self.assertTrue(found.transients)
        none = voltages.measure_devices(
            own, filled, devices, lambda: VoltageReadings({}, {}), 1.98, SUPPLIES
        )
        self.assertEqual((none.terminals, none.transients), ([], []))
        self.assertEqual(none.supplies, voltages.supply_findings(own, [NMOS], 1.98))

    def test_the_supply_is_held_before_anything_is_read(self) -> None:
        """A class without figures fails part 1, which needs no reading,
        before the readings are asked for."""

        def unread() -> VoltageReadings:
            raise AssertionError("read")

        with self.assertRaisesRegex(
            voltages.VoltagesError, "no voltage figures of class native"
        ):
            voltages.measure_devices(
                _limits(GF180),
                _limits(GF180),
                [_top(_mosfet(circuit_pb2.NMOS, "native"))],
                unread,
                1.98,
                SUPPLIES,
            )


class TimePastTest(unittest.TestCase):
    """How long a quantity stays past its figure in a period: where its
    excess, its value less its tolerance and its figure, is above 0, linear
    between the transient's times, each excursion summed."""

    def test_linear_between_the_times(self) -> None:
        """An excess that rises from -1 to 1 and falls to -1 again over 2 ns
        is above 0 from 0.5 ns to 1.5 ns; one at 0 at a time counts it as
        past only where it is above."""
        times = np.array([0.0, 1e-9, 2e-9])
        self.assertAlmostEqual(
            voltages.time_past(times, np.array([-1.0, 1.0, -1.0])), 1e-9
        )
        self.assertAlmostEqual(
            voltages.time_past(times, np.array([-1.0, 3.0, -1.0])), 1.5e-9
        )
        self.assertAlmostEqual(
            voltages.time_past(times, np.array([1.0, 1.0, 0.0])), 2e-9
        )
        self.assertEqual(voltages.time_past(times, np.array([0.0, -1.0, 0.0])), 0.0)

    def test_each_excursion_summed(self) -> None:
        times = np.arange(0.0, 5e-9, 1e-9)
        self.assertAlmostEqual(
            voltages.time_past(times, np.array([1.0, -1.0, -1.0, 1.0, 1.0])),
            0.5e-9 + 1.5e-9,
        )

    def test_a_value_at_its_figure_within_its_tolerance_isnt_past_it(self) -> None:
        """A gate on gf180mcuD's rail at 1.1 of the supply, 3.63 V, the
        figure itself, stays within it for as long as the rail lasts, and is
        past it only where a kick puts it beyond its tolerance: the time past
        holds a time to the figure as `over` does."""
        times = np.arange(2e-9, 6.01e-9, 0.5e-9)
        gate = np.array([0.0, 3.63, 3.63, 3.8, 3.63, 3.63, 3.63, 0.0, 0.0])
        found = {
            f.quantity: f
            for f in voltages.transient_findings(
                _limits(GF180),
                [_top(NMOS)],
                {
                    At("cycling", "ss"): VoltageWaveforms(
                        times,
                        {
                            "M1": {
                                "d": np.zeros(9),
                                "g": gate,
                                "s": np.zeros(9),
                                "b": np.zeros(9),
                            }
                        },
                    )
                },
                {"ss": 3.63},
            )
        }
        gs = found["V_GS"]
        self.assertTrue(gs.over)
        # Past 3.63 V by more than its tolerance only on either side of
        # 3.8 V, linear between the times to 3.63 V, which is within it.
        excess = 3.8 - (TRANSIENT_RELTOL * 3.8 + 2 * 1e-6) - 3.63
        rising = excess / (excess + TRANSIENT_RELTOL * 3.63 + 2e-6)
        self.assertAlmostEqual(gs.past.seconds, 2 * 0.5e-9 * rising, delta=1e-15)
        self.assertAlmostEqual(gs.past.fraction, gs.past.seconds / 4e-9)
        self.assertEqual((gs.past.state, gs.past.condition), ("cycling", "ss"))
        # Within its figure, a quantity has no time past it.
        self.assertFalse(found["V_DS"].over)
        self.assertFalse(found["V_DS"].HasField("past"))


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

    def test_unmeasured_report_keeps_estimate_quantity_and_class_metadata(self) -> None:
        estimated = check_estimates.load(
            GF180, voltages_estimates_listing.ESTIMATES, estimate_part_pb2.EstimatePart
        )
        filled = check_estimates.filled(GF180.descriptor.signoff, estimated)
        package = inverter_spec(pdk=GF180).dut.package
        report = voltages.measure_target(
            package, GF180, _read(None, "//t", _midway), "//t", filled
        )
        self.assertTrue(report.unchecked)
        self.assertTrue(report.estimated)
        self.assertTrue(
            all(e.field and e.figure and e.held == 0 for e in report.estimated)
        )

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
        """Nothing is at risk, whatever the spec declares, a block without
        one too: the check reads nothing, and reports no reason that it has
        nothing to read; a descriptor that gives no figures is its error
        all the same."""

        def nothing(
            spec: Spec[Any, Any], conditions: Sequence[Condition]
        ) -> VoltageReadings:
            raise AssertionError("read")

        bare = circuit_pb2.Package(
            top="t", modules=[circuit_pb2.Module(name="t", netlist={})]
        )
        for spec in (None, inverter_spec()):
            report = voltages.measure_target(
                bare, GF180, _read(spec, "//t", nothing), "//t"
            )
            self.assertEqual(
                (report.device_count, report.unchecked, report.error), (0, "", "")
            )
            self.assertEqual((list(report.supplies), list(report.terminals)), ([], []))
        unset = pdk_pb2.Pdk()
        unset.CopyFrom(GF180.descriptor)
        unset.signoff.voltages.Clear()
        report = voltages.measure_target(
            bare, pdk_lib.Pdk(unset), _read(None, "//t", nothing), "//t"
        )
        self.assertIn("signoff.voltages) is unanswered", report.error)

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


# Whether NumPy's sum, of two NaNs, keeps the one that the crate keeps here:
# its code for AVX2 and AVX-512 (signoff/numpy_test.py).
_AVX2 = bool(
    importlib.import_module("numpy.core._multiarray_umath").__cpu_features__.get("AVX2")
)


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


def _period(
    message: PoolReadings, state: str, times: np.ndarray, gate: np.ndarray
) -> None:
    """A period of M0's, its gate at `gate`, its other terminals at 0 V."""
    zero = np.zeros(len(times))
    read = message.voltages.add(
        state=state, condition=message.use.conditions[0].described
    ).cycled
    read.times.extend(times)
    device = read.devices.add(name="M0")
    for name, values in (("g", gate), ("d", zero), ("s", zero), ("b", zero)):
        device.terminals.add(name=name).values.extend(values)


def _doubling(levels: int, device: circuit_pb2.Device) -> circuit_pb2.Package:
    """A package whose top module places two of the next, `levels` deep,
    the last of which holds `device`: 2**levels of it in all."""
    package = circuit_pb2.Package(top="level0")
    for rank in range(levels):
        module = package.modules.add(name=f"level{rank}")
        for name in ("X1", "X2"):
            module.netlist.instances.add(name=name, module=f"level{rank + 1}")
    package.modules.add(name=f"level{levels}").netlist.devices.add().CopyFrom(device)
    return package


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


def _base_time_past(times: np.ndarray, excess: np.ndarray) -> float:
    """voltages.py's `time_past` as its Python computed it, of NumPy's."""
    first, second = excess[:-1], excess[1:]
    steps = np.diff(times)
    within = (first > 0) & (second > 0)
    crossing = (first > 0) != (second > 0)
    span = np.abs(first) + np.abs(second)
    share = np.divide(
        np.maximum(first, second), span, out=np.zeros_like(span), where=crossing
    )
    whole = np.where(within, steps, 0.0)
    return float(np.sum(whole + np.where(crossing, steps * share, 0.0)))


class TakenAsBaseTest(unittest.TestCase):
    """What the Python did that the crate's binding does too: what reading
    the pool raises in process, a quantity of no device, what `held`
    records before it raises, a report of two NaNs of other payloads,
    bytes that don't decode, and the one departure, a hierarchy deeper than
    Python's recursion."""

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

    def test_figures_of_unknown_fields_alone_are_empty(self) -> None:
        """Figures that hold only fields that the schema lacks, a newer
        one's, are empty, as `ListFields()` found them."""
        bare = pdk_pb2.Pdk()
        bare.CopyFrom(GF180.descriptor)
        limits = bare.signoff.voltages.limits
        limits.Clear()
        limits.MergeFromString(b"\xa0\x06\x01")  # Field 100, varint 1.
        self.assertEqual(limits.ListFields(), [])
        package, message = _poolless()
        report = voltages.measure_target(
            package, pdk_lib.Pdk(bare), Readings(message), "//t:b"
        )
        self.assertEqual(
            report.error,
            "gf180mcuD's voltages (signoff.voltages) has empty figures; "
            "this reader requires figures",
        )

    def test_a_count_past_int32(self) -> None:
        """A hierarchy that places 2**31 devices, by 31 levels of two
        instances each, is refused as protobuf refused the count, counted
        without walking each instance."""
        package = _doubling(31, NMOS)
        with self.assertRaisesRegex(ValueError, "^Value out of range: 2147483648$"):
            voltages.measure_target(package, GF180, Readings(PoolReadings()), "//t:b")

    def test_late_reads_where_the_python_read(self) -> None:
        """An estimate's words are read after the devices are counted, and
        before anything else, whatever the check measures; the block under
        test before the pool."""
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

    def test_a_quantity_of_no_device(self) -> None:
        """A quantity that no device has raises the KeyError that the
        Python's lookup raised."""
        for quantity in ("supply", "unknown"):
            with self.assertRaises(KeyError) as raised:
                voltages.causing_terminals(quantity, {}, 3.3, 1e-3)
            self.assertEqual(raised.exception.args, (quantity,))

    def test_held_records_its_source_before_it_raises(self) -> None:
        """A figure in amperes raises the QuantityError of its unit after
        its source is recorded on the finding, as the Python's did."""
        found = voltages_report_pb2.VoltageFinding()
        figure = pdk_pb2.VoltageFigure(
            at_most=Quantity(value=1, unit="A"), source="origin"
        )
        with self.assertRaises(QuantityError):
            voltages.held(found, figure, "gate", 0.0)
        self.assertEqual(list(found.sources), ["origin"])

    def test_a_hierarchy_deeper_than_pythons_recursion(self) -> None:
        """A block placed 1,100 deep, with no cycle, measures its devices,
        where the Python raised a RecursionError: a departure that no
        circuit nests so deep for."""
        package = circuit_pb2.Package(top="m0")
        for i in range(1100):
            package.modules.add(name=f"m{i}").netlist.instances.add(
                name="i", module=f"m{i + 1}"
            )
        package.modules.add(name="m1100").netlist.devices.add().CopyFrom(NMOS)
        (found,) = voltages.placed(Block(package))
        self.assertEqual(found.instances, ("i",) * 1100)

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

    @unittest.skipUnless(_AVX2, "NumPy's sum of two NaNs here isn't its AVX2 code's")
    def test_a_report_of_two_nans(self) -> None:
        """A gate's waveform of two NaNs of other payloads, of which a
        period's time past its figure keeps one, is the report that the
        Python wrote: the seconds of NumPy's sum, of 9, 8,191 and 8,193
        samples, about the bounds of its orders."""
        limit = value_in(
            next(
                m for m in _limits(GF180).mosfets if m.device_class == "core"
            ).nmos.gate_source.at_most,
            "V",
        )
        for n in (9, 8191, 8193):
            times = np.arange(n, dtype=np.float64)
            gate = np.full(n, 4.0)
            gate[1::2] = 0.0
            gate[::3] = -0.0
            raw = gate.view(np.uint64)
            raw[1] = 0x7FF8000000000123
            raw[-2] = 0xFFF8000000000456
            package, message = _poolless()
            _period(message, "poisoned", times, gate)
            _period(message, "clean", times, np.full(n, 4.0))
            report = voltages.measure_target(package, GF180, Readings(message), "//t:b")
            (gs,) = [f for f in report.transients if f.quantity == "V_GS"]
            series = np.abs(gate - 0.0)
            within = TRANSIENT_RELTOL * (0.0 + np.abs(gate) + 0.0) + 2 * 1e-6
            with self.subTest(n=n):
                with np.errstate(invalid="ignore"):
                    expected = _base_time_past(times, series - within - limit)
                self.assertEqual(
                    struct.pack("<d", gs.past.seconds), struct.pack("<d", expected)
                )
                self.assertTrue(math.isnan(gs.past.seconds))


if __name__ == "__main__":
    unittest.main()
