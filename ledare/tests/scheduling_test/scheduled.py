"""Small declared simulations for exercising shared pools and check shards."""

from dataclasses import replace

from ledare.circuit import circuit_pb2
from ledare.parameters_pb2 import NoParameters, NoRequirements
from ledare.pdk.pdk import Pdk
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
from ledare.spec.bench import Bench, MeasurementData, Simulation, dimension, measurement
from ledare.spec.conditions import Condition, temperatures
from ledare.spec.spec import (
    Gradients,
    MonteCarlo,
    Samples,
    Spec,
    expect,
    gradient_sensitivity,
    spec,
)


@generator(
    parameters=NoParameters,
    ports=[inp("a", no_connect=True), out("y", no_connect=True)],
)
def scheduled(params: NoParameters, pdk: Pdk, netlist: Netlist) -> None:
    """No devices: two ports, which nothing in the module connects."""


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

    @measurement(prepare=_prepare_value, result=dimension("V"))
    def value(self, data: MeasurementData) -> Quantity:
        return Quantity(value=data.sessions[0][0].scalar_v("value"), unit="V")


def _volts(value: float) -> Quantity:
    return Quantity(value=value, unit="V")


class ScheduledSpec(
    Spec[NoParameters, NoRequirements],
    no_operating_point="a fixture of scheduling, whose bench is a source alone",
    no_activity="a fixture of scheduling, whose bench is a source alone",
):
    def _bench(self, condition: Condition) -> ScheduledBench:
        return ScheduledBench(self.dut, condition)

    @spec(temperatures(0, 1, 2, 3, 4, 5))
    def test_conditions(self, condition: Condition) -> None:
        temperature = Quantity(value=condition.temperature_c, unit="degC")
        expect(temperature, "temperature").between(
            Quantity(value=0, unit="degC"), Quantity(value=5, unit="degC")
        )

    @spec(values=MonteCarlo((_bench, ScheduledBench.value.call()), 12))
    def test_statistic(self, condition: Condition, values: Samples[Quantity]) -> None:
        total = sum(value_in(value, "V") - condition.temperature_c for value in values)
        expect(_volts(total), "sum").between(_volts(78), _volts(78))

    @spec(
        temperatures(0, 1, 2),
        values=MonteCarlo((_bench, ScheduledBench.value.call()), 5),
    )
    def test_keyed_statistic(
        self, condition: Condition, values: Samples[Quantity]
    ) -> None:
        expect(_volts(sum(value_in(value, "V") for value in values)), "sum").within(
            _volts(15 + 5 * condition.temperature_c), _volts(0)
        )

    @spec(values=Gradients((_bench, ScheduledBench.value.call())))
    def test_gradient(self, condition: Condition, values: Samples[Quantity]) -> None:
        gradient = gradient_sensitivity(values)
        per = gradient.threshold.nmos_x.unit
        expect(gradient.threshold.nmos_x, "threshold").within(
            Quantity(value=1e-6, unit=per), Quantity(value=1e-12, unit=per)
        )

    @spec(temperatures(0, 1), values=Gradients((_bench, ScheduledBench.value.call())))
    def test_gradient_grouped(
        self, condition: Condition, values: Samples[Quantity]
    ) -> None:
        self.test_gradient(condition, values)

    @spec(values=MonteCarlo((_bench, ScheduledBench.value.call()), 12))
    def test_shared_statistic(
        self, condition: Condition, values: Samples[Quantity]
    ) -> None:
        self.test_statistic(condition, values)

    @spec(values=Gradients((_bench, ScheduledBench.value.call())))
    def test_shared_gradient(
        self, condition: Condition, values: Samples[Quantity]
    ) -> None:
        self.test_gradient(condition, values)
