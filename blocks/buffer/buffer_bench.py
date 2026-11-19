"""Measurements of a buffer.

The bench holds its fixtures, its preparations and its readers apart
(decisions/specs.md, "A bench holds its fixtures, its preparations and its
readers apart, ..."): each testbench is a fixture, a method that builds it
from the bench's configuration, the DUT and the condition, and from its own
arguments, the load and the input's period; each preparation names a
fixture and its analyses; and each reader reads its measurement's
parameters and its data alone, its `self` an `object`, so that ty refuses
any reading of the bench. The supply, at which the transfer curve finds its
threshold and the cycle's readers their delays and its energy, is a
parameter of their measurements that the bench's configuration fixes, so
each is private, `_transfer_curve`, `_energy_per_cycle` and `_delays`, and
the bench's method of its name, the call that a spec declares, binds the
supply from the condition.
"""

from __future__ import annotations

import numpy as np

from blocks.buffer.buffer_pb2 import Delays, TransferCurve
from blocks.drivers import drive
from ledare import analysis
from ledare.circuit import circuit_pb2
from ledare.quantity.quantity import Quantity
from ledare.schematic import parts
from ledare.schematic.schematic import GROUND, Block, Netlist, ground
from ledare.sim.simulator import Dc, Result, Tran
from ledare.spec.bench import (
    Bench,
    MeasurementCall,
    MeasurementData,
    Simulation,
    dimension,
    measurement,
)
from ledare.spec.conditions import Condition

# The transient of a cycle of the input: it rises at 1 ns and falls at 5 ns,
# and the output has settled after each edge by the end.
_CYCLE_S = 8e-9

# The input's edges, its rise and its fall, in the cycle and in `cycling`.
_EDGE_S = 20e-12


def _cycle(data: MeasurementData) -> Result:
    """The transient over one cycle of the input, which rises at 1 ns and
    falls at 5 ns, driving a capacitive load, that `_prepare_cycle`
    simulates: what each measurement of the cycle reads."""
    return data.sessions[0][0]


class BufferBench(Bench):
    def __init__(self, dut: Block, condition: Condition) -> None:
        self.dut = dut
        self.condition = condition

    def _testbench(
        self, vin: parts.IdealPart, load_farads: float, *, driven: bool = False
    ) -> Block:
        """The buffer driving `load_farads`, its input `vin`, or, where
        `driven`, copies of its first stage, the inverter that its input
        drives, which `vin` drives (blocks/drivers.py): what the fixtures
        share."""
        netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
        netlist.add("VDD", parts.vsource(self.condition.vdd), p="vdd", n=GROUND)
        if driven:
            drive(netlist, "VIN", vin, "in", self.dut.instance("X1"), "vdd")
        else:
            netlist.add("VIN", vin, p="in", n=GROUND)
        netlist.add("DUT", self.dut, a="in", y="out", vdd="vdd", vss=GROUND)
        netlist.add("CL", parts.capacitor(load_farads), a="out", b=GROUND)
        return netlist.build("testbench", [ground(GROUND)])

    def transfer_testbench(self) -> Block:
        """The buffer's input at a source of 0 V, which the transfer
        curve's DC analysis sweeps, its output unloaded."""
        return self._testbench(parts.vsource(0), 0)

    def cycle_testbench(self, load_farads: float) -> Block:
        """The buffer driving `load_farads`, its input a source's ideal
        edges of `_EDGE_S` from ground to the supply, rising at 1 ns and
        falling at 5 ns."""
        vin = parts.vsource(
            0,
            transient=parts.pulse(
                0,
                self.condition.vdd,
                delay_s=1e-9,
                rise_s=_EDGE_S,
                fall_s=_EDGE_S,
                width_s=4e-9,
                period_s=10e-9,
            ),
        )
        return self._testbench(vin, load_farads)

    def _prepare_transfer_curve(self, supply: float) -> Simulation:
        """The input swept from ground to `supply`, the condition's, which
        the reader reads too."""
        return Simulation(
            bench=self.transfer_testbench(),
            condition=self.condition,
            analyses=(Dc("VIN", 0, supply, supply / 400),),
        )

    @measurement(prepare=_prepare_transfer_curve, result=TransferCurve)
    def _transfer_curve(
        self: object, data: MeasurementData, supply: float
    ) -> TransferCurve:
        """The output's levels at either end of the input's sweep, the
        input at which the output crosses half of `supply`, in volts, and
        the curve's steepest gain."""
        result = data.sessions[0][0]
        vin = result.x
        vout = np.real(result.v("out"))
        return TransferCurve(
            low=Quantity(value=float(vout[0]), unit="V"),
            high=Quantity(value=float(vout[-1]), unit="V"),
            threshold=Quantity(
                value=analysis.crossing(vin, vout, supply / 2, "rising"), unit="V"
            ),
            gain=Quantity(value=float(np.max(np.gradient(vout, vin))), unit="V/V"),
        )

    def cycling(self, period_s: float, load_farads: float) -> Block:
        """The testbench with its input cycling without pause, every
        `period_s`, rising a quarter into each period and falling three
        quarters in, its output into a load of `load_farads`: the input
        driven by `COPIES` copies of its first stage (blocks/drivers.py),
        whose first's input has the 20 ps edges of `cycle_testbench`'s,
        so that the buffer sees a gate's edge, the bench's stand-in
        for a use's driver, which no use states, where the delay test's
        ideal edges hold its input at the rails."""
        vin = parts.vsource(
            0,
            transient=parts.pulse(
                0,
                self.condition.vdd,
                delay_s=period_s / 4,
                rise_s=_EDGE_S,
                fall_s=_EDGE_S,
                width_s=period_s / 2 - _EDGE_S,
                period_s=period_s,
            ),
        )
        return self._testbench(vin, load_farads, driven=True)

    def cycling_transient(self, period_s: float, periods: int) -> Tran:
        """The transient over `periods` periods of `cycling`, at the time
        steps of the cycle's, which `_prepare_cycle` simulates."""
        return Tran(1e-12, periods * period_s, max_step_s=5e-12)

    def _prepare_cycle(self, load_farads: float, supply: float) -> Simulation:
        """The cycle's transient into `load_farads`; `supply` is the
        readers' alone."""
        return Simulation(
            bench=self.cycle_testbench(load_farads),
            condition=self.condition,
            analyses=(Tran(1e-12, _CYCLE_S, max_step_s=5e-12),),
        )

    @measurement(prepare=_prepare_cycle, result=dimension("J"))
    def _energy_per_cycle(
        self: object, data: MeasurementData, load_farads: float, supply: float
    ) -> Quantity:
        """The energy that a cycle of the input, a rising and a falling
        edge, takes from the supply, of `supply` volts, in joules, driving
        a capacitive load:
        the load's charge, and the buffer's own: the second inverter's
        gates, which the first charges, both inverters' drains, and the
        current through each inverter's two transistors while its input
        passes between their thresholds. The input's source drives the
        first inverter's gates."""
        result = _cycle(data)
        # ngspice's current of a source flows from p through it to n: the
        # supply's into the circuit is its negative.
        charge = analysis.integral(result.x, -np.real(result.i("VDD")), 0, _CYCLE_S)
        return Quantity(value=supply * charge, unit="J")

    @measurement(prepare=_prepare_cycle, result=Delays)
    def _delays(
        self: object, data: MeasurementData, load_farads: float, supply: float
    ) -> Delays:
        """The propagation delays driving a capacitive load, each edge
        timed where it crosses half of `supply`, in volts."""
        result = _cycle(data)
        t = result.x
        half = supply / 2
        input_rise = analysis.crossing(t, result.v("in"), half, "rising")
        input_fall = analysis.crossing(t, result.v("in"), half, "falling")
        output_rise = analysis.crossing(t, result.v("out"), half, "rising")
        output_fall = analysis.crossing(t, result.v("out"), half, "falling")
        return Delays(
            rising=Quantity(value=output_rise - input_rise, unit="s"),
            falling=Quantity(value=output_fall - input_fall, unit="s"),
        )

    def transfer_curve(self) -> MeasurementCall[BufferBench, TransferCurve]:
        """`_transfer_curve` across the condition's supply, which it binds:
        the call that a spec declares."""
        return BufferBench._transfer_curve.call(supply=self.condition.vdd)

    def energy_per_cycle(
        self, load_farads: float
    ) -> MeasurementCall[BufferBench, Quantity]:
        """`_energy_per_cycle` into `load_farads`, from the condition's
        supply, which it binds: the call that a spec declares."""
        return BufferBench._energy_per_cycle.call(
            load_farads, supply=self.condition.vdd
        )

    def delays(self, load_farads: float) -> MeasurementCall[BufferBench, Delays]:
        """`_delays` into `load_farads`, at half the condition's supply,
        which it binds: the call that a spec declares."""
        return BufferBench._delays.call(load_farads, supply=self.condition.vdd)
