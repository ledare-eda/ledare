"""The StrongARM's intentional output-load exceptions, on either crossing style."""

from __future__ import annotations

import unittest
from pathlib import Path

from google.protobuf import text_format
from python.runfiles import runfiles

from ic.blocks.strongarm.strongarm import strongarm
from ic.blocks.strongarm.strongarm_pb2 import StrongArmParameters
from ic.ledare import parameters
from ic.ledare.layout import mirror
from ic.ledare.pdk import pdk as pdk_lib


def _params(pdk: str) -> StrongArmParameters:
    path = f"_main/ic/blocks/strongarm/parameters/{pdk}.textproto"
    files = runfiles.Create()
    located = files.Rlocation(path) if files is not None else None
    if located is None:
        raise FileNotFoundError(path)
    return parameters.parse(Path(located).read_text(), StrongArmParameters, path)


class ElectricalContractTest(unittest.TestCase):
    def test_contract_does_not_depend_on_crossing_style(self) -> None:
        for name in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=name):
                pdk = pdk_lib.load(name)
                params = _params(name)
                text_format.Merge("outputs_crossing: FOUR_TRACKS", params)
                four = strongarm(params, pdk)
                text_format.Merge("outputs_crossing: TWO_TRACKS", params)
                two = strongarm(params, pdk)
                self.assertEqual(four.package, two.package)

    def test_only_named_output_loads_are_exempt(self) -> None:
        for name in ("gf180mcuD", "sky130A"):
            block = strongarm(_params(name), pdk_lib.load(name))
            ports = " ".join(port.name for port in block.module.ports)
            for net in ("vdd", "vss", "clk", "inp", "0", "new_node"):
                with self.subTest(pdk=name, net=net):
                    spice = f".subckt {block.name} {ports}\nC0 outp {net} 1f\n.ends\n"
                    result = mirror.compare(spice, block.package)
                    self.assertEqual(
                        len(result.mismatches), 0 if net in ("vdd", "vss") else 1
                    )


if __name__ == "__main__":
    unittest.main()
