# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The golden test of a block of another module's repository,
`@ledare_other_repository_fixture//cell:cell_layout_golden`, run with
`--update` as `bazel run` runs it, in a workspace that holds a file at its
golden file's path: it refuses, status 2, as that file isn't the block's,
and writes nothing, also where a later `--repository`, empty or another,
would undo the macro's (ledare/layout/golden/block_golden.rs)."""

from __future__ import annotations

import os
import subprocess
import tempfile
import unittest
from pathlib import Path

from python.runfiles import runfiles

# The fixture's repository's canonical name, as the module's
# `use_repo_rule` names it.
_REPOSITORY = "+other_repository_fixture+ledare_other_repository_fixture"


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


class CellGoldenUpdateTest(unittest.TestCase):
    def test_an_update_is_refused_and_writes_nothing(self) -> None:
        program = _runfile(f"{_REPOSITORY}/cell/cell_layout_golden")
        arguments = f"{_REPOSITORY}/cell/cell_layout_golden_arguments.args"
        _runfile(arguments)
        with tempfile.TemporaryDirectory(
            dir=os.environ.get("TEST_TMPDIR")
        ) as workspace:
            own = Path(workspace) / "cell" / "cell_layout_golden.txtpb"
            own.parent.mkdir()
            own.write_text("the root module's own\n")

            def ran_with(*more: str) -> subprocess.CompletedProcess[str]:
                return subprocess.run(
                    [program, "@" + arguments, "--update", *more],
                    env={**os.environ, "BUILD_WORKSPACE_DIRECTORY": workspace},
                    capture_output=True,
                    text=True,
                    check=False,
                )

            # A later `--repository`, empty or another, as `bazel run`'s own
            # arguments after the macro's, can't undo the macro's: refused,
            # and nothing written.
            for more in ("--repository=", "--repository=elsewhere+"):
                refused = ran_with(more)
                self.assertEqual(refused.returncode, 2, refused.stdout + refused.stderr)
                self.assertIn(
                    "block_golden: error: --repository is given twice", refused.stderr
                )
                self.assertEqual(own.read_text(), "the root module's own\n")
            ran = ran_with()
            self.assertEqual(ran.returncode, 2, ran.stdout + ran.stderr)
            self.assertEqual(
                ran.stdout,
                "--update writes cell/cell_layout_golden.txtpb into the workspace "
                f"that bazel run runs in, but @@{_REPOSITORY}//cell:cell_layout_golden "
                f"is of another module, @@{_REPOSITORY}, whose sources aren't there: "
                "update its "
                "golden file in that module's own workspace\n",
            )
            self.assertEqual(own.read_text(), "the root module's own\n")
            self.assertEqual(
                sorted(
                    str(p.relative_to(workspace)) for p in Path(workspace).rglob("*")
                ),
                ["cell", "cell/cell_layout_golden.txtpb"],
            )


if __name__ == "__main__":
    unittest.main()
