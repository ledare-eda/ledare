"""Specification of the block that places the block drawn from its
procedural layout, which it meets."""

from __future__ import annotations

from ledare.parameters_pb2 import NoRequirements
from ledare.spec.conditions import Condition
from ledare.spec.spec import Spec, expect_true, spec
from ledare.tests.script_layout_test.placing_pb2 import PlacingParameters


class PlacingSpec(
    Spec[PlacingParameters, NoRequirements],
    no_operating_point="a fixture of the procedural layouts' actions, which simulates nothing",
    no_activity="a fixture of the procedural layouts' actions, which simulates nothing",
):
    @spec()
    def test_ports(self, condition: Condition) -> None:
        expect_true(sorted(self.dut.pins) == ["in", "out", "vss"], "ports")
