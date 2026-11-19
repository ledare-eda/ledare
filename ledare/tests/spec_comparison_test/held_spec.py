"""The Python spec of :held, the spec comparison's fixture: the current that
a source at half the supply drives into its resistor, at two corners and at
the nominal condition, which its spec of data (held.bench, held.spec)
measures alike."""

from __future__ import annotations

from ledare.circuit import circuit_pb2
from ledare.quantity.quantity import Quantity
from ledare.schematic import parts
from ledare.schematic.schematic import GROUND, Block, Netlist, ground
from ledare.sim.simulator import Op
from ledare.spec.bench import (
    Bench,
    BenchUse,
    MeasurementData,
    Simulation,
    dimension,
    measurement,
    use,
)
from ledare.spec.conditions import Condition, corners
from ledare.spec.spec import Spec, expect, operating_point, spec
from ledare.tests.spec_comparison_test.held_pb2 import (
    HeldParameters,
    HeldRequirements,
)


class HeldBench(Bench):
    def __init__(self, dut: Block, condition: Condition) -> None:
        self.dut = dut
        self.condition = condition

    def testbench(self) -> Block:
        """The resistor held at half the supply."""
        netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
        netlist.add("DUT", self.dut, a="a", vss=GROUND)
        netlist.add("VA", parts.vsource(self.condition.vdd / 2), p="a", n=GROUND)
        return netlist.build("testbench", [ground(GROUND)])

    def _prepare_current(self) -> Simulation:
        return Simulation(
            bench=self.testbench(), condition=self.condition, analyses=(Op(),)
        )

    @measurement(prepare=_prepare_current, result=dimension("A"))
    def current(self: object, data: MeasurementData) -> Quantity:
        """The current that the source drives into the resistor."""
        return Quantity(value=-data.sessions[0][0].scalar_i("VA"), unit="A")


class HeldSpec(
    Spec[HeldParameters, HeldRequirements],
    no_activity="a resistor held at DC",
):
    def _current(self, condition: Condition) -> BenchUse[HeldBench]:
        bench = HeldBench(self.dut, condition)
        return use(bench, HeldBench.current.call())

    @operating_point(typical=True)
    def held(self, condition: Condition) -> Block:
        """The resistor held at half the supply, as the tests measure it."""
        return HeldBench(self.dut, condition).testbench()

    @spec(corners("tt", "ss"), current=_current)
    def test_current(self, condition: Condition, current: Quantity) -> None:
        expect(current, "current").at_most(self.requirements.max_current)

    @spec(current=_current)
    def test_flowing(self, condition: Condition, current: Quantity) -> None:
        expect(current, "flowing").at_least(Quantity(value=1e-09, unit="A"))
