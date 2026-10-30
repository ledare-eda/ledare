"""Specification of the unfinished block, which it meets before layout, and
after it unless its parameters ask for what only the schematic meets."""

from __future__ import annotations

from ic.ledare.known_failure_test.unfinished_pb2 import UnfinishedParameters
from ic.ledare.parameters_pb2 import NoRequirements
from ic.ledare.spec.conditions import Condition
from ic.ledare.spec.spec import Spec, expect_true, spec


class UnfinishedSpec(
    Spec[UnfinishedParameters, NoRequirements],
    no_operating_point="a test block, which no bench biases",
    no_activity="a test block, which no bench drives",
):
    @spec()
    def test_ports(self, condition: Condition) -> None:
        expect_true(self.dut.pins == ("b", "g"), "ports")

    @spec()
    def test_schematic_only(self, condition: Condition) -> None:
        # After layout, the block under test is the extracted netlist,
        # whose source is the schematic (`Block.schematic`): where the
        # parameters ask for it, a shortfall after layout alone, which the
        # target lists for `postlayout` there.
        extracted = self.dut.schematic is not None
        expect_true(not (self.parameters.schematic_only and extracted), "unextracted")
