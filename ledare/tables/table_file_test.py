# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests of where a table's writer puts its table."""

from __future__ import annotations

import io
import os
import tempfile
import unittest
from contextlib import redirect_stdout
from pathlib import Path
from unittest import mock

from ledare.tables import table_file


class TableFileTest(unittest.TestCase):
    def setUp(self) -> None:
        self.directory = Path(self.enterContext(tempfile.TemporaryDirectory()))

    def test_without_an_output_it_prints(self) -> None:
        with redirect_stdout(io.StringIO()) as printed:
            table_file.write("| A | B |\n", "")
        self.assertEqual(printed.getvalue(), "| A | B |\n")

    def test_a_relative_output_is_from_where_bazel_run_started(self) -> None:
        with mock.patch.dict(
            os.environ, {"BUILD_WORKING_DIRECTORY": str(self.directory)}
        ):
            table_file.write("| A | B |\n", "tables/blocks/table.md")
        self.assertEqual(
            (self.directory / "tables/blocks/table.md").read_text(), "| A | B |\n"
        )

    def test_an_absolute_output_is_itself(self) -> None:
        path = self.directory / "a" / "table.md"
        with mock.patch.dict(os.environ, {"BUILD_WORKING_DIRECTORY": "/elsewhere"}):
            table_file.write("text\n", str(path))
        self.assertEqual(path.read_text(), "text\n")


if __name__ == "__main__":
    unittest.main()
