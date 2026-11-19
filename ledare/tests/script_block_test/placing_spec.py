"""The spec of :placing, a block whose script places another's, which
simulates nothing and holds what its circuit has: a chain a copy."""

from __future__ import annotations

from ledare.parameters_pb2 import NoRequirements
from ledare.quantity.quantity import Quantity
from ledare.spec.conditions import Condition
from ledare.spec.spec import Spec, expect, spec
from ledare.tests.script_block_test.script_block_pb2 import PlacingParameters


class PlacingSpec(
    Spec[PlacingParameters, NoRequirements],
    no_operating_point="a fixture of a script's build, which simulates nothing",
    no_activity="a fixture of a script's build, which simulates nothing",
):
    @spec()
    def test_chains(self, condition: Condition) -> None:
        chains = len(self.dut.module.netlist.instances)
        copies = Quantity(value=self.parameters.copies, unit="1")
        expect(Quantity(value=chains, unit="1"), "chains").between(copies, copies)
