"""The spec of :bias and :second_bias, two blocks of one drawn schematic's
file, which simulates nothing and holds what its circuit has: a transistor
and the resistor that feeds it."""

from __future__ import annotations

from ledare.parameters_pb2 import NoRequirements
from ledare.quantity.quantity import Quantity
from ledare.spec.conditions import Condition
from ledare.spec.spec import Spec, expect, spec
from ledare.tests.schi_block_test.schi_block_pb2 import BiasParameters


class BiasSpec(
    Spec[BiasParameters, NoRequirements],
    no_operating_point="a fixture of a drawn schematic's build, which simulates nothing",
    no_activity="a fixture of a drawn schematic's build, which simulates nothing",
):
    @spec()
    def test_devices(self, condition: Condition) -> None:
        devices = len(self.dut.module.netlist.devices)
        two = Quantity(value=2, unit="1")
        expect(Quantity(value=devices, unit="1"), "devices").between(two, two)
