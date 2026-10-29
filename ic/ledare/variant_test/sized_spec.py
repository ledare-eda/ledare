"""Specification of variant_test's block: the area of its layout, within
the limits that its requirements give."""

from __future__ import annotations

from ic.ledare.spec.conditions import Condition
from ic.ledare.spec.spec import Spec, expect, spec
from ic.ledare.variant_test.sized_pb2 import SizedParameters, SizedRequirements


class SizedSpec(
    Spec[SizedParameters, SizedRequirements],
    no_operating_point="a fixture of variants, which simulates nothing",
    no_activity="a fixture of variants, which simulates nothing",
):
    @spec()
    def test_area(self, condition: Condition) -> None:
        expect(self.layout_size().area, "area", "m^2").between(
            self.requirements.min_area.square_meters,
            self.requirements.max_area.square_meters,
        )
