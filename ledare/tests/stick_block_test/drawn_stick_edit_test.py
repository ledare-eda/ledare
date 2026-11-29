# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The main of a block's `<block>_stick_edit` (ledare/layout/stick/
edit.py), as `drawn_stick_edit` runs it, on a copy of the block's diagram
where a workspace would hold it: an edit that the block's parameters
refuse exits 1 and leaves the file as it was; a run outside `bazel run`,
which has no workspace, exits 2. Its arguments are those that
`ledare_block` gives `drawn_stick_edit`, after the diagram's rlocation. An
edit that a block's variants take is written as `stick_edit` writes it,
which //ledare/layout/stick/frontend:stick_edit_test holds."""

from __future__ import annotations

import contextlib
import io
import os
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

from python.runfiles import runfiles

from ledare.layout.stick import edit

_SOURCE = "ledare/tests/stick_block_test/drawn.stk"

ARGUMENTS: list[str] = []
DIAGRAM = ""


def _diagram() -> str:
    files = runfiles.Create()
    located = files.Rlocation(DIAGRAM) if files is not None else None
    assert located is not None
    return Path(located).read_text()


class EditTest(unittest.TestCase):
    def _edited(self, *words: str) -> tuple[int, str, str]:
        """The exit status, and the diagram's copy's text before and after
        `words`, an edit, made in place."""
        text = _diagram()
        with tempfile.TemporaryDirectory() as workspace:
            copy = Path(workspace, _SOURCE)
            copy.parent.mkdir(parents=True)
            copy.write_text(text)
            with mock.patch.dict(os.environ, {"BUILD_WORKSPACE_DIRECTORY": workspace}):
                code = edit.main([*ARGUMENTS, "--in-place", *words])
            return code, text, copy.read_text()

    def test_a_refused_edit_leaves_the_diagram(self) -> None:
        code, before, after = self._edited("move", "t_g", "--above=t_d")
        self.assertEqual(code, 1)
        self.assertEqual(after, before)

    def test_it_runs_only_under_bazel_run(self) -> None:
        environment = {
            k: v for k, v in os.environ.items() if k != "BUILD_WORKSPACE_DIRECTORY"
        }
        said = io.StringIO()
        with (
            mock.patch.dict(os.environ, environment, clear=True),
            contextlib.redirect_stderr(said),
        ):
            code = edit.main([*ARGUMENTS, "move", "t_g", "--above=t_d"])
        self.assertEqual(code, 2)
        self.assertIn("run it with `bazel run`", said.getvalue())


if __name__ == "__main__":
    DIAGRAM = sys.argv[1]
    ARGUMENTS = sys.argv[2:]
    unittest.main(argv=[sys.argv[0]])
