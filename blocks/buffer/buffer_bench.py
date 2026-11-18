"""Measurements of a buffer."""

from __future__ import annotations

from dataclasses import dataclass

import numpy as np

from blocks.drivers import drive
from ledare import analysis
from ledare.circuit import circuit_pb2
from ledare.quantity.quantity import Quantity
from ledare.schematic import parts
from ledare.schematic.schematic import GROUND, Block, Netlist, ground
from ledare.sim.simulator import Dc, Result, Tran
from ledare.spec.bench import (
    UNDECLARED,
    Bench,
    MeasurementData,
    Simulation,
    dimension,
    measurement,
)
from ledare.spec.conditions import Condition

# The transient of a cycle of the input: it rises at 1 ns and falls at 5 ns,
# and the output has settled after each edge by the end.
_CYCLE_S = 8e-9


@dataclass(frozen=True)
class TransferCurve:
    # Output voltage with the input at ground and at the supply.
    low: Quantity
    high: Quantity
    # The input voltage at which the output crosses half the supply.
    threshold: Quantity
    # The largest small-signal gain.
    gain: Quantity


@dataclass(frozen=True)
class Delays:
    # From the input crossing half the supply to the output crossing it, in
    # seconds, for a rising and a falling output.
    rising: Quantity
    falling: Quantity


class BufferBench(Bench):
    def __init__(self, dut: Block, condition: Condition) -> None:
        self.dut = dut
        self.condition = condition

    def _bench(
        self, vin: parts.IdealPart, load_farads: float, *, driven: bool = False
    ) -> Block:
        """The buffer driving `load_farads`, its input `vin`, or, where
        `driven`, copies of its first stage, the inverter that its input
        drives, which `vin` drives (blocks/drivers.py)."""
        netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
        netlist.add("VDD", parts.vsource(self.condition.vdd), p="vdd", n=GROUND)
        if driven:
            drive(netlist, "VIN", vin, "in", self.dut.instance("X1"), "vdd")
        else:
            netlist.add("VIN", vin, p="in", n=GROUND)
        netlist.add("DUT", self.dut, a="in", y="out", vdd="vdd", vss=GROUND)
        netlist.add("CL", parts.capacitor(load_farads), a="out", b=GROUND)
        return netlist.build("testbench", [ground(GROUND)])

    def _prepare_transfer_curve(self) -> Simulation:
        vdd = self.condition.vdd
        bench = self._bench(parts.vsource(0), 0)
        return Simulation(
            bench=bench,
            condition=self.condition,
            analyses=(Dc("VIN", 0, vdd, vdd / 400),),
        )

    @measurement(prepare=_prepare_transfer_curve, result=UNDECLARED)
    def transfer_curve(self, data: MeasurementData) -> TransferCurve:
        vdd = self.condition.vdd
        result = data.sessions[0][0]
        vin = result.x
        vout = np.real(result.v("out"))
        return TransferCurve(
            low=Quantity(value=float(vout[0]), unit="V"),
            high=Quantity(value=float(vout[-1]), unit="V"),
            threshold=Quantity(
                value=analysis.crossing(vin, vout, vdd / 2, "rising"), unit="V"
            ),
            gain=Quantity(value=float(np.max(np.gradient(vout, vin))), unit="V/V"),
        )

    def cycling(self, period_s: float, load_farads: float) -> Block:
        """The testbench with its input cycling without pause, every
        `period_s`, rising a quarter into each period and falling three
        quarters in, its output into a load of `load_farads`: the input
        driven by `COPIES` copies of its first stage (blocks/drivers.py),
        whose first's input has the 20 ps edges of `energy_per_cycle`'s
        cycle, so that the buffer sees a gate's edge, the bench's stand-in
        for a use's driver, which no use states, where the delay test's
        ideal edges hold its input at the rails."""
        edge = 20e-12
        vin = parts.vsource(
            0,
            transient=parts.pulse(
                0,
                self.condition.vdd,
                delay_s=period_s / 4,
                rise_s=edge,
                fall_s=edge,
                width_s=period_s / 2 - edge,
                period_s=period_s,
            ),
        )
        return self._bench(vin, load_farads, driven=True)

    def cycling_transient(self, period_s: float, periods: int) -> Tran:
        """The transient over `periods` periods of `cycling`, at the time
        steps of `energy_per_cycle`'s."""
        return Tran(1e-12, periods * period_s, max_step_s=5e-12)

    def _prepare_cycle(self, load_farads: float) -> Simulation:
        vdd = self.condition.vdd
        edge = 20e-12
        vin = parts.vsource(
            0,
            transient=parts.pulse(
                0,
                vdd,
                delay_s=1e-9,
                rise_s=edge,
                fall_s=edge,
                width_s=4e-9,
                period_s=10e-9,
            ),
        )
        return Simulation(
            bench=self._bench(vin, load_farads),
            condition=self.condition,
            analyses=(Tran(1e-12, _CYCLE_S, max_step_s=5e-12),),
        )

    @measurement(prepare=_prepare_cycle, result=UNDECLARED)
    def _cycle(self, data: MeasurementData, load_farads: float) -> Result:
        """A transient over one cycle of the input, which rises at 1 ns and
        falls at 5 ns, driving a capacitive load."""
        return data.sessions[0][0]

    @measurement(prepare=_prepare_cycle, result=dimension("J"))
    def energy_per_cycle(self, data: MeasurementData, load_farads: float) -> Quantity:
        """The energy that a cycle of the input, a rising and a falling
        edge, takes from the supply, in joules, driving a capacitive load:
        the load's charge, and the buffer's own: the second inverter's
        gates, which the first charges, both inverters' drains, and the
        current through each inverter's two transistors while its input
        passes between their thresholds. The input's source drives the
        first inverter's gates."""
        result = type(self)._cycle.read(self, data, load_farads)
        # ngspice's current of a source flows from p through it to n: the
        # supply's into the circuit is its negative.
        charge = analysis.integral(result.x, -np.real(result.i("VDD")), 0, _CYCLE_S)
        return Quantity(value=self.condition.vdd * charge, unit="J")

    @measurement(prepare=_prepare_cycle, result=UNDECLARED)
    def delays(self, data: MeasurementData, load_farads: float) -> Delays:
        """The propagation delays driving a capacitive load."""
        vdd = self.condition.vdd
        result = type(self)._cycle.read(self, data, load_farads)
        t = result.x
        half = vdd / 2
        input_rise = analysis.crossing(t, result.v("in"), half, "rising")
        input_fall = analysis.crossing(t, result.v("in"), half, "falling")
        output_rise = analysis.crossing(t, result.v("out"), half, "rising")
        output_fall = analysis.crossing(t, result.v("out"), half, "falling")
        return Delays(
            rising=Quantity(value=output_rise - input_rise, unit="s"),
            falling=Quantity(value=output_fall - input_fall, unit="s"),
        )
