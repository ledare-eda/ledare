# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The circuits of :placing and :placing_three, as their scripts' actions
wrote them: each package holds the module of the child, :scripted, and the
top module places it `copies` times in series, from vin to out, each
copy's vss on vss (proposals/done/procedural_schematics.md, "The tests and the
fixture block")."""

from __future__ import annotations

import argparse
import sys
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare.circuit import circuit_pb2

# Each `<pdk>:<copies>:<the circuit's path in the runfiles>`.
_CIRCUITS: list[str] = []


def _package(path: str) -> circuit_pb2.Package:
    files = runfiles.Create()
    located = files.Rlocation(path) if files is not None else None
    assert located is not None, path
    return circuit_pb2.Package.FromString(Path(located).read_bytes())


class PlacingCircuitTest(unittest.TestCase):
    def test_each_copy_is_the_childs_module_on_its_nets(self) -> None:
        self.assertEqual(4, len(_CIRCUITS))
        for circuit in _CIRCUITS:
            pdk, copies, path = circuit.split(":", 2)
            with self.subTest(pdk=pdk, path=path):
                package = _package(path)
                modules = {module.name: module for module in package.modules}
                top = modules[package.top]
                self.assertTrue(package.top.startswith("placing_"), package.top)
                children = [name for name in modules if name != package.top]
                self.assertEqual(1, len(children), children)
                self.assertTrue(children[0].startswith("scripted_"), children)
                nodes = ["vin"] + [f"n{k}" for k in range(1, int(copies))] + ["out"]
                self.assertEqual(
                    [
                        (
                            f"X{k}",
                            children[0],
                            [("out", nodes[k + 1]), ("vin", nodes[k]), ("vss", "vss")],
                        )
                        for k in range(int(copies))
                    ],
                    [
                        (
                            instance.name,
                            instance.module,
                            [(c.port, c.net) for c in instance.connections],
                        )
                        for instance in top.netlist.instances
                    ],
                )
                self.assertEqual([], list(top.netlist.devices))


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--circuit", action="append", default=[])
    known, rest = parser.parse_known_args()
    _CIRCUITS.extend(known.circuit)
    unittest.main(argv=[sys.argv[0], *rest])
