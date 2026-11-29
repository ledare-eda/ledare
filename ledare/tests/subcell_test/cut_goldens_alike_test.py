# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A block's two golden files hold the same entries, a fixture's of subcells,
`cut`'s, `cut_paired`'s or `cut_nested`'s, or a procedural layout's, as
script_layout_test's `drawn_cut`: its build's, `<block>_layout_golden.txtpb`,
of what its layout actions drew, and that of its drawing in the test's
process, `<block>_drawn_golden.txtpb`, as a sweep draws it, each level's
subcells first, the deepest first, and then the block
(ledare/layout/drawers/diagram_drawer.py and script_drawer.py,
`drawn_by_program`). Each golden test holds its own drawing to its own file,
so with this test the three hold the two drawings alike: a change that moves
one path alone, both files then updated, as `golden_update` updates every
one, fails here."""

from __future__ import annotations

import argparse
import sys
import unittest
from pathlib import Path

from google.protobuf import text_format
from python.runfiles import runfiles

from ledare.layout import golden_pb2

ARGUMENTS = argparse.Namespace()


def _parse(content: str) -> list[golden_pb2.Golden]:
    file = golden_pb2.GoldenFile()
    text_format.Parse(content, file)
    return list(file.entries)


def _file(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None:
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


class AlikeTest(unittest.TestCase):
    def test_the_drawing_in_process_is_the_builds(self) -> None:
        build = _parse(_file(ARGUMENTS.build).read_text())
        drawn = _parse(_file(ARGUMENTS.drawn).read_text())
        self.assertTrue(build, "the build's golden file has no entries")
        self.assertEqual(
            drawn,
            build,
            f"{ARGUMENTS.drawn}, drawn in process, isn't what its build's actions "
            "drew: update neither golden file until the two drawings are alike",
        )


def _main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--build", required=True, help="<block>_layout_golden.txtpb")
    parser.add_argument("--drawn", required=True, help="<block>_drawn_golden.txtpb")
    global ARGUMENTS
    ARGUMENTS, rest = parser.parse_known_args()
    unittest.main(argv=[sys.argv[0], *rest])


if __name__ == "__main__":
    _main()
