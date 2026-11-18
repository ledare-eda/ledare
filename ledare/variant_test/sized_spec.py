"""Specification of variant_test's block: the area of its layout, within
the limits that its requirements give, and, where they ask for it, what
only the schematic meets."""

from __future__ import annotations

from ledare.quantity.quantity import Quantity, value_in
from ledare.spec.conditions import Condition
from ledare.spec.spec import Spec, expect, expect_true, spec
from ledare.variant_test.sized_pb2 import SizedParameters, SizedRequirements


class SizedSpec(
    Spec[SizedParameters, SizedRequirements],
    no_operating_point="a fixture of variants, which simulates nothing",
    no_activity="a fixture of variants, which simulates nothing",
):
    @spec()
    def test_area(self, condition: Condition) -> None:
        # The range in the unit of the most area that the use states; no
        # least area where it states none.
        most = self.requirements.max_area
        least = (
            value_in(self.requirements.min_area, most.unit)
            if self.requirements.HasField("min_area")
            else 0.0
        )
        expect(Quantity(value=self.layout_size().area, unit="m^2"), "area").between(
            Quantity(value=least, unit=most.unit), most
        )

    @spec()
    def test_schematic_only(self, condition: Condition) -> None:
        # After layout, the block under test is the extracted netlist,
        # whose source is the schematic (`Block.schematic`): where the use
        # asks for it, a shortfall after layout alone, which its target
        # lists for `postlayout`.
        extracted = self.dut.schematic is not None
        expect_true(not (self.requirements.schematic_only and extracted), "unextracted")
