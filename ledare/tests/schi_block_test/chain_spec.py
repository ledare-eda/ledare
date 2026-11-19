"""The spec of :chain, a block whose drawn schematic places another's,
which simulates nothing and holds what its circuit has: two stages."""

from __future__ import annotations

from ledare.parameters_pb2 import NoRequirements
from ledare.quantity.quantity import Quantity
from ledare.spec.conditions import Condition
from ledare.spec.spec import Spec, expect, spec
from ledare.tests.schi_block_test.schi_block_pb2 import ChainParameters


class ChainSpec(
    Spec[ChainParameters, NoRequirements],
    no_operating_point="a fixture of a drawn schematic's build, which simulates nothing",
    no_activity="a fixture of a drawn schematic's build, which simulates nothing",
):
    @spec()
    def test_stages(self, condition: Condition) -> None:
        stages = len(self.dut.module.netlist.instances)
        two = Quantity(value=2, unit="1")
        expect(Quantity(value=stages, unit="1"), "stages").between(two, two)
