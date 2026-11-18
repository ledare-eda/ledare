"""Specification of the estimates' tests' transistor: its ports."""

from __future__ import annotations

from ledare.estimates_test.transistor_pb2 import TransistorParameters
from ledare.parameters_pb2 import NoRequirements
from ledare.spec.conditions import Condition
from ledare.spec.spec import Spec, expect_true, spec


class TransistorSpec(
    Spec[TransistorParameters, NoRequirements],
    no_operating_point="a test block, which no bench biases",
    no_activity="a test block, which no bench drives",
):
    @spec()
    def test_ports(self, condition: Condition) -> None:
        expect_true(self.dut.pins == ("b", "g"), "ports")
