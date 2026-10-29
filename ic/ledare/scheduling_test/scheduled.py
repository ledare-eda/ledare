"""Small declared simulations for exercising shared pools and check shards."""

from dataclasses import replace

from ic.ledare.circuit import circuit_pb2
from ic.ledare.parameters_pb2 import NoParameters, NoRequirements
from ic.ledare.pdk.pdk import Pdk
from ic.ledare.schematic import parts
from ic.ledare.schematic.schematic import (
    GROUND,
    Block,
    Netlist,
    generator,
    ground,
    inp,
    out,
)
from ic.ledare.sim.simulator import Op
from ic.ledare.spec.bench import Bench, MeasurementData, Simulation, measurement
from ic.ledare.spec.conditions import Condition, temperatures
from ic.ledare.spec.spec import (
    BenchSamples,
    Gradients,
    MonteCarlo,
    Spec,
    expect,
    gradient_sensitivity,
    spec,
)


@generator(parameters=NoParameters, ports=[inp("a"), out("y")])
def scheduled(params: NoParameters, pdk: Pdk, netlist: Netlist) -> None:
    netlist.net("a")
    netlist.net("y")


class ScheduledBench(Bench):
    def __init__(self, dut: Block, condition: Condition) -> None:
        self.condition = condition

    def _prepare_value(self) -> Simulation:
        value = self.condition.sample + self.condition.temperature_c
        if self.condition.gradient is not None:
            gradient = self.condition.gradient
            value += gradient.size * gradient.dx * 1e-6
        netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
        netlist.add("VALUE", parts.vsource(value), p="value", n=GROUND)
        # The source represents the case directly; it has no transistor layout.
        return Simulation(
            netlist.build("value", [ground(GROUND)]),
            replace(self.condition, gradient=None),
            (Op(),),
        )

    @measurement(prepare=_prepare_value)
    def value(self, data: MeasurementData) -> float:
        return data.sessions[0][0].scalar_v("value")


class ScheduledSpec(
    Spec[NoParameters, NoRequirements],
    no_operating_point="a fixture of scheduling, whose bench is a source alone",
    no_activity="a fixture of scheduling, whose bench is a source alone",
):
    def _bench(self, condition: Condition) -> ScheduledBench:
        return ScheduledBench(self.dut, condition)

    @spec(temperatures(0, 1, 2, 3, 4, 5))
    def test_conditions(self, condition: Condition) -> None:
        expect(condition.temperature_c, "temperature").between(0, 5)

    @spec(benches=(MonteCarlo((_bench, ScheduledBench.value.call()), 12),))
    def test_statistic(
        self, condition: Condition, values: BenchSamples[ScheduledBench]
    ) -> None:
        expect(
            sum(bench.value() - condition.temperature_c for bench in values), "sum"
        ).between(78, 78)

    @spec(
        temperatures(0, 1, 2),
        benches=(MonteCarlo((_bench, ScheduledBench.value.call()), 5),),
    )
    def test_keyed_statistic(
        self, condition: Condition, values: BenchSamples[ScheduledBench]
    ) -> None:
        expect(sum(bench.value() for bench in values), "sum").within(
            15 + 5 * condition.temperature_c, 0
        )

    @spec(benches=(Gradients((_bench, ScheduledBench.value.call())),))
    def test_gradient(
        self, condition: Condition, values: BenchSamples[ScheduledBench]
    ) -> None:
        gradient = gradient_sensitivity([bench.value() for bench in values])
        expect(gradient.threshold.nmos_x, "threshold").within(1e-6, 1e-12)

    @spec(
        temperatures(0, 1), benches=(Gradients((_bench, ScheduledBench.value.call())),)
    )
    def test_gradient_grouped(
        self, condition: Condition, values: BenchSamples[ScheduledBench]
    ) -> None:
        self.test_gradient(condition, values)

    @spec(benches=(MonteCarlo((_bench, ScheduledBench.value.call()), 12),))
    def test_shared_statistic(
        self, condition: Condition, values: BenchSamples[ScheduledBench]
    ) -> None:
        self.test_statistic(condition, values)

    @spec(benches=(Gradients((_bench, ScheduledBench.value.call())),))
    def test_shared_gradient(
        self, condition: Condition, values: BenchSamples[ScheduledBench]
    ) -> None:
        self.test_gradient(condition, values)
