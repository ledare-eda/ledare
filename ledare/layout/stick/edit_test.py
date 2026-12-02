# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The stick edit of a block of another module's repository (edit.py):
refused, exit 2, before it reads its runfiles or the workspace, as the
diagram that `--source` names in the workspace that `bazel run` runs in
isn't that module's."""

from __future__ import annotations

import contextlib
import io
import os
import tempfile
import unittest
from pathlib import Path
from unittest import mock

from ledare.layout.stick import edit


class OtherRepositoryTest(unittest.TestCase):
    def test_a_block_of_another_module_is_refused_before_anything_is_read(
        self,
    ) -> None:
        with tempfile.TemporaryDirectory(
            dir=os.environ.get("TEST_TMPDIR")
        ) as workspace:
            # A file of the root module's at the block's path, which an edit
            # would read and write in its place.
            other = Path(workspace) / "cell" / "cell.stk"
            other.parent.mkdir()
            other.write_text("the root module's own\n")
            with (
                mock.patch.dict(os.environ, {"BUILD_WORKSPACE_DIRECTORY": workspace}),
                mock.patch.object(edit, "_runfile", side_effect=AssertionError("read")),
                contextlib.redirect_stderr(io.StringIO()) as printed,
            ):
                status = edit.main(
                    [
                        "--source=cell/cell.stk",
                        "--repository=other+",
                        "--stick-edit=_main/stick_edit",
                        "--descriptors=_main/descriptors.binpb",
                        "--message=ledare.NoParameters",
                        "--pdks=gf180mcuD",
                        "--pdk-descriptors=_main/pdk_descriptors.binpb",
                        "--in-place",
                        "move",
                        "t_d",
                        "--above=t_g",
                    ]
                )
            self.assertEqual(status, 2)
            self.assertEqual(
                printed.getvalue(),
                "stick_edit edits cell/cell.stk in the workspace that `bazel run` runs "
                "in, but this block is of another module, @@other+, whose sources "
                "aren't there: edit its diagram in that module's own workspace\n",
            )
            self.assertEqual(other.read_text(), "the root module's own\n")

    def test_a_later_repository_cant_undo_the_macros(self) -> None:
        # The macro gives `--repository` before the edit's own words: one
        # among them, empty or another, is refused, rather than override
        # it and edit the workspace's file at the block's path.
        given = [
            "--source=cell/cell.stk",
            "--stick-edit=_main/stick_edit",
            "--descriptors=_main/descriptors.binpb",
            "--message=ledare.NoParameters",
            "--pdks=gf180mcuD",
            "--pdk-descriptors=_main/pdk_descriptors.binpb",
        ]
        for macro, more, words in [
            ([], ["--repository="], "--repository is empty"),
            (["--repository=other+"], ["--repository="], "--repository is given twice"),
            (
                ["--repository=other+"],
                ["--repository=elsewhere+"],
                "--repository is given twice",
            ),
        ]:
            with (
                tempfile.TemporaryDirectory(
                    dir=os.environ.get("TEST_TMPDIR")
                ) as workspace,
                mock.patch.dict(os.environ, {"BUILD_WORKSPACE_DIRECTORY": workspace}),
                mock.patch.object(edit, "_runfile", side_effect=AssertionError("read")),
                contextlib.redirect_stderr(io.StringIO()) as printed,
                self.assertRaises(SystemExit) as stopped,
            ):
                edit.main(
                    [*given, *macro, "--in-place", "move", "t_d", "--above=t_g", *more]
                )
            self.assertEqual(stopped.exception.code, 2, more)
            self.assertIn(f"error: {words}", printed.getvalue(), more)


if __name__ == "__main__":
    unittest.main()
