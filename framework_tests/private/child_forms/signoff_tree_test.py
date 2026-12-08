# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Verifies `depth_parent_spliced_gf180mcuD_signoff_tree` runs the layout judge
for laid-out children (`inverter`, `inverter_x3`) and the circuit-only judge
for layoutless targets (`buffer_stages_extracted`, `depth_parent_spliced`),
deduplicating `inverter` and omitting `buffer` and `depth_parent`."""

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


class DepthParentSignoffTreeTest(unittest.TestCase):
    def test_mixed_layout_and_circuit_only_tree(self) -> None:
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

            suites = root.findall("testsuite")
            self.assertEqual(
                [ts.attrib["name"] for ts in suites],
                [
                    "//blocks/inverter:inverter (gf180mcuD)",
                    "//blocks/buffer:inverter_x3 (gf180mcuD)",
                    "//framework_tests/private/child_forms:buffer_stages_extracted (gf180mcuD)",
                    "//framework_tests/private/child_forms:depth_parent_spliced (gf180mcuD)",
                ],
            )
            # Laid-out children judge `drc` (completed); layoutless targets skip `drc`
            # as circuit-only.
            for laid_out in suites[:2]:
                drc = next(
                    tc
                    for tc in laid_out.findall("testcase")
                    if tc.attrib["name"] == "drc"
                )
                self.assertEqual(drc.attrib["result"], "completed")
            for layoutless in suites[2:]:
                drc = next(
                    tc
                    for tc in layoutless.findall("testcase")
                    if tc.attrib["name"] == "drc"
                )
                self.assertEqual(drc.attrib["result"], "skipped")
                skipped = drc.find("skipped")
                self.assertIsNotNone(skipped)
                assert skipped is not None
                self.assertIn("circuit-only", skipped.attrib["message"])

            self.assertIn(
                "PASS //blocks/inverter:inverter (gf180mcuD, layout):", result.stdout
            )
            self.assertIn(
                "PASS //blocks/buffer:inverter_x3 (gf180mcuD, layout):", result.stdout
            )
            self.assertIn(
                "PASS //framework_tests/private/child_forms:buffer_stages_extracted (gf180mcuD, circuit-only):",
                result.stdout,
            )
            self.assertIn(
                "PASS //framework_tests/private/child_forms:depth_parent_spliced (gf180mcuD, circuit-only):",
                result.stdout,
            )
            self.assertNotIn("//blocks/buffer:buffer", result.stdout)
            self.assertNotIn(
                "//framework_tests/private/child_forms:depth_parent ", result.stdout
            )


if __name__ == "__main__":
    _JUDGE_RLOC = sys.argv[1]
    _TREE_ARGS_RLOC = sys.argv[2]
    unittest.main(argv=sys.argv[:1])
