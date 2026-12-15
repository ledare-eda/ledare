# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The guide's budget script, budget.py, run by the look's `budget_python` as
`bazel run` runs it (docs/looks.md; proposals/done/mismatch_budget.md, step
3): the offset's full spread, each group's spread, mean shift and shares, and
the residual, at the offset's one condition."""

import os
import re
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

from python.runfiles import runfiles

# `budget_python`'s runfiles path, and the script's.
ARGUMENTS: list[str] = []

SHARE = r"(-?[\d.]+%|undefined)"
LINES = [
    r"condition 0: \d+ paired samples of 30",
    r"  full spread 3 sigma [\d.]+ mV",
    r"  group +sigma +mean shift +isolated share +projection share",
    *(
        rf"  {group} +[\d.]+ mV +-?[\d.]+ mV +{SHARE} +{SHARE}"
        for group in ["input_pair", "latch", "rest"]
    ),
    r"  residual max [\d.]+ mV, rms [\d.]+ mV; sqrt of the groups' summed variances"
    r" [\d.]+ mV against sigma\(dy_full\) [\d.]+ mV",
]


class BudgetScriptTest(unittest.TestCase):
    def test_the_script_reads_the_budget(self) -> None:
        found_runfiles = runfiles.Create()
        assert found_runfiles is not None
        binary, script = (found_runfiles.Rlocation(path) for path in ARGUMENTS)
        assert binary and script
        with tempfile.TemporaryDirectory() as started:
            shutil.copy(script, Path(started) / "budget.py")
            environment = dict(os.environ, BUILD_WORKING_DIRECTORY=started)
            environment.update(found_runfiles.EnvVars())
            done = subprocess.run(
                [binary, "budget.py"],
                capture_output=True,
                text=True,
                env=environment,
                check=False,
            )
        self.assertEqual(done.returncode, 0, done.stderr)
        lines = done.stdout.splitlines()
        self.assertEqual(len(lines), len(LINES), done.stdout)
        for line, pattern in zip(lines, LINES, strict=True):
            self.assertRegex(line, f"^{pattern}$")


if __name__ == "__main__":
    ARGUMENTS = sys.argv[1:]
    del sys.argv[1:]
    unittest.main()
