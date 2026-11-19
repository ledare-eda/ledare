"""The spec of :scripted, a block whose schematic is a script, which
simulates nothing and holds what its circuit has: a resistor a unit."""

from __future__ import annotations

from ledare.parameters_pb2 import NoRequirements
from ledare.quantity.quantity import Quantity
from ledare.spec.conditions import Condition
from ledare.spec.spec import Spec, expect, spec
from ledare.tests.script_block_test.script_block_pb2 import ScriptedParameters


class ScriptedSpec(
    Spec[ScriptedParameters, NoRequirements],
    no_operating_point="a fixture of a script's build, which simulates nothing",
    no_activity="a fixture of a script's build, which simulates nothing",
):
    @spec()
    def test_resistors(self, condition: Condition) -> None:
        resistors = len(self.dut.module.netlist.devices)
        units = Quantity(value=self.parameters.units, unit="1")
        expect(Quantity(value=resistors, unit="1"), "resistors").between(units, units)
