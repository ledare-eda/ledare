"""Measurements of a buck converter's power stage."""

from __future__ import annotations

from dataclasses import dataclass

import numpy as np

from blocks.buck_stage.buck_stage_pb2 import BuckStageRequirements
from ledare import analysis
from ledare.circuit import circuit_pb2
from ledare.quantity.quantity import Quantity, value_in
from ledare.schematic import parts
from ledare.schematic.schematic import GROUND, Block, Netlist, ground
from ledare.sim.simulator import Op, Tran
from ledare.spec.bench import (
    UNDECLARED,
    Bench,
    MeasurementData,
    Simulation,
    dimension,
    measurement,
)
from ledare.spec.conditions import Condition

# The gates' edges, a hundredth of a period, as no use states what drives
# them: the controller's drivers are no block yet (README.md, "Bench").
_EDGE_PER_PERIOD = 0.01

# The periods that the converter's transient runs, from the initial
# operating point, both switches off and the inductor without current, to
# the last, which is periodic: the output filter settles with a time
# constant of about one period (README.md, "Bench").
PERIODS = 12

# The transient's longest internal step, as a share of an edge: the
# gates' edges are the sources' breakpoints, and ngspice's truncation error
# shortens the steps where lx falls into each dead time.
_STEPS_PER_EDGE = 1


@dataclass(frozen=True)
class Converter:
    """The converter around the stage, as its use states it: the load's
    current, the controller's timing and the output filter."""

    load_current_a: float
    frequency_hz: float
    duty_cycle: float
    dead_time_s: float
    inductor_h: float
    capacitor_f: float

    @staticmethod
    def of(required: BuckStageRequirements) -> Converter:
        """The converter that the use's requirements state."""
        return Converter(
            load_current_a=value_in(required.load_current, "A"),
            frequency_hz=value_in(required.switching_frequency, "Hz"),
            duty_cycle=required.duty_cycle,
            dead_time_s=value_in(required.dead_time, "s"),
            inductor_h=value_in(required.inductor, "H"),
            capacitor_f=value_in(required.output_capacitor, "F"),
        )

    @property
    def period_s(self) -> float:
        return 1 / self.frequency_hz

    @property
    def edge_s(self) -> float:
        return _EDGE_PER_PERIOD * self.period_s


@dataclass(frozen=True)
class Timing:
    """Where each gate's edges start in a period, in seconds from its
    start, and how long each switch is on at its edges' middles."""

    # pg starts to fall, turning MP on, a dead time after the period's
    # start, where the previous period's ng has finished falling; each
    # edge takes `Converter.edge_s`.
    pg_falls_s: float
    pg_rises_s: float
    ng_rises_s: float
    ng_falls_s: float
    high_side_on_s: float
    low_side_on_s: float


def timing(converter: Converter) -> Timing:
    """Each gate's edges in a period: MP on for the duty cycle's share of
    it, from pg's falling edge to its rising one at their middles; then
    both off for the dead time, from the end of one edge to the start of
    the next; MN on; and both off again until the next period's MP."""
    period, edge, dead = converter.period_s, converter.edge_s, converter.dead_time_s
    high = converter.duty_cycle * period
    low = period - high - 2 * edge - 2 * dead
    if low <= edge:
        raise ValueError(
            f"a duty cycle of {converter.duty_cycle:g} with a dead time of "
            f"{dead:g} s leaves MN no time on in a period of {period:g} s"
        )
    pg_falls = dead
    pg_rises = pg_falls + high
    ng_rises = pg_rises + edge + dead
    ng_falls = ng_rises + low
    return Timing(pg_falls, pg_rises, ng_rises, ng_falls, high, low)


@dataclass(frozen=True)
class Switching:
    """What a period of the converter does to the stage, its last."""

    # How far lx falls below vss, in volts: the body diode's drop at the
    # inductor's current, in the dead times.
    undershoot: Quantity
    # How far lx rises above vdd, in volts, or how far below it it stays,
    # negative: where MP's drain junction stands.
    rise_above_supply: Quantity
    # The energy that the period loses, in joules: what the supply and the
    # gates' drivers give the stage, less what it passes on to the inductor.
    energy: Quantity
    # The inductor's average current over the period, in amperes: the
    # load's, once the converter has settled.
    inductor_current: Quantity
    # The inductor's least current over the period, in amperes: above 0
    # where the converter conducts continuously, its current never
    # reversing.
    inductor_minimum: Quantity
    # How far the inductor's average current over the period differs from
    # its average over the period before, as a fraction of it: how far the
    # converter is from its periodic state.
    inductor_drift: Quantity


class BuckStageBench(Bench):
    def __init__(
        self, dut: Block, condition: Condition, required: BuckStageRequirements
    ) -> None:
        self.dut = dut
        self.condition = condition
        self.required = required

    @property
    def converter(self) -> Converter:
        return Converter.of(self.required)

    def _netlist(self, pg: parts.IdealPart, ng: parts.IdealPart) -> Netlist:
        """The stage from the supply, its gates driven by `pg` and `ng`."""
        netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
        netlist.add("VDD", parts.vsource(self.condition.vdd), p="vdd", n=GROUND)
        netlist.add("VPG", pg, p="pg", n=GROUND)
        netlist.add("VNG", ng, p="ng", n=GROUND)
        netlist.add("DUT", self.dut, pg="pg", ng="ng", lx="lx", vdd="vdd", vss=GROUND)
        return netlist

    def conducting(self, high_side: bool) -> Block:
        """One switch held on, the other off, the load's current drawn out
        of lx, as the inductor draws it: through MP from vdd, or through MN
        from vss, which then holds lx below it."""
        vdd = self.condition.vdd
        gate = 0.0 if high_side else vdd
        netlist = self._netlist(parts.vsource(gate), parts.vsource(gate))
        netlist.add(
            "LOAD", parts.isource(self.converter.load_current_a), p="lx", n=GROUND
        )
        return netlist.build("testbench", [ground(GROUND)])

    def _prepare_drop(self, high_side: bool) -> Simulation:
        return Simulation(
            bench=self.conducting(high_side),
            condition=self.condition,
            analyses=(Op(),),
        )

    @measurement(prepare=_prepare_drop, result=dimension("V"))
    def drop(self, data: MeasurementData, high_side: bool) -> Quantity:
        """How far the switch that is on drops the load's current, in volts,
        from its supply's pin to lx: from vdd down to lx through MP, or from
        vss down to lx through MN."""
        lx = data.sessions[0][0].scalar_v("lx")
        return Quantity(value=self.condition.vdd - lx if high_side else -lx, unit="V")

    def converter_testbench(self) -> Block:
        """The converter around the stage: its gates driven apart, with the
        dead times between them, and lx into the inductor, through a meter
        of its current, then the output capacitor and the load, a resistor
        that draws the load's current at the output that the duty cycle
        sets. Both switches are off at the start, the inductor without
        current."""
        vdd = self.condition.vdd
        converter = self.converter
        period, edge = converter.period_s, converter.edge_s
        at = timing(converter)
        # pg: high, MP off; low from its fall to its rise, MP on.
        pg = parts.pulse(
            vdd,
            0,
            delay_s=at.pg_falls_s,
            rise_s=edge,
            fall_s=edge,
            width_s=at.high_side_on_s - edge,
            period_s=period,
        )
        # ng: low, MN off; high from its rise to its fall, MN on.
        ng = parts.pulse(
            0,
            vdd,
            delay_s=at.ng_rises_s,
            rise_s=edge,
            fall_s=edge,
            width_s=at.low_side_on_s - edge,
            period_s=period,
        )
        netlist = self._netlist(
            parts.vsource(vdd, transient=pg), parts.vsource(0, transient=ng)
        )
        output = converter.duty_cycle * vdd
        netlist.add("VL", parts.vsource(0), p="lx", n="lxl")
        netlist.add("L", parts.inductor(converter.inductor_h), a="lxl", b="out")
        netlist.add("C", parts.capacitor(converter.capacitor_f), a="out", b=GROUND)
        netlist.add(
            "R",
            parts.resistor(output / converter.load_current_a),
            a="out",
            b=GROUND,
        )
        return netlist.build("testbench", [ground(GROUND)])

    def converter_transient(self) -> Tran:
        """The converter's transient: `PERIODS` periods from the initial
        operating point, the last of which is periodic."""
        edge = self.converter.edge_s
        return Tran(
            edge / _STEPS_PER_EDGE,
            PERIODS * self.converter.period_s,
            max_step_s=edge / _STEPS_PER_EDGE,
        )

    def _prepare_switching(self) -> Simulation:
        return Simulation(
            bench=self.converter_testbench(),
            condition=self.condition,
            analyses=(self.converter_transient(),),
        )

    @measurement(prepare=_prepare_switching, result=UNDECLARED)
    def switching(self, data: MeasurementData) -> Switching:
        """The converter's last period: how far lx falls below vss and
        rises above vdd, the energy that the stage and its gates' drivers
        lose, and the inductor's average and least currents, and how far
        its average moved from the period before."""
        result = data.sessions[0][0]
        vdd = self.condition.vdd
        converter = self.converter
        period = converter.period_s
        start = (PERIODS - 1) * period
        stop = PERIODS * period
        x = np.asarray(result.x)
        last = (x >= start) & (x <= stop)
        lx = np.real(result.v("lx"))
        # ngspice's current of a source flows from p through it to n: what
        # the supply drives into the stage, and the gates' drivers into the
        # gates, are their negatives; the meter's is what lx gives the
        # inductor.
        supplied = -np.real(result.i("VDD"))
        inductor = np.real(result.i("VL"))
        given = vdd * analysis.integral(x, supplied, start, stop)
        passed_on = analysis.integral(x, lx * inductor, start, stop)
        at = timing(converter)
        # A driver takes from its supply the charge that it drives into its
        # gate while it pulls the gate up, from the start of its rising edge
        # to the start of its falling one, at the supply's voltage; pulling
        # it down, it takes the charge to ground, which costs its supply
        # nothing. pg is up from its rise to the next period's fall, the
        # window that wraps around the period's start.
        pg = -np.real(result.i("VPG"))
        ng = -np.real(result.i("VNG"))
        drivers = vdd * (
            analysis.integral(x, pg, start, start + at.pg_falls_s)
            + analysis.integral(x, pg, start + at.pg_rises_s, stop)
            + analysis.integral(x, ng, start + at.ng_rises_s, start + at.ng_falls_s)
        )
        average = analysis.integral(x, inductor, start, stop) / period
        before = analysis.integral(x, inductor, start - period, start) / period
        return Switching(
            undershoot=Quantity(value=-float(np.min(lx[last])), unit="V"),
            rise_above_supply=Quantity(value=float(np.max(lx[last])) - vdd, unit="V"),
            energy=Quantity(value=given + drivers - passed_on, unit="J"),
            inductor_current=Quantity(value=average, unit="A"),
            inductor_minimum=Quantity(value=float(np.min(inductor[last])), unit="A"),
            inductor_drift=Quantity(
                value=abs(average - before) / abs(average), unit="1"
            ),
        )
