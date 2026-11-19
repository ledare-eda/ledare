"""Measurements of a current mirror.

The bench holds its fixture, its preparation and its readers apart
(decisions/specs.md, "A bench holds its fixtures, its preparations and its
readers apart, ..."): `testbench` builds the mirror from the bench's
configuration, the DUT and the condition, and from its own arguments, the
input current and the output's level; `_prepare_output_current` names it
and its operating point; and each reader reads its measurement's parameters
and its data alone, its `self` an `object`, so that ty refuses any reading
of the bench. Every parameter is the spec's own, so the measurements are
public, and the spec declares their calls.
"""

from __future__ import annotations

from ledare.circuit import circuit_pb2
from ledare.quantity.quantity import Quantity
from ledare.schematic import parts
from ledare.schematic.schematic import GROUND, Block, Netlist, ground
from ledare.sim.simulator import Op
from ledare.spec.bench import Bench, MeasurementData, Simulation, dimension, measurement
from ledare.spec.conditions import Condition


class CurrentMirrorBench(Bench):
    def __init__(self, dut: Block, condition: Condition) -> None:
        self.dut = dut
        self.condition = condition

    def testbench(self, input_current: float, output_voltage: float) -> Block:
        """The mirror with `input_current` into its input and the output
        held at `output_voltage`."""
        netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
        netlist.add("DUT", self.dut, iin="iin", iout="iout", vss=GROUND)
        netlist.add("VDD", parts.vsource(self.condition.vdd), p="vdd", n=GROUND)
        netlist.add("IIN", parts.isource(input_current), p="vdd", n="iin")
        netlist.add("VOUT", parts.vsource(output_voltage), p="iout", n=GROUND)
        return netlist.build("testbench", [ground(GROUND)])

    def _prepare_output_current(
        self, input_current: float, output_voltage: float
    ) -> Simulation:
        return Simulation(
            bench=self.testbench(input_current, output_voltage),
            condition=self.condition,
            analyses=(Op(),),
        )

    @measurement(prepare=_prepare_output_current, result=dimension("A"))
    def output_current(
        self: object, data: MeasurementData, input_current: float, output_voltage: float
    ) -> Quantity:
        """The current the mirror sinks at its output, in amperes, with
        `input_current` into its input and the output held at
        `output_voltage`."""
        result = data.sessions[0][0]
        # The source's current flows from p through it to n; the mirror draws
        # current out of p.
        return Quantity(value=-result.scalar_i("VOUT"), unit="A")

    @measurement(prepare=_prepare_output_current, result=dimension("A/A"))
    def current_ratio(
        self: object, data: MeasurementData, input_current: float, output_voltage: float
    ) -> Quantity:
        """The measured output current relative to the imposed input."""
        return Quantity(
            value=-data.sessions[0][0].scalar_i("VOUT") / input_current, unit="A/A"
        )
