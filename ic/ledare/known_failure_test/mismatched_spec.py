"""Specification of the mismatched block, which it meets."""

from __future__ import annotations

from ic.ledare.parameters_pb2 import NoParameters, NoRequirements
from ic.ledare.spec.conditions import Condition
from ic.ledare.spec.spec import Spec, expect_true, spec


class MismatchedSpec(
    Spec[NoParameters, NoRequirements],
    no_operating_point="a test block, which no bench biases",
    no_activity="a test block, which no bench drives",
):
    @spec()
    def test_ports(self, condition: Condition) -> None:
        expect_true(self.dut.pins == ("a", "b", "g", "s"), "ports")
