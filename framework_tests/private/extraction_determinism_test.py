# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Repeatability of Ledare's extraction on the StrongARM, whose resistor
topology formerly varied between fresh Magic processes (upstream #538).
This tests the framework using a real block, drawn from its stick diagram
in the test's process as a tool draws it; small fixtures do not reproduce
the same network. Raw files are compared without sorting or renaming them.

Usage: extraction_determinism_test.py <pdk> <magic rlocation>
    <diagram rlocation> <descriptors rlocation> <stick_declarations rlocation>
    <stick_expand rlocation> <pdk descriptors rlocation> <draw rlocation>
"""

from __future__ import annotations

import os
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

from python.runfiles import runfiles

from blocks.strongarm.strongarm_pb2 import StrongArmParameters
from ledare import block as block_lib
from ledare.layout import extraction_check, gds
from ledare.layout.drawers import diagram_drawer
from ledare.layout.stick import diagram
from ledare.layout.tech import Tech
from ledare.pdk import testing as pdk_testing

STRONGARM = block_lib.load("//blocks/strongarm:strongarm")
strongarm = STRONGARM.generator

PDK = ""
MAGIC = ""
# The diagram's files, by rlocation: the diagram, its block's descriptors,
# Stick's programs and the PDKs' descriptors, and the drawing program.
STICK: list[str] = []


class ExtractionDeterminismTest(unittest.TestCase):
    def test_strongarm_files_repeat(self) -> None:
        files = runfiles.Create()
        assert files is not None
        located = files.Rlocation(MAGIC)
        assert located is not None
        magic = Path(located)

        def file(rlocation: str) -> Path:
            found = files.Rlocation(rlocation)
            assert found is not None, rlocation
            return Path(found)

        stick, descriptors, declarations, expand, pdk_descriptors, draw = map(
            file, STICK
        )
        drawn = diagram_drawer.DiagramLayout(
            strongarm,
            diagram.Diagram(
                stick,
                descriptors,
                tuple(STRONGARM.processes),
                "//blocks/strongarm:strongarm",
            ),
            diagram.Programs(declarations, expand, pdk_descriptors, draw),
        )
        pdk = pdk_testing.load(PDK)
        cell = drawn.draw(STRONGARM.parameters(PDK, StrongArmParameters), pdk).cell
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            path = root / "strongarm.gds"
            gds.write(cell, Tech(pdk), path)
            expected: dict[str, bytes] | None = None
            # Eight processes exercise address variation; the native graph
            # test explicitly reaches degree ten and competing triangles.
            for index in range(8):
                workdir = root / f"run{index}"
                zone = ("UTC0", "JST-9", "EST5")[index % 3]
                with mock.patch.dict(os.environ, {"TZ": zone}):
                    extraction_check.extract_parasitics(magic, pdk, path, workdir)
                actual = {
                    str(output.relative_to(workdir)): output.read_bytes()
                    for output in workdir.rglob("*")
                    if output.is_file()
                    and output.name not in ("magic.log", "script.tcl")
                }
                self.assertIn("extracted.spice", actual)
                self.assertTrue(any(name.endswith(".res.ext") for name in actual))
                if expected is None:
                    expected = actual
                else:
                    self.assertEqual(actual.keys(), expected.keys())
                    for name, content in actual.items():
                        self.assertEqual(content, expected[name], (index, name))


if __name__ == "__main__":
    PDK, MAGIC, *STICK = sys.argv[1:9]
    unittest.main(argv=[sys.argv[0], *sys.argv[9:]])
