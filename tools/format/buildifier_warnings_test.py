# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""`//:format`'s Starlark fix leaves a script's `/` as it is, which its
check still warns of, through rules_lint's real fix and check dispatch, the
targets that `//:format` and `//:format.check` run, in a Git repository of
the test's own; and the fix's warnings (BUILD.bazel's `_FIX_WARNINGS`) are
every lint warning of the pinned buildifier's but integer-division, whose
fix writes `a // b` for `a / b`, which divide two ints to a float and to
its floor.

    buildifier_warnings_test --buildifier=<rlocation> --fix-warnings=<a,b,...>
"""

from __future__ import annotations

import argparse
import json
import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

from python.runfiles import runfiles


class _Given:
    """The test's arguments."""

    buildifier: Path
    fix_warnings: list[str]


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


# A script's true division of ints, which the fix is to leave alone.
_SCRIPT = (
    '"""A layout."""\n\ndef half(a):\n    """Half of `a`."""\n    return (a + 1) / 2\n'
)


class StarlarkFormatTest(unittest.TestCase):
    def setUp(self) -> None:
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)
        self.env = {
            key: value
            for key, value in os.environ.items()
            if not key.startswith("GIT_")
        }
        self.env["BUILD_WORKSPACE_DIRECTORY"] = str(self.root)
        self.env["BUILD_WORKING_DIRECTORY"] = str(self.root)
        subprocess.run(
            ["git", "init", "--quiet"], cwd=self.root, env=self.env, check=True
        )

    def _run(self, variable: str, *paths: str) -> subprocess.CompletedProcess[str]:
        """The formatter of `variable`'s runfile, fix or check, on `paths`."""
        return subprocess.run(
            [str(_runfile(os.environ[variable])), *paths],
            cwd=self.root,
            env=self.env,
            check=False,
            capture_output=True,
            text=True,
            timeout=60,
        )

    def test_the_fix_leaves_a_division_and_the_check_warns_of_it(self) -> None:
        script = self.root / "half.stk.star"
        script.write_text(_SCRIPT)
        fixed = self._run("STARLARK_FORMAT_RUNFILE", script.name)
        self.assertEqual(fixed.returncode, 0, fixed.stdout + fixed.stderr)
        self.assertEqual(script.read_text(), _SCRIPT)
        checked = self._run("STARLARK_CHECK_RUNFILE", script.name)
        self.assertNotEqual(checked.returncode, 0, checked.stdout + checked.stderr)
        self.assertIn("integer-division", checked.stdout + checked.stderr)

    def test_the_fix_takes_every_warning_but_integer_division(self) -> None:
        example = subprocess.run(
            [str(_Given.buildifier), "-config=example"],
            capture_output=True,
            text=True,
            check=False,
        )
        every = json.loads(example.stdout)["warningsList"]
        self.assertIn("integer-division", every)
        self.assertEqual(
            _Given.fix_warnings, [w for w in every if w != "integer-division"]
        )


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--buildifier", required=True)
    parser.add_argument("--fix-warnings", required=True)
    args, rest = parser.parse_known_args()
    _Given.buildifier = _runfile(args.buildifier)
    _Given.fix_warnings = args.fix_warnings.split(",")
    unittest.main(argv=[sys.argv[0], *rest])


if __name__ == "__main__":
    main()
