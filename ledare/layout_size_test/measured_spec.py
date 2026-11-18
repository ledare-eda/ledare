"""Specification of the measured block: the size of its layout."""

from __future__ import annotations

from ledare.parameters_pb2 import NoParameters, NoRequirements
from ledare.quantity.quantity import Quantity
from ledare.spec.conditions import Condition
from ledare.spec.spec import Spec, expect, spec


class MeasuredSpec(
    Spec[NoParameters, NoRequirements],
    no_operating_point="a fixture of the layout's size, which simulates nothing",
    no_activity="a fixture of the layout's size, which simulates nothing",
):
    @spec()
    def test_area(self, condition: Condition) -> None:
        # The cell of one transistor and its tap is about 10 um^2 on
        # gf180mcuD; the bounds are loose, as what is tested is that the
        # spec tests measure the layout at all.
        area = Quantity(value=self.layout_size().area, unit="m^2")
        expect(area, "area").between(
            Quantity(value=1e-12, unit="m^2"), Quantity(value=100e-12, unit="m^2")
        )
