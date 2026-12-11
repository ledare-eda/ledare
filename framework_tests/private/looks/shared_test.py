# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A look's pool of its own of the StrongARM (proposals/done/looks.md, step 8;
"What a look simulates"): its decisions at a condition that the check's test
plans, and sample 17 of its offset's population of 30, the one sample that
`seeds` keep, which the pool plans alone, by its place in the population.
The plan's listing says that each of their sessions is in the block's check's
first round too, by its request's digest and set of models, and the tables
hold each call of the look's own
pool, `<query>/<index>/<measure>/<sample>`, its figures and its transient, of
those sessions, and of the bias point the capture of the decisions' session,
with the tail, which the type doesn't probe."""

import sys
import unittest

from ledare.spec.look.dumped import Dumps, located

DUMPS = Dumps("", "", "")
PLAN = ""


class SharedTest(unittest.TestCase):
    def listing(self) -> list[str]:
        with open(located(PLAN), encoding="utf-8") as listing:
            return listing.read().splitlines()

    def test_the_plan_plans_one_sample_and_the_check_plans_each_session(self) -> None:
        lines = self.listing()
        self.assertEqual(
            [line for line in lines if line.startswith("  call ")],
            [
                "  call slow/0/decisions/0",
                "  call sits/0/decisions/0",
                "  call sample/0/offsets/16",
            ],
        )
        sessions = sorted(
            line.split(" ", 4)[4] for line in lines if line.startswith("  session ")
        )
        self.assertEqual(
            sessions,
            [
                "(mismatch), of call sample/0/offsets/16: in the block's check's first round too",
                # slow and sits are one simulation, so one session.
                "(ordinary), of calls sits/0/decisions/0, slow/0/decisions/0: in the block's check's first round too",
            ],
        )

    def test_the_tables_hold_each_call_and_transient_of_those_sessions(self) -> None:
        calls = DUMPS.table("calls.arrow").records()
        self.assertEqual(
            [(c["call"], c["pool"], c["test"], c["seed"], c["status"]) for c in calls],
            [
                ('"slow/0/decisions/0"', '"look"', "null", "null", '"measured"'),
                ('"sits/0/decisions/0"', '"look"', "null", "null", '"measured"'),
                ('"sample/0/offsets/16"', '"look"', "null", "17", '"measured"'),
            ],
        )
        self.assertEqual(
            [(c["corner"], c["temperature"], c["common_mode"]) for c in calls],
            [
                ('"ss"', "125.0", "0.8"),
                ('"ss"', "125.0", "0.8"),
                ('"tt"', "27.0", "null"),
            ],
        )
        figures = DUMPS.table("figures.arrow").records()
        self.assertIn(
            ('"slow/0/decisions/0"', '"cycles[0].decided"'),
            [(f["call"], f["field"]) for f in figures],
        )
        self.assertIn(
            ('"sample/0/offsets/16"', '"offset"'),
            [(f["call"], f["field"]) for f in figures],
        )
        plots = [
            p for p in DUMPS.table("plots.arrow").records() if p["query"] != '"sits"'
        ]
        self.assertEqual({p["role"] for p in plots}, {'"tran"'})
        listed = self.listing()
        for found in plots:
            session = found["session"].strip('"')
            self.assertTrue(
                any(line.startswith(f"  session {session} ") for line in listed),
                (session, listed),
            )
            plot = DUMPS.plot(found["file"].strip('"'))
            self.assertEqual(list(plot), ["time", "v(clk)", "v(outp)", "v(outn)"])
            self.assertEqual(len(plot["v(clk)"]), int(found["rows"]))

    def test_the_bias_point_reads_a_net_that_the_type_doesnt_probe(self) -> None:
        # The capture of the transient's session, which holds the tail inside
        # the block, which the decisions' type doesn't probe: precharged,
        # the clock low at its DC value, so the tail is off.
        (sits,) = [
            p for p in DUMPS.table("plots.arrow").records() if p["query"] == '"sits"'
        ]
        self.assertEqual(
            (sits["role"], sits["rows"], sits["solved"]), ('"capture"', "1", "1")
        )
        capture = DUMPS.plot(sits["file"].strip('"'))
        self.assertEqual(list(capture), ["v(DUT/tail)", "v(outp)"])
        self.assertGreater(capture["v(DUT/tail)"][0], 1.0)
        devices = DUMPS.table("devices.arrow").records()
        self.assertIn(
            '"DUT/M0"', {d["device"] for d in devices if d["query"] == '"sits"'}
        )


if __name__ == "__main__":
    # The tables' directory, the two dumps, and the plan's script, each a
    # runfiles path: its listing is the text beside the script, of its stem,
    # which the script prints (ledare/look.bzl).
    DUMPS = Dumps(*sys.argv[1:4])
    PLAN = sys.argv[4].removesuffix(".sh") + ".txt"
    del sys.argv[1:]
    unittest.main()
