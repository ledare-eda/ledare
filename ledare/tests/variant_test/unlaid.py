"""A block without a layout, of which a variant that doesn't say so
(`has_layout = False`) fails to build, and which a parent with a layout
can't name as a child."""

from __future__ import annotations

from ledare.parameters_pb2 import NoParameters, NoRequirements
from ledare.pdk.pdk import Pdk
from ledare.quantity.quantity import Quantity
from ledare.schematic.schematic import Netlist, generator, inp, out
from ledare.spec.conditions import Condition
from ledare.spec.spec import Spec, expect, spec


@generator(
    parameters=NoParameters,
    ports=[inp("a", no_connect=True), out("y", no_connect=True)],
)
def unlaid(p: NoParameters, pdk: Pdk, netlist: Netlist) -> None:
    """No devices: two ports, which nothing in the module connects."""


class UnlaidSpec(
    Spec[NoParameters, NoRequirements],
    no_operating_point="a fixture of variants, which simulates nothing",
    no_activity="a fixture of variants, which simulates nothing",
):
    @spec()
    def test_modules(self, condition: Condition) -> None:
        modules = Quantity(value=len(self.dut.package.modules), unit="1")
        expect(modules, "modules").at_least(Quantity(value=1, unit="1"))
