# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Leg 3 of the worked exploration, "Ask what the tail did"
(proposals/done/looks.md, step 9): the StrongARM's decisions at ss, 125 degC and
a common mode of 0.8 of the supply, in a pool of the look's own, with the
tail inside the block, which the decisions' type doesn't probe, so that the
look saves it. Its plan's listing shows one session, of a digest that the
block's check doesn't plan; its tables hold the tail's column beside the
fixture's, and the type's figures of the look's own call are the check's of
the same call, to the bit, as are the fixture's vectors that both plots
hold; and a column computed of the tail alone saves it too, in the same
session, row by row its terms' values computed."""

import sys
import unittest

from ledare.spec.look.dumped import Dumps, located

DUMPS = Dumps("", "", "")
PLAN = ""

OWN = '"tail/0/decisions/0"'


class TailTest(unittest.TestCase):
    def listing(self) -> list[str]:
        with open(located(PLAN), encoding="utf-8") as listing:
            return listing.read().splitlines()

    def checked(self) -> str:
        (call,) = [
            c["call"]
            for c in DUMPS.table("calls.arrow").records()
            if c["query"] == '"checked"'
        ]
        return call

    def test_the_plan_shows_one_session_that_the_check_doesnt_plan(self) -> None:
        lines = self.listing()
        # Of the queries' calls, the look's own save the tail, a bare
        # term's and a computed column's alike, and the check's doesn't.
        saving = [
            line
            for line in lines
            if line.startswith("      simulation ") and "the look saves" in line
        ]
        self.assertEqual(len(saving), 2, lines)
        self.assertTrue(
            all(line.endswith("; the look saves DUT/tail") for line in saving), saving
        )
        # One session of both, as they save the same nets.
        sessions = [line for line in lines if line.startswith("  session ")]
        self.assertEqual(len(sessions), 1, lines)
        self.assertTrue(
            sessions[0].endswith(
                f"(ordinary), of calls drop/0/decisions/0, {OWN.strip(chr(34))}: not in the block's check's first round"
            ),
            sessions,
        )

    def test_the_types_figures_are_the_checks_to_the_bit(self) -> None:
        figures = DUMPS.table("figures.arrow").records()
        checked = self.checked()
        of = {
            call: [
                (f["field"], f["kind"], f["value"], f["unit"])
                for f in figures
                if f["call"] == call
            ]
            for call in (OWN, checked)
        }
        self.assertTrue(of[OWN])
        self.assertIn('"cycles[0].decision_time"', [f[0] for f in of[OWN]])
        self.assertEqual(of[OWN], of[checked])

    def test_the_tail_is_a_column_beside_the_fixtures(self) -> None:
        plots = {p["call"]: p for p in DUMPS.table("plots.arrow").records()}
        own = DUMPS.plot(plots[OWN]["file"].strip('"'))
        checked = DUMPS.plot(plots[self.checked()]["file"].strip('"'))
        self.assertEqual(
            list(own), ["time", "v(clk)", "v(outp)", "v(outn)", "v(DUT/tail)"]
        )
        for name in checked:
            self.assertEqual(own[name], checked[name], name)
        # The tail falls when the clock rises to evaluate.
        self.assertGreater(max(own["v(DUT/tail)"]) - min(own["v(DUT/tail)"]), 0.5)

    def test_a_computed_column_of_the_tail_is_its_terms_computed(self) -> None:
        # The column computed of the saved tail, of the same session's plot,
        # row by row what the plain terms' columns give.
        plots = {p["call"]: p for p in DUMPS.table("plots.arrow").records()}
        own = DUMPS.plot(plots[OWN]["file"].strip('"'))
        computed = DUMPS.plot(plots['"drop/0/decisions/0"']["file"].strip('"'))
        self.assertEqual(list(computed), ["time", "drop"])
        self.assertEqual(computed["time"], own["time"])
        self.assertEqual(
            computed["drop"],
            [
                outp - tail
                for outp, tail in zip(own["v(outp)"], own["v(DUT/tail)"], strict=True)
            ],
        )


if __name__ == "__main__":
    # The tables' directory, the two dumps and the plan's script, each a
    # runfiles path: its listing is the text beside the script, of its stem,
    # which the script prints (ledare/look.bzl).
    DUMPS = Dumps(*sys.argv[1:4])
    PLAN = sys.argv[4].removesuffix(".sh") + ".txt"
    del sys.argv[1:]
    unittest.main()
