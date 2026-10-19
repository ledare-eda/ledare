"""Measurements of an RC low-pass filter."""

from __future__ import annotations

import numpy as np

from ic.ledare import analysis
from ic.ledare.circuit import circuit_pb2
from ic.ledare.schematic import parts
from ic.ledare.schematic.schematic import GROUND, Block, Netlist, ground
from ic.ledare.spec.conditions import Condition


class RcLowpassBench:
    def __init__(self, dut: Block, condition: Condition) -> None:
        self.dut = dut
        self.condition = condition

    def _bench(self) -> Block:
        netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
        netlist.place("DUT", self.dut, {"in": "in", "out": "out", "vss": GROUND})
        netlist.add("VIN", parts.vsource(0, ac=1), p="in", n=GROUND)
        return netlist.build("testbench", [ground(GROUND)])

    def frequency_response(
        self, start_hz: float, stop_hz: float
    ) -> tuple[np.ndarray, np.ndarray]:
        """Frequencies and the complex response from in to out."""
        bench = self._bench()
        result = self.condition.simulator.ac(bench, start_hz, stop_hz, 50)
        return result.x, np.asarray(result.v("out"))

    def cutoff_frequency(self, start_hz: float, stop_hz: float) -> float:
        frequency, response = self.frequency_response(start_hz, stop_hz)
        return analysis.cutoff_frequency(frequency, response)

    def input_capacitance(self, frequency_hz: float) -> float:
        """The capacitance that the filter's input presents to what drives
        it, in farads, from the current into it at `frequency_hz`, far below
        the cutoff, where it is the capacitor's, with the wiring's, through
        the resistor: what a driver charges every time that it moves the
        input."""
        bench = self._bench()
        result = self.condition.simulator.ac(bench, frequency_hz, frequency_hz, 1)
        # ngspice's current of a source flows from p through it to n: the
        # current into the filter is its negative.
        current = -complex(np.asarray(result.i("VIN"))[0])
        return current.imag / (2 * np.pi * frequency_hz)

    def passband_gain_db(self, frequency_hz: float) -> float:
        frequency, response = self.frequency_response(frequency_hz, frequency_hz * 10)
        return float(analysis.db(response)[0])
