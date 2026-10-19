"""Pure measurements for exercising scheduling without expensive simulations."""

from ic.ledare.parameters_pb2 import NoParameters
from ic.ledare.pdk.pdk import Pdk
from ic.ledare.schematic.schematic import Netlist, generator, inp, out
from ic.ledare.spec.conditions import Condition, temperatures
from ic.ledare.spec.spec import (
    Gradients,
    MeasuredValues,
    MonteCarlo,
    Spec,
    expect,
    spec,
)


@generator(params=NoParameters, ports=[inp("a"), out("y")])
def scheduled(params: NoParameters, pdk: Pdk, netlist: Netlist) -> None:
    netlist.net("a")
    netlist.net("y")


class ScheduledSpec(Spec[NoParameters]):
    @spec(temperatures(0, 1, 2, 3, 4, 5))
    def test_conditions(self, condition: Condition) -> None:
        expect(condition.temperature_c, "temperature").between(0, 5)

    def measure_sample(self, condition: Condition) -> float:
        return float(condition.sample)

    @spec(measurements=MonteCarlo("measure_sample", 12))
    def test_statistic(self, condition: Condition, values: MeasuredValues) -> None:
        expect(sum(values.scalars()), "sum").between(78, 78)

    def measure_keyed(self, condition: Condition) -> dict[str, float]:
        return {"value": condition.sample + condition.temperature_c}

    @spec(temperatures(0, 1, 2), measurements=MonteCarlo("measure_keyed", 5))
    def test_keyed_statistic(
        self, condition: Condition, values: MeasuredValues
    ) -> None:
        expected = 15 + 5 * condition.temperature_c
        expect(sum(value["value"] for value in values.mappings()), "sum").within(
            expected, 0
        )

    def measure_gradient(self, condition: Condition) -> dict[str, float]:
        assert condition.gradient is not None
        return {"value": condition.gradient.size * condition.gradient.dx * 1e-6}

    @spec(measurements=Gradients("measure_gradient"))
    def test_gradient(self, condition: Condition, values: MeasuredValues) -> None:
        gradient = values.gradients()["value"]
        expect(gradient.threshold.nmos_x, "threshold").within(1e-6, 1e-12)

    @spec(temperatures(0, 1), measurements=Gradients("measure_gradient"))
    def test_gradient_grouped(
        self, condition: Condition, values: MeasuredValues
    ) -> None:
        self.test_gradient(condition, values)

    @spec(measurements=MonteCarlo("measure_sample", 12))
    def test_inline_statistic(
        self, condition: Condition, values: MeasuredValues
    ) -> None:
        self.test_statistic(condition, values)

    @spec(measurements=Gradients("measure_gradient"))
    def test_inline_gradient(
        self, condition: Condition, values: MeasuredValues
    ) -> None:
        self.test_gradient(condition, values)
