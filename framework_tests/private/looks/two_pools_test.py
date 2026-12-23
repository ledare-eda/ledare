# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A look's wiring ablation takes the wiring of the block that its own pool
simulates, also where the look reads the spec's pool, whose block differs."""

import sys
import unittest

from ledare.spec.look.dumped import located

PLAN = ""


class TwoPoolsTest(unittest.TestCase):
    def test_the_cases_are_of_the_looks_own_pools_wiring(self) -> None:
        with open(located(PLAN), encoding="utf-8") as listed:
            lines = listed.read().splitlines()
        start = lines.index(
            next(line for line in lines if line.startswith("  the wiring of offset in"))
        )
        end = lines.index("  call offset/0/offset/0")
        names = [
            line.split(", ")[0].split(None, 1)[1] for line in lines[start + 1 : end]
        ]
        # The spec's pool's block has resistance on cm, and none on cmfb.
        self.assertEqual(
            names,
            ["all wiring", "no wiring", "C", "R", "C vdd|vss", "C rest", "R cmfb"],
        )
        # The last call is planned as the case that the listing gives it.
        at = lines.index(f"  call offset/0/offset/{len(names) - 1}")
        self.assertTrue(lines[at + 2].endswith(", without R cmfb"), lines[at + 2])
        self.assertTrue(lines[at + 4].startswith("    stage 0: "), lines[at + 4])


if __name__ == "__main__":
    # The listing is the text beside the plan's script, of its stem
    # (ledare/look.bzl).
    PLAN = sys.argv[1].removesuffix(".sh") + ".txt"
    del sys.argv[1:]
    unittest.main()
