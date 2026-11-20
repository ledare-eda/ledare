"""Specification of the block drawn from its stick diagram: the size of its
layout, which its spec tests measure from what its layout action drew."""

from __future__ import annotations

from ledare.parameters_pb2 import NoRequirements
from ledare.quantity.quantity import Quantity
from ledare.spec.conditions import Condition
from ledare.spec.spec import Spec, expect, spec
from ledare.tests.stick_block_test.drawn_pb2 import DrawnParameters


class DrawnSpec(
    Spec[DrawnParameters, NoRequirements],
    no_operating_point="a fixture of the stick diagrams' actions, which simulates nothing",
    no_activity="a fixture of the stick diagrams' actions, which simulates nothing",
):
    @spec()
    def test_area(self, condition: Condition) -> None:
        # The cell of one transistor and its tap is about 10 um^2 on
        # gf180mcuD, and the wide variants' (BUILD.bazel) about 600 um^2;
        # the bounds are loose, as what is tested is that the layout is
        # drawn at all.
        expect(self.layout_size().area, "area").between(
            Quantity(value=1e-12, unit="m^2"), Quantity(value=2000e-12, unit="m^2")
        )
