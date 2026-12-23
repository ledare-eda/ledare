# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Exercise the drawn schematics' formatter's CLI in a disposable repo: it
formats .schi files and leaves one that doesn't read as it is, failing
either mode. The discovery that it shares with the textproto formatter is
textproto_format_test's."""

import os
import subprocess
import tempfile
import unittest
from pathlib import Path

from python.runfiles import runfiles

_SOURCE = """schematic(ports=[inp('a'), ground('vss')], parts={'C1': capacitor('mim', l=1000, w=1000, at=(10, 10))}, labels=[label(net('a'), at=term('C1.a')), label(net('vss'), at=term('C1.b'))])
"""

_FORMATTED = """schematic(
    ports = [
        inp("a"),
        ground("vss"),
    ],
    parts = {
        "C1": capacitor("mim", w = 1000, l = 1000, at = (10, 10)),
    },
    labels = [
        label(net("a"), at = term("C1.a")),
        label(net("vss"), at = term("C1.b")),
    ],
)
"""


class SchiFormatTest(unittest.TestCase):
    def setUp(self) -> None:
        self.directory = tempfile.TemporaryDirectory()
        self.addCleanup(self.directory.cleanup)
        self.root = Path(self.directory.name)
        self.env = {
            key: value
            for key, value in os.environ.items()
            if not key.startswith("GIT_")
        }
        self.env["BUILD_WORKSPACE_DIRECTORY"] = str(self.root)
        self.env["BUILD_WORKING_DIRECTORY"] = str(self.root)
        files = runfiles.Create()
        assert files is not None
        formatter = files.Rlocation(os.environ["SCHI_FORMAT_RUNFILE"])
        assert formatter is not None
        self.formatter = formatter
        subprocess.run(
            ["git", "init", "--quiet"],
            cwd=self.root,
            env=self.env,
            check=True,
            capture_output=True,
        )

    def _run(self, mode: str, *paths: str) -> subprocess.CompletedProcess[str]:
        return subprocess.run(
            [self.formatter, mode, *paths],
            cwd=self.root,
            env=self.env,
            check=False,
            capture_output=True,
            text=True,
        )

    def test_check_and_fix(self) -> None:
        file = self.root / "block.schi"
        source = "#Reference schematic\n" + _SOURCE
        file.write_text(source)
        (self.root / "other.stk").write_text(_SOURCE)
        result = self._run("check")
        self.assertEqual(result.returncode, 1, result.stderr)
        self.assertIn("block.schi (formatted)", result.stdout)
        self.assertEqual(file.read_text(), source)

        result = self._run("fix")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(file.read_text(), "# Reference schematic\n\n" + _FORMATTED)
        self.assertEqual((self.root / "other.stk").read_text(), _SOURCE)
        self.assertEqual(self._run("check").returncode, 0)

    def test_a_text_that_does_not_read(self) -> None:
        file = self.root / "broken.schi"
        source = _FORMATTED.replace("schematic(\n", "schematic(  # a comment\n", 1)
        file.write_text(source)
        for mode in ["check", "fix"]:
            result = self._run(mode, str(file))
            self.assertEqual(result.returncode, 1)
            self.assertIn("broken.schi:1:13: a comment", result.stderr)
            self.assertEqual(file.read_text(), source)


if __name__ == "__main__":
    unittest.main()
