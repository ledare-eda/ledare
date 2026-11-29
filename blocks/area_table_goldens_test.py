# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""The README's Area and power rows name the blocks of the area table's
goldens, in their order, and the areas render from the committed goldens.

The README's rows are authored, the limits, the power and their reasons,
and move with no result; the measured areas are no file of the source
tree, and render on demand (area_table.py)."""

from __future__ import annotations

import argparse
import os
import re
import sys
import tempfile
import unittest
from contextlib import redirect_stderr
from io import StringIO
from pathlib import Path
from unittest import mock

from python.runfiles import runfiles

from blocks import area_table

_ARGUMENTS: list[str] = []
_README: list[str] = []


def _readme_blocks(text: str) -> list[str]:
    """The first column of the rows of the README's "Area and power" table,
    below its header and its delimiter row, whatever the cells' padding."""
    section = text.split("\n## Area and power\n", 1)[1].split("\n## ", 1)[0]
    firsts = [
        line.split("|")[1].strip()
        for line in section.splitlines()
        if line.startswith("|")
    ]
    if (
        len(firsts) < 3
        or firsts[0] != "Block"
        or not re.fullmatch(r":?-+:?", firsts[1])
    ):
        raise ValueError('no "| Block | ..." table in "Area and power"')
    return firsts[2:]


def _golden_blocks(arguments: list[str]) -> list[str]:
    """The blocks of the area table's `--golden`s, in their order."""
    return [
        Path(argument.removeprefix("--golden=")).name.removesuffix(
            "_layout_golden.txtpb"
        )
        for argument in arguments
        if argument.startswith("--golden=")
    ]


class AreaTableGoldensTest(unittest.TestCase):
    def test_readme_rows_name_the_goldens_blocks_in_their_order(self) -> None:
        files = runfiles.Create()
        assert files is not None
        readme = files.Rlocation(_README[0])
        assert readme is not None
        self.assertEqual(
            _readme_blocks(Path(readme).read_text()),
            _golden_blocks(_ARGUMENTS),
            'blocks/README.md\'s "Area and power" rows and _AREA_GOLDENS in '
            "blocks/BUILD.bazel name different blocks, or in another order",
        )

    def test_the_areas_render_from_the_committed_goldens(self) -> None:
        blocks = _golden_blocks(_ARGUMENTS)
        self.assertTrue(blocks)
        with tempfile.TemporaryDirectory() as directory:
            errors = StringIO()
            with (
                mock.patch.dict(os.environ, {"BUILD_WORKING_DIRECTORY": directory}),
                redirect_stderr(errors),
            ):
                status = area_table.main([*_ARGUMENTS, "--output=areas.md"])
            self.assertEqual(status, 0, errors.getvalue())
            text = Path(directory, "areas.md").read_text()
        # The header's row, then a block's each.
        rows = [line for line in text.splitlines() if line.startswith("| ")][1:]
        self.assertEqual([row.split("|")[1].strip() for row in rows], blocks)
        for row in rows:
            self.assertRegex(row, r"\| [-0-9]+ / [-0-9]+ µm² \|$")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--readme", required=True)
    args, rest = parser.parse_known_args()
    _README.append(args.readme)
    # The area table's own arguments, `--target` and the `--golden`s.
    _ARGUMENTS.extend(rest)
    unittest.main(argv=[sys.argv[0]])
