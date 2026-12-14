# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The plans' listings of a look of an unfinished variant's library,
`strongarm_four_tracks_library` (ledare/look.bzl, `block_name`): each plan
builds, after layout of the variant's extraction, and lists each query of
the variant's spec pool or the look's own, and one session of the look's
own. The program names the netlist from `--postlayout` alone, so the
listing can't tell which pools' files it read: tail_four_tracks's
`look_plan_inputs_test`s hold those. Nothing solves."""

import sys
import unittest

from ledare.spec.look.dumped import located

PLANS: dict[str, str] = {}


def _queries(netlist: str) -> list[str]:
    """Each query's line of a plan of `tail.look` on `netlist`."""
    return [
        f"query checked: test decisions, the spec's pool of the {netlist} netlist, 1 call",
        f"query tail: simulates in the look's own pool of the {netlist} netlist, 1 call",
        f"query drop: simulates in the look's own pool of the {netlist} netlist, 1 call",
    ]


class TailFourTracksPlanTest(unittest.TestCase):
    def test_each_query_reads_the_variants_pools(self) -> None:
        for netlist, plan in PLANS.items():
            with self.subTest(netlist=netlist):
                with open(located(plan), encoding="utf-8") as listing:
                    lines = listing.read().splitlines()
                self.assertEqual(
                    [line for line in lines if line.startswith("query ")],
                    _queries(netlist),
                )
                sessions = [
                    line for line in lines if line.startswith("the look's own pool ")
                ]
                self.assertEqual(len(sessions), 1, lines)
                self.assertTrue(
                    sessions[0].startswith(
                        f"the look's own pool of the {netlist} netlist, stage 0: 1 session"
                    ),
                    sessions,
                )


if __name__ == "__main__":
    # Each plan's script, a runfiles path: its listing is the text beside
    # the script, of its stem, which the script prints (ledare/look.bzl).
    PLANS = {
        netlist: script.removesuffix(".sh") + ".txt"
        for netlist, script in zip(
            ["schematic", "extracted"], sys.argv[1:3], strict=True
        )
    }
    del sys.argv[1:]
    unittest.main()
