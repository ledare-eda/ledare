# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Verifies a cross-package variant replacing one of its block's two children
judges the replacement, the unchanged child, and itself in `_signoff_tree`,
and neither its base block nor the replaced child."""

from __future__ import annotations

import os
import subprocess
import sys
import tempfile
import unittest
import xml.etree.ElementTree as ET
from pathlib import Path

from python.runfiles import runfiles

_JUDGE_RLOC: str = ""
_TREE_ARGS_RLOC: str = ""


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


class ChainReplacedSignoffTreeTest(unittest.TestCase):
    def test_variant_tree_omits_base_and_replaced_child(self) -> None:
        judge = _runfile(_JUDGE_RLOC)
        _runfile(_TREE_ARGS_RLOC)
        with tempfile.TemporaryDirectory(dir=os.environ.get("TEST_TMPDIR")) as workdir:
            xml_path = Path(workdir) / "tree.xml"
            outputs_dir = Path(workdir) / "outputs"
            outputs_dir.mkdir()
            result = subprocess.run(
                [str(judge), "@" + _TREE_ARGS_RLOC],
                env={
                    **os.environ,
                    "XML_OUTPUT_FILE": str(xml_path),
                    "TEST_UNDECLARED_OUTPUTS_DIR": str(outputs_dir),
                    "TESTBRIDGE_TEST_ONLY": "",
                },
                capture_output=True,
                text=True,
                check=False,
            )
            self.assertEqual(
                result.returncode,
                0,
                f"stdout:\n{result.stdout}\nstderr:\n{result.stderr}",
            )
            root = ET.parse(xml_path).getroot()
            self.assertEqual(root.attrib["failures"], "0")
            self.assertEqual(root.attrib["errors"], "0")
            suites = [ts.attrib["name"] for ts in root.findall("testsuite")]
            self.assertEqual(
                suites,
                [
                    "//ledare/tests/variant_test/elsewhere:stage_alt (gf180mcuD)",
                    "//ledare/tests/chain_fixture:stage (gf180mcuD)",
                    "//ledare/tests/variant_test/elsewhere:chain_replaced (gf180mcuD)",
                ],
            )
            self.assertNotIn("stage_x2", result.stdout)
            self.assertNotIn("//ledare/tests/chain_fixture:chain", result.stdout)


if __name__ == "__main__":
    _JUDGE_RLOC = sys.argv[1]
    _TREE_ARGS_RLOC = sys.argv[2]
    unittest.main(argv=sys.argv[:1])
