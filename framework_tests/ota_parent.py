"""A parent whose spec is Python's of a child whose spec is data, the OTA:
its children test imports the child's spec as a class, to read its use's
requirements, which its code doesn't carry (decisions/specs.md, "A spec of
data reaches only the actions that read it, ...")."""

from __future__ import annotations

from blocks.ota.ota import ota
from framework_tests.ota_parent_pb2 import OtaParentParameters
from ledare.parameters_pb2 import NoRequirements
from ledare.pdk.pdk import Pdk
from ledare.schematic.schematic import (
    Netlist,
    bias,
    generator,
    ground,
    inp,
    out,
    supply,
)
from ledare.spec.conditions import Condition
from ledare.spec.spec import Spec, expect_true, spec


@generator(
    parameters=OtaParentParameters,
    ports=[
        inp("inp"),
        inp("inn"),
        out("out"),
        bias("ibias"),
        supply("vdd"),
        ground("vss"),
    ],
)
def ota_parent(p: OtaParentParameters, pdk: Pdk, netlist: Netlist) -> None:
    netlist.add(
        "X1",
        ota(p.amp, pdk),
        inp="inp",
        inn="inn",
        out="out",
        ibias="ibias",
        vdd="vdd",
        vss="vss",
    )


class OtaParentSpec(
    Spec[OtaParentParameters, NoRequirements],
    no_operating_point="a test of a parent's children test, which no bench biases",
    no_activity="a test of a parent's children test, which no bench drives",
):
    @spec()
    def test_ports(self, condition: Condition) -> None:
        expect_true(
            sorted(self.dut.pins) == ["ibias", "inn", "inp", "out", "vdd", "vss"],
            "ports",
        )
