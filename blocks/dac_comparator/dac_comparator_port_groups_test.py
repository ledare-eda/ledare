# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Verifies dac_comparator's ordered port-group composition over cdac.

- Builds dac_comparator across multiple bit counts (including 11 bits, so b10
  follows b9) on both gf180mcuD and sky130A.
- Verifies that adding an unrelated input port to the child cdac does not enter
  `positive`/`negative` and instead fails cleanly on the missing-pin check.
- Verifies that changing only the child's port-group membership changes the
  child and parent module content hashes.
"""

from __future__ import annotations

import unittest

from blocks.cdac.cdac_pb2 import CdacParameters
from blocks.dac_comparator.dac_comparator_pb2 import DacComparatorParameters
from blocks.strongarm.strongarm_pb2 import StrongArmParameters
from ledare import block as block_lib
from ledare.pdk import testing as pdk_testing
from ledare.pdk.pdk import Pdk
from ledare.schematic.procedural.script import ScriptError, ScriptGenerator
from ledare.schematic.schematic import (
    Block,
    Generator,
    Netlist,
    ground,
    inp,
    out,
    port_group,
)

DAC_COMPARATOR = block_lib.load("//blocks/dac_comparator:dac_comparator")
STRONGARM = block_lib.load("//blocks/strongarm:strongarm")


def _params(pdk_name: str, bits: int) -> DacComparatorParameters:
    params = DacComparatorParameters()
    params.dac.CopyFrom(
        CdacParameters(
            bits=bits,
            unit_width={"nm": 5000},
            unit_length={"nm": 5000},
            channel_base={"nm": 2965},
            track_pitch={"nm": 615},
        )
    )
    params.comparator.CopyFrom(STRONGARM.parameters(pdk_name, StrongArmParameters))
    return params


def _custom_dac_generator(
    *, extra_input: bool = False, extra_group: bool = False
) -> Generator[CdacParameters]:
    def _build(parameters: CdacParameters, pdk: Pdk) -> Block:
        bits = [str(k) for k in range(parameters.bits)]
        cap = pdk.capacitor_class("mim")
        netlist = Netlist()
        for k, bit in enumerate(bits):
            netlist.add(
                f"C{bit}",
                cap.capacitor(
                    w=parameters.unit_width,
                    l=parameters.unit_length,
                    multiplier=1 << k,
                ),
                a="top",
                b=f"b{bit}",
            )
        netlist.add(
            "CD",
            cap.capacitor(w=parameters.unit_width, l=parameters.unit_length),
            a="top",
            b="bd",
        )
        ports = [
            out("top"),
            port_group("bottom_plates", [inp(f"b{b}") for b in bits] + [inp("bd")]),
        ]
        if extra_input:
            ports.append(inp("en", no_connect=True))
        if extra_group:
            ports.append(port_group("substrate", [ground("vss", no_connect=True)]))
        else:
            ports.append(ground("vss", no_connect=True))
        return netlist.build("cdac", ports)

    return Generator("cdac", CdacParameters, _build, module=__name__)


def _dac_comparator_with(
    dac_generator: Generator[CdacParameters],
) -> ScriptGenerator[DacComparatorParameters]:
    original = DAC_COMPARATOR.generator
    assert isinstance(original, ScriptGenerator)
    return ScriptGenerator(
        original.name,
        DacComparatorParameters,
        module=original.module,
        script=original.script,
        text=original.text,
        children={**original.children, "dac": dac_generator},
        host=original.host,
        finish=original.finish,
    )


class DacComparatorPortGroupsTest(unittest.TestCase):
    def test_bit_counts_and_group_order_on_both_pdks(self) -> None:
        for pdk_name in ("gf180mcuD", "sky130A"):
            pdk = pdk_testing.load(pdk_name)
            for bits in (3, 5, 11):
                with self.subTest(pdk=pdk_name, bits=bits):
                    built = DAC_COMPARATOR.generator(_params(pdk_name, bits), pdk)
                    plates = [f"b{k}" for k in range(bits)] + ["bd"]
                    expected_pos = [f"{b}p" for b in plates]
                    expected_neg = [f"{b}n" for b in plates]
                    self.assertEqual(
                        [g.name for g in built.port_groups], ["positive", "negative"]
                    )
                    self.assertEqual(
                        [p.name for p in built.port_group("positive")], expected_pos
                    )
                    self.assertEqual(
                        [p.name for p in built.port_group("negative")], expected_neg
                    )
                    self.assertEqual(
                        built.connections,
                        (
                            "topp",
                            "topn",
                            *expected_pos,
                            *expected_neg,
                            "clk",
                            "clkb",
                            "outp",
                            "outn",
                            "vdd",
                            "vss",
                        ),
                    )
                    xp = next(
                        i for i in built.module.netlist.instances if i.name == "XP"
                    )
                    xn = next(
                        i for i in built.module.netlist.instances if i.name == "XN"
                    )
                    xp_map = {c.port: c.net for c in xp.connections}
                    xn_map = {c.port: c.net for c in xn.connections}
                    for b in plates:
                        self.assertEqual(xp_map[b], f"{b}p")
                        self.assertEqual(xn_map[b], f"{b}n")

    def test_unrelated_child_input_fails_missing_pin_check_rather_than_entering_group(
        self,
    ) -> None:
        pdk = pdk_testing.load("sky130A")
        wrapped = _dac_comparator_with(_custom_dac_generator(extra_input=True))
        with self.assertRaises(ScriptError) as raised:
            wrapped(_params("sky130A", 3), pdk)
        self.assertIn(
            "the port `en` of the child `dac` is left out: each port of a child is on a net, or `no_connect()`",
            str(raised.exception),
        )

    def test_child_group_only_change_updates_parent_module_hash(self) -> None:
        pdk = pdk_testing.load("sky130A")
        params = _params("sky130A", 3)
        base = _dac_comparator_with(_custom_dac_generator(extra_group=False))(
            params, pdk
        )
        changed = _dac_comparator_with(_custom_dac_generator(extra_group=True))(
            params, pdk
        )
        self.assertEqual(base.connections, changed.connections)
        self.assertNotEqual(base.name, changed.name)


if __name__ == "__main__":
    unittest.main()
