"""Measurements of a power switch."""

from __future__ import annotations

import numpy as np

from ledare import analysis
from ledare.circuit import circuit_pb2
from ledare.quantity.quantity import Quantity
from ledare.schematic import parts
from ledare.schematic.schematic import GROUND, Block, Netlist, ground
from ledare.sim.simulator import Op, Tran
from ledare.spec.bench import Bench, MeasurementData, Simulation, dimension, measurement
from ledare.spec.conditions import Condition

# A cycle of sleep: it rises at 1 ns, turning the switch off, and falls at
# 11 ns, turning it on again; the domain has settled after each edge by the
# end.
_CYCLE_S = 21e-9
_RISE_S = 1e-9
_FALL_S = 11e-9
_EDGE_S = 100e-12

# The pins of a source and of a resistor, from vvdd to ground.
_SOURCE = ("p", "n")
_RESISTOR = ("a", "b")


class PowerSwitchBench(Bench):
    def __init__(self, dut: Block, condition: Condition) -> None:
        self.dut = dut
        self.condition = condition

    def _bench(
        self, sleep: parts.IdealPart, load: parts.IdealPart, pins: tuple[str, str]
    ) -> Block:
        """The switch from the supply, its gate driven by ``sleep``, and the
        domain ``load`` from vvdd to ground, by its ``pins``."""
        netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
        netlist.add("VDD", parts.vsource(self.condition.vdd), p="vdd", n=GROUND)
        netlist.add("VSLEEP", sleep, p="sleep", n=GROUND)
        netlist.add("LOAD", load, **{pins[0]: "vvdd", pins[1]: GROUND})
        netlist.add("DUT", self.dut, sleep="sleep", vdd="vdd", vvdd="vvdd", vss=GROUND)
        return netlist.build("testbench", [ground(GROUND)])

    def on(self, load_current: float) -> Block:
        """The switch on, the domain drawing ``load_current`` from vvdd."""
        return self._bench(parts.vsource(0), parts.isource(load_current), _SOURCE)

    def _prepare_drop(self, load_current: float) -> Simulation:
        return Simulation(
            bench=self.on(load_current),
            condition=self.condition,
            analyses=(Op(),),
        )

    @measurement(prepare=_prepare_drop, result=dimension("V"))
    def drop(self, data: MeasurementData, load_current: float) -> Quantity:
        """How far vvdd stands below vdd, in volts, with the switch on and
        the domain drawing ``load_current``: across the switch and the
        wiring from its vdd pin to its vvdd pin."""
        result = data.sessions[0][0]
        return Quantity(value=self.condition.vdd - result.scalar_v("vvdd"), unit="V")

    def _prepare_off_current(self) -> Simulation:
        vdd = self.condition.vdd
        return Simulation(
            bench=self._bench(parts.vsource(vdd), parts.vsource(0), _SOURCE),
            condition=self.condition,
            analyses=(Op(),),
        )

    @measurement(prepare=_prepare_off_current, result=dimension("A"))
    def off_current(self, data: MeasurementData) -> Quantity:
        """The current that the switch lets through to the domain while it
        is off, in amperes, with the domain held at ground: the most that
        it leaks into a domain that sleeps."""
        result = data.sessions[0][0]
        # ngspice's current of a source flows from p through it to n: what
        # the switch drives into vvdd enters the holding source at p.
        return Quantity(value=result.scalar_i("LOAD"), unit="A")

    def _prepare_gate_cycle(self, load_current: float) -> Simulation:
        vdd = self.condition.vdd
        sleep = parts.vsource(
            0,
            transient=parts.pulse(
                0,
                vdd,
                delay_s=_RISE_S,
                rise_s=_EDGE_S,
                fall_s=_EDGE_S,
                width_s=_FALL_S - _RISE_S - _EDGE_S,
                period_s=2 * _CYCLE_S,
            ),
        )
        # The domain as a resistor that draws the load current at the
        # supply, so that vvdd falls to ground while the switch is off.
        load = parts.resistor(vdd / load_current)
        return Simulation(
            bench=self._bench(sleep, load, _RESISTOR),
            condition=self.condition,
            analyses=(Tran(5e-12, _CYCLE_S, max_step_s=20e-12),),
        )

    @measurement(prepare=_prepare_gate_cycle, result=dimension("J"))
    def gate_energy(self, data: MeasurementData, load_current: float) -> Quantity:
        """The energy, in joules, that a cycle of sleep takes from what
        drives the switch's gate: the charge that its source drives into
        the gate while sleep rises and stays high, turning the switch off,
        at the supply's voltage. Falling, it takes the charge back to
        ground, which costs its supply nothing."""
        result = data.sessions[0][0]
        # The source's current flows from p through it to n: what it drives
        # into the gate is its negative.
        charge = analysis.integral(
            result.x, -np.real(result.i("VSLEEP")), _RISE_S, _FALL_S
        )
        return Quantity(value=self.condition.vdd * charge, unit="J")
