"""The StrongARM's intentional output-load exceptions."""

from __future__ import annotations

import unittest

from ic.blocks.strongarm import strongarm_parameters
from ic.blocks.strongarm.strongarm import strongarm
from ic.blocks.strongarm.strongarm_pb2 import StrongArmParameters
from ic.ledare.circuit import external_spice
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.signoff.symmetry import mirror


def _params(pdk: str) -> StrongArmParameters:
    return strongarm_parameters.parameters(pdk)


class ElectricalContractTest(unittest.TestCase):
    def test_only_named_output_loads_are_exempt(self) -> None:
        for name in strongarm_parameters.PROCESSES:
            pdk = pdk_lib.load(name)
            block = strongarm(_params(name), pdk)
            ports = " ".join(port.name for port in block.module.ports)
            for net in ("vdd", "vss", "clk", "inp", "vsub", "new_node"):
                with self.subTest(pdk=name, net=net):
                    spice = f".subckt {block.name} {ports}\nC0 outp {net} 1f\n.ends\n"
                    result = mirror.compare(
                        external_spice.parse(
                            block.name, spice, external_spice.vocabulary(pdk.descriptor)
                        ),
                        block.package,
                    )
                    self.assertEqual(
                        len(result.mismatches), 0 if net in ("vdd", "vss") else 1
                    )


if __name__ == "__main__":
    unittest.main()
