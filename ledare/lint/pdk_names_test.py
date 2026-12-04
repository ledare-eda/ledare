# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The PDK names' check, pdk_names.py, which the `pdk_names` aspect runs:
what it reads as naming a PDK, by its name or its family's, where it
takes the names from, and what it says. What the aspect reads is
pdk_names_analysis_test.bzl's."""

from __future__ import annotations

import contextlib
import io
import sys
import tempfile
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare.lint import pdk_names
from ledare.pdk import pdk_pb2

DESCRIPTORS = sys.argv[1:]
del sys.argv[1:]


class NamedTest(unittest.TestCase):
    def test_a_string_names_a_pdk(self) -> None:
        source = '"""On sky130A, a docstring."""\n'
        source += "# A comment of sky130A's.\n"
        source += 'TITLES = {"gf180mcuD": {"SH.3": "Shoulders"}}\n'
        source += "def f(pdk: str) -> bool:\n"
        source += '    """Whether pdk is sky130A."""\n'
        source += '    "a string alone, sky130A"\n'
        source += '    return pdk == "sky130A" or f"{pdk}" == f"x_{pdk}_gf180mcuD"\n'
        self.assertEqual(
            pdk_names.named(source, ("gf180mcuD", "sky130A")),
            [(3, "gf180mcuD"), (7, "gf180mcuD"), (7, "sky130A")],
        )

    def test_a_family_is_named_as_its_pdks_are(self) -> None:
        self.assertEqual(
            pdk_names.named('if family == "gf180mcu":\n    pass\n', ("gf180mcu",)),
            [(1, "gf180mcu")],
        )

    def test_a_pdk_package_reference_is_caught(self) -> None:
        source = 'LABEL = "//pdks/foo:bar"\nPATH = "pdks/foo/bar.binpb"\n'
        self.assertEqual(
            pdk_names.named(source, ("gf180mcuD",), packages=("pdks",)),
            [(1, "//pdks"), (1, "pdks/"), (2, "pdks/")],
        )


class MainTest(unittest.TestCase):
    def setUp(self) -> None:
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.directory = Path(directory.name)
        self.descriptor = self.directory / "toy.binpb"
        self.descriptor.write_bytes(
            pdk_pb2.Pdk(name="toy1A", family="toy1").SerializeToString()
        )

    def _run(self, source: str) -> tuple[int, str, Path]:
        path = self.directory / "module.py"
        path.write_text(source)
        out = self.directory / "module.pdk_names"
        printed = io.StringIO()
        with contextlib.redirect_stderr(printed):
            code = pdk_names.main(
                [f"--descriptor={self.descriptor}", f"--out={out}", str(path)]
            )
        return code, printed.getvalue(), out

    def test_a_pass_writes_its_output(self) -> None:
        code, printed, out = self._run('"""Of toy1A."""\nX = 1  # toy1A\n')
        self.assertEqual((code, printed), (0, ""))
        self.assertTrue(out.exists())

    def test_a_name_or_a_family_fails_naming_the_place(self) -> None:
        code, printed, out = self._run('A = "toy1A"\nB = "a toy1 cell"\n')
        self.assertEqual(code, 1)
        self.assertFalse(out.exists())
        self.assertIn("module.py:1: names toy1A", printed)
        self.assertIn("module.py:2: names toy1", printed)
        self.assertIn("Ledare's Python names no PDK", printed)

    def test_a_descriptor_without_a_family_fails(self) -> None:
        self.descriptor.write_bytes(pdk_pb2.Pdk(name="toy1A").SerializeToString())
        with self.assertRaisesRegex(ValueError, "names no PDK or family"):
            self._run("X = 1\n")


class DescriptorsTest(unittest.TestCase):
    def test_the_names_are_every_pdks_and_familys(self) -> None:
        """//pdks:descriptors, which the aspect reads, gives each PDK with
        its family."""
        files = runfiles.Create()
        if files is None:
            raise AssertionError("runfiles were not supplied")
        paths = [Path(files.Rlocation(name) or name) for name in DESCRIPTORS]
        self.assertEqual(
            pdk_names.names(paths), ["gf180mcu", "gf180mcuD", "sky130", "sky130A"]
        )


if __name__ == "__main__":
    unittest.main()
