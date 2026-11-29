# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The circuits of :scripted and :scripted_long, as their script's actions
wrote them: each package holds its top module alone, of the script's ports
in their order, vin an input, out an output and vss the ground, and a chain
of `units` resistors of the script's class, R0 to R<units - 1>, in series
from vin to out, each body on vss, which the block's spec doesn't hold
(proposals/done/procedural_schematics.md, "The tests and the fixture
block")."""

from __future__ import annotations

import argparse
import sys
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare.circuit import circuit_pb2

# Each `<pdk>:<units>:<the circuit's path in the runfiles>`.
_CIRCUITS: list[str] = []


def _package(path: str) -> circuit_pb2.Package:
    files = runfiles.Create()
    located = files.Rlocation(path) if files is not None else None
    assert located is not None, path
    return circuit_pb2.Package.FromString(Path(located).read_bytes())


class ScriptedCircuitTest(unittest.TestCase):
    def test_a_resistor_a_unit_in_series(self) -> None:
        self.assertEqual(4, len(_CIRCUITS))
        for circuit in _CIRCUITS:
            pdk, units, path = circuit.split(":", 2)
            with self.subTest(pdk=pdk, path=path):
                package = _package(path)
                (top,) = package.modules
                self.assertEqual(package.top, top.name)
                self.assertTrue(top.name.startswith("scripted_"), top.name)
                port = circuit_pb2.Port
                self.assertEqual(
                    [
                        ("vin", port.INPUT, port.SIGNAL),
                        ("out", port.OUTPUT, port.SIGNAL),
                        ("vss", port.INOUT, port.GROUND),
                    ],
                    [(found.name, found.direction, found.role) for found in top.ports],
                )
                nodes = ["vin"] + [f"n{k}" for k in range(1, int(units))] + ["out"]
                self.assertEqual(
                    [
                        (f"R{k}", "poly_high", nodes[k], nodes[k + 1], "vss")
                        for k in range(int(units))
                    ],
                    [
                        (
                            device.name,
                            device.pdk_resistor.device_class,
                            device.pdk_resistor.a,
                            device.pdk_resistor.b,
                            device.pdk_resistor.body,
                        )
                        for device in top.netlist.devices
                    ],
                )
                self.assertEqual([], list(top.netlist.instances))


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--circuit", action="append", default=[])
    known, rest = parser.parse_known_args()
    _CIRCUITS.extend(known.circuit)
    unittest.main(argv=[sys.argv[0], *rest])
