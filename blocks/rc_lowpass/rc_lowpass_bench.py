"""Measurements of an RC low-pass filter.

The bench holds its fixture, its preparations and its readers apart
(decisions/specs.md, "A bench holds its fixtures, its preparations and its
readers apart, ..."): `testbench` builds the filter from the bench's
configuration, the DUT; each preparation names it and its AC analysis; and
each reader reads its measurement's parameters and its data alone, its
`self` an `object`, so that ty refuses any reading of the bench. Every
parameter is the spec's own, so the measurements are public, and the spec
declares their calls.
"""

from __future__ import annotations

import numpy as np

from ledare import analysis
from ledare.circuit import circuit_pb2
from ledare.quantity.quantity import Quantity
from ledare.schematic import parts
from ledare.schematic.schematic import GROUND, Block, Netlist, ground
from ledare.sim.simulator import Ac
from ledare.spec.bench import (
    Bench,
    MeasurementData,
    Simulation,
    dimension,
    measurement,
)
from ledare.spec.conditions import Condition


def _frequency_response(data: MeasurementData) -> tuple[np.ndarray, np.ndarray]:
    """The frequencies and the complex response from in to out, of the AC
    analysis that `data` holds: what the measurements of the response read,
    each from the simulation that it prepares."""
    result = data.sessions[0][0]
    return result.x, np.asarray(result.v("out"))


class RcLowpassBench(Bench):
    def __init__(self, dut: Block, condition: Condition) -> None:
        self.dut = dut
        self.condition = condition

    def testbench(self) -> Block:
        """The filter's input driven by a source of 0 V and 1 V of AC, its
        output unloaded."""
        netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
        netlist.place("DUT", self.dut, {"in": "in", "out": "out", "vss": GROUND})
        netlist.add("VIN", parts.vsource(0, ac=1), p="in", n=GROUND)
        return netlist.build("testbench", [ground(GROUND)])

    def _prepare_frequency_response(
        self, start_hz: float, stop_hz: float
    ) -> Simulation:
        return Simulation(
            bench=self.testbench(),
            condition=self.condition,
            analyses=(Ac(start_hz, stop_hz, 50),),
        )

    @measurement(prepare=_prepare_frequency_response, result=dimension("Hz"))
    def cutoff_frequency(
        self: object, data: MeasurementData, start_hz: float, stop_hz: float
    ) -> Quantity:
        frequency, response = _frequency_response(data)
        return Quantity(value=analysis.cutoff_frequency(frequency, response), unit="Hz")

    def _prepare_input_capacitance(self, frequency_hz: float) -> Simulation:
        return Simulation(
            bench=self.testbench(),
            condition=self.condition,
            analyses=(Ac(frequency_hz, frequency_hz, 1),),
        )

    @measurement(prepare=_prepare_input_capacitance, result=dimension("F"))
    def input_capacitance(
        self: object, data: MeasurementData, frequency_hz: float
    ) -> Quantity:
        """The capacitance that the filter's input presents to what drives
        it, in farads, from the current into it at `frequency_hz`, far below
        the cutoff, where it is the capacitor's, with the wiring's, through
        the resistor: what a driver charges every time that it moves the
        input."""
        result = data.sessions[0][0]
        # ngspice's current of a source flows from p through it to n: the
        # current into the filter is its negative.
        current = -complex(np.asarray(result.i("VIN"))[0])
        return Quantity(value=current.imag / (2 * np.pi * frequency_hz), unit="F")

    def _prepare_passband_gain(self, frequency_hz: float) -> Simulation:
        return self._prepare_frequency_response(frequency_hz, frequency_hz * 10)

    @measurement(prepare=_prepare_passband_gain, result=dimension("V/V"))
    def passband_gain(
        self: object, data: MeasurementData, frequency_hz: float
    ) -> Quantity:
        frequency, response = _frequency_response(data)
        return Quantity(value=float(analysis.db(response)[0]), unit="dB")
