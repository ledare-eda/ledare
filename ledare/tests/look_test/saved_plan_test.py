# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The plan's listing of a look that saves a net that its type doesn't
probe (proposals/done/looks.md, step 9; "What a look simulates"): the look's
call's transient saves the net beside the delay's probes, and its session,
which the saved net puts apart from the check's, is not in the block's
check's first round, where the check's own call of the same delay is.
Nothing solves."""

import sys
import unittest

from ledare.spec.look.dumped import located

PLAN = ""


class SavedPlanTest(unittest.TestCase):
    def test_the_look_saves_a_net_in_a_session_of_its_own(self) -> None:
        with open(located(PLAN), encoding="utf-8") as listing:
            lines = listing.read().splitlines()
        simulations = [line for line in lines if line.startswith("      simulation ")]
        self.assertEqual(
            simulations,
            [
                # The check's call of the delay, as the spec's pool plans it.
                "      simulation 0: tran to 1e-08 s in steps of 1e-12 s; probes none",
                # The look's: the same transient, saving the net inside the
                # block, which the delay's type doesn't probe.
                "      simulation 0: tran to 1e-08 s in steps of 1e-12 s; probes none; the look saves DUT/mid",
            ],
        )
        sessions = [line for line in lines if line.startswith("  session ")]
        self.assertEqual(len(sessions), 1, lines)
        self.assertTrue(
            sessions[0].endswith(
                "(ordinary), of call mid/0/delay_a/0: not in the block's check's first round"
            ),
            sessions,
        )


if __name__ == "__main__":
    # The plan's script, a runfiles path: its listing is the text beside the
    # script, of its stem, which the script prints (ledare/look.bzl).
    PLAN = sys.argv[1].removesuffix(".sh") + ".txt"
    del sys.argv[1:]
    unittest.main()
