"""A block whose spec reads its requirements: a measurement's declaration
takes a level from them, and a test a limit."""

from ledare.circuit import circuit_pb2
from ledare.parameters_pb2 import NoParameters
from ledare.pdk.pdk import Pdk
from ledare.quantity import quantity
from ledare.quantity.quantity import Quantity, value_in
from ledare.schematic import parts
from ledare.schematic.schematic import (
    GROUND,
    Block,
    Netlist,
    generator,
    ground,
    inp,
    out,
)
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
from ledare.spec.conditions import Condition
from ledare.spec.spec import Spec, expect, spec
from ledare.tests.requirements_files_test.required_pb2 import Required


@generator(
    parameters=NoParameters,
    ports=[inp("a", no_connect=True), out("y", no_connect=True)],
)
def required(params: NoParameters, pdk: Pdk, netlist: Netlist) -> None:
    """No devices: two ports, which nothing in the module connects."""


class LevelBench(Bench):
    def __init__(self, dut: Block, condition: Condition) -> None:
        self.condition = condition

    def _prepare_level(self, volts: float) -> Simulation:
        netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
        netlist.add("LEVEL", parts.vsource(volts), p="level", n=GROUND)
        return Simulation(
            netlist.build("level", [ground(GROUND)]), self.condition, (Op(),)
        )

    @measurement(prepare=_prepare_level, result=dimension("V"))
    def level(self, data: MeasurementData, volts: float) -> Quantity:
        """The level that a source of `volts` drives."""
        return Quantity(value=data.sessions[0][0].scalar_v("level"), unit="V")


class RequiredSpec(
    Spec[NoParameters, Required],
    no_operating_point="a fixture of requirement files, whose bench is a source alone",
    no_activity="a fixture of requirement files, whose bench is a source alone",
):
    def _level_bench(self, condition: Condition) -> BenchUse[LevelBench]:
        return use(
            LevelBench(self.dut, condition),
            LevelBench.level.call(value_in(self.requirements.level, "V")),
        )

    @spec(level=_level_bench)
    def test_level(self, condition: Condition, level: Quantity) -> None:
        stated = self.requirements.level
        # Within 1 nV, in the unit that the requirement states the level in.
        tolerance = Quantity(
            value=quantity.convert(1e-9, "V", stated.unit), unit=stated.unit
        )
        expect(level, "level").within(stated, tolerance)
        expect(level, "max_level").at_most(self.requirements.max_level)
