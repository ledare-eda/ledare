# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""The StrongARM's intentional output-load exceptions."""

from __future__ import annotations

import unittest

from blocks.strongarm.strongarm_pb2 import StrongArmParameters
from ledare import block as block_lib
from ledare.circuit import extraction_testing
from ledare.pdk import testing as pdk_testing
from ledare.signoff.symmetry import symmetry_program

STRONGARM = block_lib.load("//blocks/strongarm:strongarm")
strongarm = STRONGARM.generator


def _params(pdk: str) -> StrongArmParameters:
    return STRONGARM.parameters(pdk, StrongArmParameters)


class ElectricalContractTest(unittest.TestCase):
    def test_only_named_output_loads_are_exempt(self) -> None:
        for name in STRONGARM.processes:
            pdk = pdk_testing.load(name)
            block = strongarm(_params(name), pdk)
            ports = " ".join(port.name for port in block.module.ports)
            for net in ("vdd", "vss", "clk", "inp", "vsub", "new_node"):
                with self.subTest(pdk=name, net=net):
                    spice = f".subckt {block.name} {ports}\nC0 outp {net} 1f\n.ends\n"
                    # The pairs' comparison, by the check's program, as a
                    # sweep runs it.
                    extraction = extraction_testing.extraction(
                        spice, pdk, [port.name for port in block.module.ports]
                    )
                    result = symmetry_program.symmetry_report(
                        pdk, extraction, block.package, spec_class=None
                    )
                    self.assertEqual(
                        len(result.mismatches), 0 if net in ("vdd", "vss") else 1
                    )


if __name__ == "__main__":
    unittest.main()
