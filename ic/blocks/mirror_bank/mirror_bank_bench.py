"""Measurements of the mirror bank.

An ideal current source feeds the reference current into `ibias`, and a
voltage source holds every output at one voltage, through a 0 V source of
its own that measures its current.
"""

from __future__ import annotations

from dataclasses import dataclass

import numpy as np

from ic.ledare.schematic import parts
from ic.ledare.schematic.schematic import Block, testbench
from ic.ledare.sim.simulator import Dc, Op
from ic.ledare.spec.conditions import Condition

_BENCH = """
    *-pIBIASn-*     *-pVOUTn-*
    |         |     |        |
  [gnd]    [ibias] [vo]    [gnd]

    *-pAAn-*     *-pABn-*     *-pACn-*     *-pADn-*
    |      |     |      |     |      |     |      |
   [vo] [outa]  [vo] [outb]  [vo] [outc]  [vo] [outd]

    DUT([ibias] [outa] [outb] [outc] [outd] vss)
                                             |
                                           [gnd]
"""

# The 0 V source that measures each output's current, by output net.
_AMMETERS = {"outa": "AA", "outb": "AB", "outc": "AC", "outd": "AD"}

# The step of the output voltage in a sweep, in volts: the compliance is
# interpolated between steps, to well within a millivolt.
_SWEEP_STEP = 10e-3


@dataclass(frozen=True)
class OperatingPoint:
    """The bank with every output at one voltage."""

    # The current each output sinks, in amperes, by output net.
    currents: dict[str, float]
    # The reference's gate (and drain) voltage, which whatever feeds
    # `ibias` must leave room for, in volts.
    input_voltage: float


@dataclass(frozen=True)
class OutputCurve:
    """The outputs' currents as their voltage sweeps from 0 to the
    supply."""

    voltage: np.ndarray
    # In amperes, by output net.
    currents: dict[str, np.ndarray]

    def span(self, output: str, nominal: float, fraction: float) -> tuple[float, float]:
        """The output voltages between which `output` sinks within
        `fraction` of `nominal` amperes, around half the sweep: from where
        it last rises into that band below it to where it first leaves it
        above, interpolated. Both are half the sweep if it is outside the
        band there."""
        voltage, current = self.voltage, self.currents[output]
        error = np.abs(current / nominal - 1) - fraction
        middle = int(np.argmin(np.abs(voltage - voltage[-1] / 2)))
        if error[middle] > 0:
            return float(voltage[middle]), float(voltage[middle])

        def edge(step: int) -> float:
            k = middle
            while 0 <= k + step < len(voltage) and error[k + step] <= 0:
                k += step
            if not 0 <= k + step < len(voltage):
                return float(voltage[k])
            # Where the error crosses the band's edge between k and k + step.
            e0, e1 = error[k], error[k + step]
            v0, v1 = voltage[k], voltage[k + step]
            return float(v0 + (v1 - v0) * e0 / (e0 - e1))

        return edge(-1), edge(1)


class MirrorBankBench:
    def __init__(self, dut: Block, condition: Condition, reference: float) -> None:
        self.dut = dut
        self.condition = condition
        self.reference = reference

    def testbench(self, output_voltage: float) -> Block:
        """The bank fed the reference current, with every output at
        `output_voltage`."""
        sources = {name: parts.vsource(0.0) for name in _AMMETERS.values()}
        return testbench(
            _BENCH,
            {
                "DUT": self.dut,
                "IBIAS": parts.isource(self.reference),
                "VOUT": parts.vsource(output_voltage),
                **sources,
            },
        )

    def operating_point(self, output_voltage: float) -> OperatingPoint:
        """The outputs' currents with every output at `output_voltage`."""
        (result,) = self.condition.simulator.run(self.testbench(output_voltage), [Op()])
        return OperatingPoint(
            currents={
                net: result.scalar_i(source) for net, source in _AMMETERS.items()
            },
            input_voltage=result.scalar_v("ibias"),
        )

    def output_curve(self, stop: float | None = None) -> OutputCurve:
        """The outputs' currents with every output swept from 0 to the
        supply. The simulation sweeps them to `stop` volts if that is
        higher: the bench has no supply, so conditions that differ only in
        the supply then simulate the same deck, which the simulator runs
        once."""
        vdd = self.condition.vdd
        (result,) = self.condition.simulator.run(
            self.testbench(0.0), [Dc("VOUT", 0.0, max(vdd, stop or vdd), _SWEEP_STEP)]
        )
        # The points up to the supply, which are a whole number of steps.
        kept = result.x <= vdd + _SWEEP_STEP / 2
        return OutputCurve(
            voltage=result.x[kept],
            currents={
                net: np.real(result.i(source)).astype(np.float64)[kept]
                for net, source in _AMMETERS.items()
            },
        )
