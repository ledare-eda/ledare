"""Specification of variant_test's block: the area of its layout, within
the limits that its requirements give, and, where they ask for it, what
only the schematic meets."""

from __future__ import annotations

from ic.ledare.quantity.quantity import value_in
from ic.ledare.spec.conditions import Condition
from ic.ledare.spec.spec import Spec, expect, expect_true, spec
from ic.ledare.variant_test.sized_pb2 import SizedParameters, SizedRequirements


class SizedSpec(
    Spec[SizedParameters, SizedRequirements],
    no_operating_point="a fixture of variants, which simulates nothing",
    no_activity="a fixture of variants, which simulates nothing",
):
    @spec()
    def test_area(self, condition: Condition) -> None:
        # No least area where the use states none.
        least = self.requirements.min_area
        expect(self.layout_size().area, "area", "m^2").between(
            value_in(least, "m^2") if self.requirements.HasField("min_area") else 0.0,
            value_in(self.requirements.max_area, "m^2"),
        )

    @spec()
    def test_schematic_only(self, condition: Condition) -> None:
        # After layout, the block under test is the extracted netlist,
        # whose source is the schematic (`Block.schematic`): where the use
        # asks for it, a shortfall after layout alone, which its target
        # lists for `postlayout`.
        extracted = self.dut.schematic is not None
        expect_true(not (self.requirements.schematic_only and extracted), "unextracted")
