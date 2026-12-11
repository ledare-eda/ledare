# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The calls that the buffer's look of its static levels' test chooses
(proposals/done/looks.md, step 4), in its tables and in its plan's listing alike:
its `where`, `corners("ss") + temperatures(125)`, chooses by each branch's
own axes, so each call at ss, at each temperature and supply that the test
runs, and each at 125 degC, at each corner and supply, 12 of the test's 20,
each by its place in the test's full list."""

import sys
import unittest

from ledare.spec.look.dumped import Dumps, located

DUMPS = Dumps("", "", "")
PLAN = ""

# The test's conditions are corners() * temperatures(-40, 125) *
# supplies(0.9, 1.1), the corners slowest: tt, ff, ss, fs and sf, 4 places
# each; ss is 8 to 11, and 125 degC each corner's last two.
CHOSEN = [
    f"static_levels/{index}/curve/0"
    for index in (2, 3, 6, 7, 8, 9, 10, 11, 14, 15, 18, 19)
]


class BufferLevelsLookCallsTest(unittest.TestCase):
    def test_the_tables_hold_each_call_that_each_branch_chooses(self) -> None:
        calls = DUMPS.table("calls.arrow").records()
        self.assertEqual([call["call"].strip('"') for call in calls], CHOSEN)
        for call in calls:
            self.assertTrue(
                call["corner"] == '"ss"' or call["temperature"] == "125.0",
                call,
            )

    def test_the_plan_lists_the_same_calls(self) -> None:
        with open(located(PLAN), encoding="utf-8") as listing:
            listed = [line.split()[1] for line in listing if line.startswith("  call ")]
        self.assertEqual(listed, CHOSEN)


if __name__ == "__main__":
    # The tables' directory, the two dumps, and the plan's script, each a
    # runfiles path: its listing is the text beside the script, of its stem,
    # which the script prints (ledare/look.bzl).
    DUMPS = Dumps(*sys.argv[1:4])
    PLAN = sys.argv[4].removesuffix(".sh") + ".txt"
    del sys.argv[1:]
    unittest.main()
