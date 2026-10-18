"""Pure measurements for exercising scheduling without expensive simulations."""

from ic.ledare.parameters_pb2 import NoParameters
from ic.ledare.pdk.pdk import Pdk
from ic.ledare.schematic.schematic import Netlist, generator, inp, out
from ic.ledare.spec.conditions import Condition, temperatures
from ic.ledare.spec.spec import Spec, evaluate, expect, per_gradient, spec


@generator(params=NoParameters, ports=[inp("a"), out("y")])
def scheduled(params: NoParameters, pdk: Pdk, netlist: Netlist) -> None:
    netlist.net("a")
    netlist.net("y")


class ScheduledSpec(Spec[NoParameters]):
    @spec(temperatures(0, 1, 2, 3, 4, 5))
    def test_conditions(self, condition: Condition) -> None:
        expect(condition.temperature_c, "temperature").between(0, 5)

    @spec()
    def test_statistic(self, condition: Condition) -> None:
        samples = evaluate(lambda c: c.sample, condition.monte_carlo(12))
        expect(float(sum(samples)), "sum").between(78, 78)

    @spec()
    def test_gradient(self, condition: Condition) -> None:
        def measure(c: Condition) -> float:
            assert c.gradient is not None
            return c.gradient.size * c.gradient.dx * 1e-6

        gradient = per_gradient(measure, condition)
        expect(gradient.threshold.nmos_x, "threshold").within(1e-6, 1e-12)
