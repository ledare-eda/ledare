"""Specification of the mismatched block's parent, which it meets."""

from __future__ import annotations

from ledare.parameters_pb2 import NoRequirements
from ledare.spec.conditions import Condition
from ledare.spec.spec import Spec, expect_true, spec
from ledare.tests.known_failure_test.mismatched_parent_pb2 import (
    MismatchedParentParameters,
)


class MismatchedParentSpec(
    Spec[MismatchedParentParameters, NoRequirements],
    no_operating_point="a test block, which no bench biases",
    no_activity="a test block, which no bench drives",
):
    @spec()
    def test_ports(self, condition: Condition) -> None:
        # Extraction lists them in the order of the layout's pins.
        expect_true(sorted(self.dut.pins) == ["a", "b", "g", "s"], "ports")
