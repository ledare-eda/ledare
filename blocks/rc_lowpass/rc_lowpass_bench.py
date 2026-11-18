"""Measurements of an RC low-pass filter."""

from __future__ import annotations

import numpy as np

from ledare import analysis
from ledare.circuit import circuit_pb2
from ledare.quantity.quantity import Quantity
from ledare.schematic import parts
from ledare.schematic.schematic import GROUND, Block, Netlist, ground
from ledare.sim.simulator import Ac
from ledare.spec.bench import (
    UNDECLARED,
    Bench,
    MeasurementData,
    Simulation,
    dimension,
    measurement,
)
from ledare.spec.conditions import Condition


class RcLowpassBench(Bench):
    def __init__(self, dut: Block, condition: Condition) -> None:
        self.dut = dut
        self.condition = condition

    def _bench(self) -> Block:
        netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
        netlist.place("DUT", self.dut, {"in": "in", "out": "out", "vss": GROUND})
        netlist.add("VIN", parts.vsource(0, ac=1), p="in", n=GROUND)
        return netlist.build("testbench", [ground(GROUND)])

    def _prepare_frequency_response(
        self, start_hz: float, stop_hz: float
    ) -> Simulation:
        bench = self._bench()
        return Simulation(
            bench=bench, condition=self.condition, analyses=(Ac(start_hz, stop_hz, 50),)
        )

    @measurement(prepare=_prepare_frequency_response, result=UNDECLARED)
    def frequency_response(
        self, data: MeasurementData, start_hz: float, stop_hz: float
    ) -> tuple[np.ndarray, np.ndarray]:
        """Frequencies and the complex response from in to out."""
        result = data.sessions[0][0]
        return result.x, np.asarray(result.v("out"))

    @measurement(prepare=_prepare_frequency_response, result=dimension("Hz"))
    def cutoff_frequency(
        self, data: MeasurementData, start_hz: float, stop_hz: float
    ) -> Quantity:
        frequency, response = type(self).frequency_response.read(
            self, data, start_hz, stop_hz
        )
        return Quantity(value=analysis.cutoff_frequency(frequency, response), unit="Hz")

    def _prepare_input_capacitance(self, frequency_hz: float) -> Simulation:
        bench = self._bench()
        return Simulation(
            bench=bench,
            condition=self.condition,
            analyses=(Ac(frequency_hz, frequency_hz, 1),),
        )

    @measurement(prepare=_prepare_input_capacitance, result=dimension("F"))
    def input_capacitance(self, data: MeasurementData, frequency_hz: float) -> Quantity:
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
    def passband_gain(self, data: MeasurementData, frequency_hz: float) -> Quantity:
        frequency, response = type(self).frequency_response.read(
            self, data, frequency_hz, frequency_hz * 10
        )
        return Quantity(value=float(analysis.db(response)[0]), unit="dB")
