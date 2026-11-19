"""Specification of the block that places the block drawn from its stick
diagram, which it meets."""

from __future__ import annotations

from ledare.parameters_pb2 import NoRequirements
from ledare.spec.conditions import Condition
from ledare.spec.spec import Spec, expect_true, spec
from ledare.tests.stick_block_test.placing_pb2 import PlacingParameters


class PlacingSpec(
    Spec[PlacingParameters, NoRequirements],
    no_operating_point="a fixture of the stick diagrams' actions, which simulates nothing",
    no_activity="a fixture of the stick diagrams' actions, which simulates nothing",
):
    @spec()
    def test_ports(self, condition: Condition) -> None:
        expect_true(sorted(self.dut.pins) == ["d", "g", "s"], "ports")
