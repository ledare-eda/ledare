"""A block that places the resistor that gives its own figure in place of
Ledare's estimate of its mismatch (`resistor_overridden` in BUILD.bazel),
whose own Monte Carlo samples deal the resistor's units by Ledare's
estimate all the same: a parent's spec follows its own declines and
overrides, never its children's (proposals/done/estimates.md, decision 6)."""

from __future__ import annotations

import statistics

from ledare.parameters_pb2 import NoRequirements
from ledare.pdk.pdk import Pdk
from ledare.quantity.quantity import Quantity, value_in
from ledare.schematic.schematic import Netlist, generator, ground, inout
from ledare.spec.conditions import Condition
from ledare.spec.spec import MonteCarlo, Samples, Spec, expect, sigma, spec
from ledare.tests.estimates_test.parent_pb2 import ParentParameters
from ledare.tests.estimates_test.resistor import SAMPLES, ResistorBench, resistor


@generator(parameters=ParentParameters, ports=[inout("a"), ground("b")])
def parent(params: ParentParameters, pdk: Pdk, netlist: Netlist) -> None:
    netlist.add("X1", resistor(params.resistor, pdk), a="a", b="b")


class ParentSpec(
    Spec[ParentParameters, NoRequirements],
    no_operating_point="a fixture of Ledare's estimates, a resistor alone",
    no_activity="a fixture of Ledare's estimates, a resistor alone",
):
    def _bench(self, condition: Condition) -> ResistorBench:
        return ResistorBench(self.dut, condition)

    @spec(resistances=MonteCarlo((_bench, ResistorBench.resistance.call()), SAMPLES))
    def test_spread(self, condition: Condition, resistances: Samples[Quantity]) -> None:
        """The resistance's 3-sigma spread, relative to its mean, from
        mismatch alone, as the resistor's own spec measures it."""
        ohms = [value_in(r, "ohm") for r in resistances]
        average = Quantity(value=statistics.fmean(ohms), unit="ohm")
        spread = (3 * sigma(resistances) / average).stated("1")
        expect(spread, "spread_3sigma").at_most(Quantity(value=0.1, unit="1"))
