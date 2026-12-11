# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The guide's examples are this package's files (docs/looks.md;
proposals/done/looks.md, step 5): each fenced block that a comment
`<!-- example: <file> -->` marks is the file's text after its SPDX header,
and each file is marked once, so that what `<name>_check` holds to the
checker is what the guide shows."""

import re
import sys
import unittest
from pathlib import Path

from python.runfiles import runfiles

# The guide's runfiles path, then each example's.
ARGUMENTS: list[str] = []

MARKED = re.compile(
    r"<!-- example: (?P<file>[\w.]+) -->\n+```\w*\n(?P<text>.*?)```\n", re.DOTALL
)


def located(path: str) -> Path:
    """The file of the runfiles path `path`."""
    found_runfiles = runfiles.Create()
    assert found_runfiles is not None
    found = found_runfiles.Rlocation(path)
    assert found, path
    return Path(found)


def without_header(text: str) -> str:
    """`text` without its leading SPDX comment and the blank line after it."""
    lines = text.splitlines(keepends=True)
    while lines and lines[0].startswith("# SPDX-"):
        lines.pop(0)
    if lines and not lines[0].strip():
        lines.pop(0)
    return "".join(lines)


class GuideTest(unittest.TestCase):
    def test_each_marked_block_is_its_file(self) -> None:
        guide = located(ARGUMENTS[0]).read_text(encoding="utf-8")
        examples = {located(path).name: located(path) for path in ARGUMENTS[1:]}
        marked = [(found["file"], found["text"]) for found in MARKED.finditer(guide)]
        self.assertEqual(
            sorted(name for name, _ in marked),
            sorted(examples),
            "each example is marked once in the guide",
        )
        for name, text in marked:
            with self.subTest(example=name):
                self.assertEqual(
                    text, without_header(examples[name].read_text(encoding="utf-8"))
                )


if __name__ == "__main__":
    ARGUMENTS = sys.argv[1:]
    del sys.argv[1:]
    unittest.main()
