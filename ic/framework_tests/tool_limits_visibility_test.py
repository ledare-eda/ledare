"""That the lowering at a tool's limits (//ic/ledare/layout/routing:
tool_limits, and its source, tool_limits.py, which another library could
otherwise take in its own `srcs`) is beyond the reach of a build: of the
targets that a block's library, the pictures' and the layout's are, Bazel's
visibility lets none depend on either, so that the build refuses such a
dependency when it is analysed; and the stick harness may see both, so that
the query can tell (the BUILD file's `tool_limits_visible`,
`tool_limits_visible_to_the_harness`). The arguments are the two queries'
outputs, by their rlocation paths."""

from __future__ import annotations

import sys
import unittest
from pathlib import Path

from python.runfiles import runfiles

# The queries' outputs, by their rlocation paths (the test's arguments).
GIVEN: list[str] = []


def _labels(rlocation: str) -> list[str]:
    files = runfiles.Create()
    assert files is not None
    found = files.Rlocation(rlocation)
    assert found is not None, rlocation
    return Path(found).read_text().split()


class ToolLimitsVisibilityTest(unittest.TestCase):
    def test_no_block_may_depend_on_the_tool_limits(self) -> None:
        # visible(a block's library, the pictures', the layout's) of the
        # target and of its source: none sees either, where //ic/ledare:users,
        # the target's default, would let each see it, and a source file used
        # in a package's sources is visible everywhere by default.
        self.assertEqual(_labels(GIVEN[0]), [])

    def test_the_stick_harness_may(self) -> None:
        self.assertEqual(
            sorted(_labels(GIVEN[1])),
            [
                "//ic/ledare/layout/routing:tool_limits",
                "//ic/ledare/layout/routing:tool_limits.py",
            ],
        )


if __name__ == "__main__":
    GIVEN.extend(sys.argv[1:3])
    unittest.main(argv=[sys.argv[0], *sys.argv[3:]])
