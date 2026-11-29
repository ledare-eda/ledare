# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The circuits of the blocks of drawn schematics' files, as their actions
wrote them (proposals/done/schematic_format.md, step 4): stage.schi's at the
parameters of :stage, of :second_stage, which shares the file, and of the
variant :stage_long, each the stage's transistor and load on the nets that
the drawing gives them, each its own module; bias.schi's at the parameters
of :bias and of :second_bias, which shares the file, each its diode-connected
transistor and the resistor that feeds it; and :chain's, which holds the
module of its child, :stage, placed twice in series."""

from __future__ import annotations

import argparse
import sys
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare.circuit import circuit_pb2

# Each `<block>:<pdk>:<the circuit's path in the runfiles>`.
_STAGES: list[str] = []
# Each `<block>:<pdk>:<the circuit's path in the runfiles>`.
_BIASES: list[str] = []
# Each `<pdk>:<the circuit's path in the runfiles>`.
_CHAINS: list[str] = []


def _package(path: str) -> circuit_pb2.Package:
    files = runfiles.Create()
    located = files.Rlocation(path) if files is not None else None
    assert located is not None, path
    return circuit_pb2.Package.FromString(Path(located).read_bytes())


def _stages() -> dict[tuple[str, str], circuit_pb2.Package]:
    """Each stage's package by its block and PDK."""
    found = {}
    for given in _STAGES:
        block, pdk, path = given.split(":", 2)
        found[block, pdk] = _package(path)
    return found


class CircuitsTest(unittest.TestCase):
    def test_each_stage_is_its_drawing_at_its_parameters(self) -> None:
        stages = _stages()
        self.assertEqual(6, len(stages))
        for (block, pdk), package in stages.items():
            with self.subTest(block=block, pdk=pdk):
                self.assertEqual(1, len(package.modules))
                top = package.modules[0]
                self.assertEqual(package.top, top.name)
                # The module is the file's, whichever block names it.
                self.assertTrue(top.name.startswith("stage_"), top.name)
                self.assertEqual(
                    ["vin", "vout", "vdd", "vss"], [port.name for port in top.ports]
                )
                devices = {device.name: device for device in top.netlist.devices}
                self.assertEqual(["M1", "R1"], sorted(devices))
                mosfet = devices["M1"].mosfet
                self.assertEqual(
                    ("vout", "vin", "vss", "vss"),
                    (mosfet.d, mosfet.g, mosfet.s, mosfet.b),
                )
                resistor = devices["R1"].pdk_resistor
                self.assertEqual(
                    ("vdd", "vout", "vss"), (resistor.a, resistor.b, resistor.body)
                )
        # Each block's parameters make a module of their own on each PDK.
        self.assertEqual(
            6, len({package.top for package in stages.values()}), sorted(stages)
        )

    def test_each_bias_is_its_drawing_at_its_parameters(self) -> None:
        self.assertEqual(4, len(_BIASES))
        for given in _BIASES:
            block, pdk, path = given.split(":", 2)
            with self.subTest(block=block, pdk=pdk):
                package = _package(path)
                self.assertEqual(1, len(package.modules))
                top = package.modules[0]
                self.assertTrue(top.name.startswith("bias_"), top.name)
                self.assertEqual(
                    ["vb", "vdd", "vss"], [port.name for port in top.ports]
                )
                devices = {device.name: device for device in top.netlist.devices}
                self.assertEqual(["M1", "R1"], sorted(devices))
                mosfet = devices["M1"].mosfet
                self.assertEqual(
                    ("vb", "vb", "vss", "vss"),
                    (mosfet.d, mosfet.g, mosfet.s, mosfet.b),
                )
                resistor = devices["R1"].pdk_resistor
                self.assertEqual(
                    ("vdd", "vb", "vss"), (resistor.a, resistor.b, resistor.body)
                )

    def test_the_chain_places_the_stages_module_twice(self) -> None:
        stages = _stages()
        self.assertEqual(2, len(_CHAINS))
        for given in _CHAINS:
            pdk, path = given.split(":", 1)
            with self.subTest(pdk=pdk):
                package = _package(path)
                modules = {module.name: module for module in package.modules}
                top = modules[package.top]
                self.assertTrue(package.top.startswith("chain_"), package.top)
                stage = stages["stage", pdk].top
                self.assertEqual({package.top, stage}, set(modules))
                self.assertEqual(
                    [
                        (
                            "X1",
                            stage,
                            [
                                ("vdd", "vdd"),
                                ("vin", "vin"),
                                ("vout", "mid"),
                                ("vss", "vss"),
                            ],
                        ),
                        (
                            "X2",
                            stage,
                            [
                                ("vdd", "vdd"),
                                ("vin", "mid"),
                                ("vout", "vout"),
                                ("vss", "vss"),
                            ],
                        ),
                    ],
                    [
                        (
                            instance.name,
                            instance.module,
                            sorted((c.port, c.net) for c in instance.connections),
                        )
                        for instance in top.netlist.instances
                    ],
                )
                self.assertEqual([], list(top.netlist.devices))


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--stage", action="append", default=[])
    parser.add_argument("--bias", action="append", default=[])
    parser.add_argument("--chain", action="append", default=[])
    known, rest = parser.parse_known_args()
    _STAGES.extend(known.stage)
    _BIASES.extend(known.bias)
    _CHAINS.extend(known.chain)
    unittest.main(argv=[sys.argv[0], *rest])
