# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests that stick_expansions_golden's `--update` records, with
`--written`, the path of every file it writes, and none that it removes,
so that golden_update formats them all."""

from __future__ import annotations

import contextlib
import io
import tempfile
import unittest
from pathlib import Path

from framework_tests.private import stick_expansions_golden_test as expansions

SOURCE = expansions.SOURCE


class UpdateTest(unittest.TestCase):
    def test_records_every_file_it_writes(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            workspace = Path(directory)
            (workspace / SOURCE).mkdir(parents=True)
            (workspace / SOURCE / "gone_sky130A.stkexp").write_text("old\n")
            written = workspace / "written"
            written.write_text("other.txtpb\n")
            new = {"a_sky130A.stkexp": "a\n", "b_gf180mcuD.stkexp": "b\n"}
            with contextlib.redirect_stdout(io.StringIO()):
                expansions.update(
                    workspace, {"gone_sky130A.stkexp": "old\n"}, new, str(written)
                )
            self.assertEqual(
                written.read_text().splitlines(),
                [
                    "other.txtpb",
                    f"{SOURCE}/a_sky130A.stkexp",
                    f"{SOURCE}/b_gf180mcuD.stkexp",
                ],
            )
            for line in written.read_text().splitlines()[1:]:
                self.assertTrue((workspace / line).exists(), line)
            self.assertFalse((workspace / SOURCE / "gone_sky130A.stkexp").exists())

    def test_records_nothing_without_written(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            with contextlib.redirect_stdout(io.StringIO()):
                expansions.update(Path(directory), {}, {"a_sky130A.stkexp": "a\n"}, "")
            self.assertEqual(
                sorted(p.name for p in Path(directory).rglob("*") if p.is_file()),
                ["a_sky130A.stkexp"],
            )


if __name__ == "__main__":
    unittest.main()
