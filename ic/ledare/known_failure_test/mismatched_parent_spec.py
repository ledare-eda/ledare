"""Specification of the mismatched block's parent, which it meets."""

from __future__ import annotations

from ic.ledare.parameters_pb2 import NoParameters, NoRequirements
from ic.ledare.spec.conditions import Condition
from ic.ledare.spec.spec import Spec, expect_true, spec


class MismatchedParentSpec(Spec[NoParameters, NoRequirements]):
    @spec()
    def test_ports(self, condition: Condition) -> None:
        # Extraction lists them in the order of the layout's pins.
        expect_true(sorted(self.dut.pins) == ["a", "b", "g", "s"], "ports")
