# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The guide's script, second_period.py, run by the look's
`second_period_python` as `bazel run` runs it (docs/looks.md; proposals/done/looks.md,
step 5): a line for each of the look's calls, with the time that the outputs
part after the clock rises, the type's decision time and the energy drawn."""

import os
import re
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

from python.runfiles import runfiles

# `second_period_python`'s runfiles path, and the script's.
ARGUMENTS: list[str] = []

LINE = re.compile(
    r"decisions/\d+/cycles/0 parted [\d.]+ ps after the clock rose; "
    r"the type's decision time [\d.]+ ps; [\d.]+ fJ drawn over \d+ rows"
)


class SecondPeriodScriptTest(unittest.TestCase):
    def test_the_script_reads_each_call(self) -> None:
        found_runfiles = runfiles.Create()
        assert found_runfiles is not None
        binary, script = (found_runfiles.Rlocation(path) for path in ARGUMENTS)
        assert binary and script
        with tempfile.TemporaryDirectory() as started:
            shutil.copy(script, Path(started) / "second_period.py")
            environment = dict(os.environ, BUILD_WORKING_DIRECTORY=started)
            environment.update(found_runfiles.EnvVars())
            done = subprocess.run(
                [binary, "second_period.py"],
                capture_output=True,
                text=True,
                env=environment,
                check=False,
            )
        self.assertEqual(done.returncode, 0, done.stderr)
        lines = done.stdout.splitlines()
        self.assertEqual(len(lines), 1, done.stdout)
        for line in lines:
            self.assertRegex(line, LINE)


if __name__ == "__main__":
    ARGUMENTS = sys.argv[1:]
    del sys.argv[1:]
    unittest.main()
