"""A block without a layout, of which no variant can be declared: a
variant's checks are those of a block with a layout."""

from __future__ import annotations

from ic.ledare.parameters_pb2 import NoParameters, NoRequirements
from ic.ledare.pdk.pdk import Pdk
from ic.ledare.schematic.schematic import Netlist, generator, inp, out
from ic.ledare.spec.conditions import Condition
from ic.ledare.spec.spec import Spec, expect, spec


@generator(parameters=NoParameters, ports=[inp("a"), out("y")])
def unlaid(p: NoParameters, pdk: Pdk, netlist: Netlist) -> None:
    netlist.net("a")
    netlist.net("y")


class UnlaidSpec(Spec[NoParameters, NoRequirements]):
    @spec()
    def test_modules(self, condition: Condition) -> None:
        expect(len(self.dut.package.modules), "modules", "").at_least(1)
