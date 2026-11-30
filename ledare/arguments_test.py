# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests of reading files of arguments (arguments.py)."""

from __future__ import annotations

import argparse
import contextlib
import io
import unittest

from ledare import arguments
from ledare.runfiles import own_path

# A file of arguments in the runfiles (arguments_test.args), as a rule of
# ledare.bzl writes one: an argument a line, a reason with `$`, `|`, `'`
# and spaces kept whole.
_FILE = own_path("ledare/arguments_test.args")


def _parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(prog="runner")
    parser.add_argument("command")
    parser.add_argument("--known", action="append", default=[])
    parser.add_argument("--update", action="store_true")
    return parser


class ParseTest(unittest.TestCase):
    def test_reads_a_file_by_its_path_in_the_runfiles(self) -> None:
        args = arguments.parse(_parser(), [f"@{_FILE}", "--update"])
        self.assertEqual("symmetry", args.command)
        self.assertEqual(
            [
                "M1/M2|same drops|a reason with $ and | and ' in it",
                "M3/M4|dummies|none",
            ],
            args.known,
        )
        self.assertTrue(args.update)

    def test_a_bare_at_names_no_file(self) -> None:
        stderr = io.StringIO()
        with (
            contextlib.redirect_stderr(stderr),
            self.assertRaises(SystemExit) as raised,
        ):
            arguments.parse(_parser(), ["@"])
        self.assertEqual(2, raised.exception.code)
        self.assertIn("@ names no file of arguments", stderr.getvalue())

    def test_a_file_not_in_the_runfiles(self) -> None:
        with self.assertRaises(FileNotFoundError):
            arguments.parse(_parser(), ["@_main/ledare/no_such.args"])


class ExpandedTest(unittest.TestCase):
    def test_a_file_in_place_of_its_path(self) -> None:
        # For a main that reads its arguments itself, as the explain
        # check does.
        self.assertEqual(
            [
                "--first",
                "symmetry",
                "--known=M1/M2|same drops|a reason with $ and | and ' in it",
                "--known=M3/M4|dummies|none",
                "--last",
            ],
            arguments.expanded(["--first", f"@{_FILE}", "--last"]),
        )

    def test_a_bare_at_names_no_file(self) -> None:
        with self.assertRaisesRegex(ValueError, "@ names no file of arguments"):
            arguments.expanded(["@"])


if __name__ == "__main__":
    unittest.main()
