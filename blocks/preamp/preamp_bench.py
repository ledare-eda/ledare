"""Measurements of a fully differential preamplifier.

The preamplifier is biased by an ideal current source into `ibias` from
the supply, and each output drives a capacitor, the comparator's input. One
simulation at an input common-mode level measures the small-signal
behaviour: the operating point with the inputs equal, the differential
frequency response, and a sweep of the input difference for the offset,
which is all that Monte Carlo samples need. A transient simulation measures
how the outputs recover from a large input, clock period by clock period, as
a SAR conversion steps the inputs.
"""

from __future__ import annotations

from collections.abc import Sequence

import numpy as np

from blocks.preamp.preamp_pb2 import Measurements
from ledare import analysis
from ledare.circuit import circuit_pb2
from ledare.quantity.quantity import Quantity
from ledare.schematic import parts
from ledare.schematic.schematic import GROUND, Block, Netlist, ground
from ledare.sim.simulator import Ac, Dc, Op, Result, Tran
from ledare.spec.bench import (
    Bench,
    MeasurementCall,
    MeasurementData,
    Simulation,
    dimension,
    measurement,
)
from ledare.spec.conditions import Condition

# The AC analysis: from far below the outputs' pole to far above it.
_AC_START_HZ = 1e3
_AC_STOP_HZ = 100e9

# The sweep of inp around inn for the offset: wider than any offset from
# mismatch, in steps over which the outputs are linear. In 8 Monte Carlo
# samples after layout of each block that uses it (the resistor-load
# preamplifier on sky130A, this one on gf180mcuD), the crossing that it
# interpolates between the points either side was within 1.2 uV of a
# 0.5 mV sweep's, at a tenth of the points.
_OFFSET_SPAN = 50e-3
_OFFSET_STEP = 5e-3

# The inputs' steps in the transient simulation take this fraction of a
# clock period, as the StrongARM's bench's clock edges do.
_EDGE_FRACTION = 0.02


def _offset_sweep(common_mode: float) -> Dc:
    """inp from below to above inn, which stays at `common_mode`: the
    common mode moves by half the offset, which changes nothing that
    matters."""
    return Dc(
        "VINP", common_mode - _OFFSET_SPAN, common_mode + _OFFSET_SPAN, _OFFSET_STEP
    )


def _input_offset(dc: Result, common_mode: float) -> float:
    """The input difference at which the outputs are equal, from the
    offset's sweep of inp about `common_mode`, in volts."""
    difference = dc.x - common_mode
    output_difference = np.real(dc.v("outp")) - np.real(dc.v("outn"))
    return analysis.crossing(difference, output_difference, 0.0, "rising")


def _recovery_differences(large: float, small: float) -> list[float]:
    """The input difference in each clock period of the recovery: equal
    inputs, then `large`, `-small` for two periods, `-large`, and
    `small`."""
    return [0.0, large, -small, -small, -large, small]


def recovery_difference(
    data: MeasurementData, period_s: float, large: float, small: float
) -> Quantity:
    """The recovery's reading of its transient (`PreampBench.recovery`),
    which the resistor-load preamplifier's checked recovery shares."""
    differences = _recovery_differences(large, small)
    result = data.sessions[0][0]
    output_difference = np.real(result.v("outp")) - np.real(result.v("outn"))
    return Quantity(
        value=min(
            float(np.sign(differences[k]))
            * analysis.value_at(result.x, output_difference, (k + 0.5) * period_s)
            for k in (2, len(differences) - 1)
        ),
        unit="V",
    )


class PreampBench(Bench):
    def __init__(
        self,
        dut: Block,
        condition: Condition,
        bias_current: float,
        common_mode: float,
        load_farads: float,
    ) -> None:
        self.dut = dut
        self.condition = condition
        self.bias_current = bias_current
        self.common_mode = common_mode
        self.load_farads = load_farads

    def _prepare_measure(self, common_mode: float) -> Simulation:
        """The operating point, the AC response and the offset's sweep about
        `common_mode`, in one simulation of the testbench."""
        return Simulation(
            bench=self.testbench(),
            condition=self.condition,
            analyses=[
                Op(),
                Ac(_AC_START_HZ, _AC_STOP_HZ, 20),
                _offset_sweep(common_mode),
            ],
        )

    @measurement(prepare=_prepare_measure, result=Measurements)
    def _measure(
        self: object, data: MeasurementData, common_mode: float
    ) -> Measurements:
        """The operating point, the differential frequency response and the
        offset, in one simulation (`Measurements`, preamp.proto), the
        offset from the sweep about `common_mode`."""
        (op, ac, dc) = data.sessions[0]
        response = np.asarray(ac.v("outp")) - np.asarray(ac.v("outn"))
        return Measurements(
            gain=Quantity(value=float(np.abs(response[0])), unit="V/V"),
            bandwidth=Quantity(
                value=analysis.cutoff_frequency(ac.x, response), unit="Hz"
            ),
            output_common_mode=Quantity(
                value=(op.scalar_v("outp") + op.scalar_v("outn")) / 2, unit="V"
            ),
            # The source's current flows from p through it to n; the
            # preamplifier draws current out of p.
            supply_current=Quantity(value=-op.scalar_i("VDD"), unit="A"),
            offset=Quantity(value=_input_offset(dc, common_mode), unit="V"),
        )

    def measure(self) -> MeasurementCall[PreampBench, Measurements]:
        """`_measure` about the bench's common mode, which it binds: the
        call that a spec declares."""
        return PreampBench._measure.call(common_mode=self.common_mode)

    def _prepare_offset(self, common_mode: float) -> Simulation:
        """The offset's sweep about `common_mode` alone."""
        return Simulation(
            bench=self.testbench(),
            condition=self.condition,
            analyses=[_offset_sweep(common_mode)],
        )

    @measurement(prepare=_prepare_offset, result=dimension("V"))
    def _offset(self: object, data: MeasurementData, common_mode: float) -> Quantity:
        """The input-referred offset, from the sweep about `common_mode`
        alone: for Monte Carlo samples, which need nothing else."""
        (dc,) = data.sessions[0]
        return Quantity(value=_input_offset(dc, common_mode), unit="V")

    def offset(self) -> MeasurementCall[PreampBench, Quantity]:
        """`_offset` about the bench's common mode, which it binds: the call
        that a spec declares."""
        return PreampBench._offset.call(common_mode=self.common_mode)

    def _prepare_recovery(
        self, period_s: float, large: float, small: float
    ) -> Simulation:
        """The recovery's transient, at steps of a 400th of `period_s`."""
        periods = len(_recovery_differences(large, small))
        return Simulation(
            bench=self.recovery_testbench(period_s, large, small),
            condition=self.condition,
            analyses=(
                Tran(
                    period_s / 400,
                    periods * period_s,
                    max_step_s=period_s / 400,
                ),
            ),
        )

    @measurement(prepare=_prepare_recovery, result=dimension("V"))
    def recovery(
        self: object, data: MeasurementData, period_s: float, large: float, small: float
    ) -> Quantity:
        """How far the outputs differ in the direction of a small input half
        a clock period after it follows a large one of the other sign.

        The input difference changes at the start of each period, as a SAR's
        DAC steps the inputs, and the comparator decides half a period
        later: equal inputs for a period, then `large`, `-small` for two
        periods, `-large`, and `small`. Returns the smaller of outn - outp
        half a period into the first small input and outp - outn half a
        period into the second, in volts.
        """
        return recovery_difference(data, period_s, large, small)

    def testbench(
        self, differences: Sequence[tuple[float, float]] = (), held: float = 0.0
    ) -> Block:
        """The testbench, with the inputs' difference stepping through
        `differences`, (time, inp - inn) points, if any, or held `held`
        apart at DC, inp - inn, about the common mode, as a SAR holds them
        off balance while its residue is large: the same testbench but for
        its sources' DC values. Not both: a transient's steps start where
        `differences` does, not where `held` holds the inputs."""
        if differences and held:
            raise ValueError(
                "testbench: the inputs step through differences or are held "
                f"{held:g} V apart at DC, not both"
            )
        cm = self.common_mode
        positive = [(t, cm + d / 2) for t, d in differences] or None
        negative = [(t, cm - d / 2) for t, d in differences] or None
        netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
        netlist.add(
            "DUT",
            self.dut,
            inp="inp",
            inn="inn",
            outp="outp",
            outn="outn",
            ibias="ibias",
            vdd="vdd",
            vss=GROUND,
        )
        netlist.add("VDD", parts.vsource(self.condition.vdd), p="vdd", n=GROUND)
        netlist.add("IBIAS", parts.isource(self.bias_current), p="vdd", n="ibias")
        # A differential AC input of 1 V, half on each input.
        netlist.add(
            "VINP",
            parts.vsource(cm + held / 2, ac=0.5, transient=positive),
            p="inp",
            n=GROUND,
        )
        netlist.add(
            "VINN",
            parts.vsource(
                cm - held / 2, ac=0.5, ac_phase_degrees=180, transient=negative
            ),
            p="inn",
            n=GROUND,
        )
        netlist.add("CLP", parts.capacitor(self.load_farads), a="outp", b=GROUND)
        netlist.add("CLN", parts.capacitor(self.load_farads), a="outn", b=GROUND)
        return netlist.build("testbench", [ground(GROUND)])

    def recovery_testbench(self, period_s: float, large: float, small: float) -> Block:
        """The testbench, its inputs' difference stepping at the start of
        each clock period of `period_s` through the recovery's differences
        (`_recovery_differences`), each step taking `_EDGE_FRACTION` of a
        period."""
        differences = _recovery_differences(large, small)
        edge = period_s * _EDGE_FRACTION
        times = [0.0]
        levels = [differences[0]]
        for k in range(1, len(differences)):
            times += [k * period_s, k * period_s + edge]
            levels += [differences[k - 1], differences[k]]
        return self.testbench(list(zip(times, levels)))
