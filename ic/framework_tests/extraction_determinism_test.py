"""Repeatability of Ledare's extraction on the StrongARM, whose resistor
topology formerly varied between fresh Magic processes (upstream #538).
This tests the framework using a real block; small fixtures do not reproduce
the same network. Raw files are compared without sorting or renaming them.

Usage: extraction_determinism_test.py <pdk> <magic rlocation>
"""

from __future__ import annotations

import os
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

from python.runfiles import runfiles

from ic.blocks.strongarm import strongarm_parameters
from ic.blocks.strongarm.strongarm_layout import strongarm_layout
from ic.ledare.layout import extraction, gds
from ic.ledare.layout.tech import Tech
from ic.ledare.pdk import pdk as pdk_lib

PDK = ""
MAGIC = ""


class ExtractionDeterminismTest(unittest.TestCase):
    def test_strongarm_files_repeat(self) -> None:
        files = runfiles.Create()
        assert files is not None
        located = files.Rlocation(MAGIC)
        assert located is not None
        magic = Path(located)
        pdk = pdk_lib.load(PDK)
        cell = strongarm_layout(strongarm_parameters.parameters(PDK), pdk)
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
                    extraction.extract_parasitics(magic, pdk, path, workdir)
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
    PDK, MAGIC = sys.argv[1:3]
    unittest.main(argv=[sys.argv[0], *sys.argv[3:]])
