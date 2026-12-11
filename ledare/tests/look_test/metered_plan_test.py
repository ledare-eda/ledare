# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The plan's listing of a look that meters devices' terminals
(proposals/done/looks.md, step 15; "What a look simulates"): the look's call's
transient meters each terminal that its columns read and saves the net that
they read, and its session, which the meters put apart from the check's, is
not in the block's check's first round, where the check's own call of the
same delay is. Nothing solves."""

import sys
import unittest

from ledare.spec.look.dumped import located

PLAN = ""


class MeteredPlanTest(unittest.TestCase):
    def test_the_look_meters_terminals_in_a_session_of_its_own(self) -> None:
        with open(located(PLAN), encoding="utf-8") as listing:
            lines = listing.read().splitlines()
        simulations = [line for line in lines if line.startswith("      simulation ")]
        self.assertEqual(
            simulations,
            [
                # The check's call of the delay, as the spec's pool plans it.
                "      simulation 0: tran to 1e-08 s in steps of 1e-12 s; probes none",
                # The look's: the same transient, metering the terminals
                # that its columns read, sorted, and saving the net.
                "      simulation 0: tran to 1e-08 s in steps of 1e-12 s; probes none; "
                "the look saves DUT/mid; the look meters DUT/MNA.b, DUT/MNA.d, DUT/MNA.g, "
                "DUT/MNA.s, DUT/MNB.s",
            ],
        )
        sessions = [line for line in lines if line.startswith("  session ")]
        self.assertEqual(len(sessions), 1, lines)
        self.assertTrue(
            sessions[0].endswith(
                "(ordinary), of call metered/0/delay_a/0: not in the block's check's first round"
            ),
            sessions,
        )


if __name__ == "__main__":
    # The plan's script, a runfiles path: its listing is the text beside the
    # script, of its stem, which the script prints (ledare/look.bzl).
    PLAN = sys.argv[1].removesuffix(".sh") + ".txt"
    del sys.argv[1:]
    unittest.main()
