# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Verifies `<parent>_<pdk>_signoff_tree` deduplicates a cross-repository child
named both directly and through a hand-written alias in that repository."""

from __future__ import annotations

import os
import subprocess
import sys
import tempfile
import unittest
import xml.etree.ElementTree as ET
from pathlib import Path

from python.runfiles import runfiles

_REPOSITORY = "+other_repository_fixture+ledare_other_repository_fixture"
_JUDGE_RLOC: str = ""
_TREE_ARGS_RLOC: str = ""


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


class SignoffTreeDedupTest(unittest.TestCase):
    def test_cross_repo_aliased_child_judged_once(self) -> None:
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

            tree = ET.parse(xml_path)
            root = tree.getroot()
            self.assertEqual(root.tag, "testsuites")
            self.assertEqual(root.attrib["failures"], "0")
            self.assertEqual(root.attrib["errors"], "0")
            suites = [ts.attrib["name"] for ts in root.findall("testsuite")]
            self.assertEqual(
                suites,
                [
                    f"@@{_REPOSITORY}//cell:finished_cell (gf180mcuD)",
                    "//ledare/tests/variant_test:sized (gf180mcuD)",
                    "//ledare/tests/other_repository_test:alias_parent (gf180mcuD)",
                ],
            )
            # Every target writes into its own isolated subdirectory.
            subdirs = sorted(p.name for p in outputs_dir.iterdir() if p.is_dir())
            self.assertEqual(len(subdirs), 3)


if __name__ == "__main__":
    _JUDGE_RLOC = sys.argv[1]
    _TREE_ARGS_RLOC = sys.argv[2]
    unittest.main(argv=sys.argv[:1])
