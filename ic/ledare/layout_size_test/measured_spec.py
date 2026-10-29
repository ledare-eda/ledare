"""Specification of the measured block: the size of its layout."""

from __future__ import annotations

from ic.ledare.parameters_pb2 import NoParameters, NoRequirements
from ic.ledare.spec.conditions import Condition
from ic.ledare.spec.spec import Spec, expect, spec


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
        expect(self.layout_size().area, "area", "m^2").between(1e-12, 100e-12)
