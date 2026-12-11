# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A look's pool of its own of a fixture block (proposals/looks.md, step 8),
read without PyArrow, by the plots' package's dumps: its plan's listing,
which says that each of its sessions is in the block's check's first round,
by its request's digest and set of models, and its tables, each call of the look's own pool,
`<query>/<index>/<measure>/<sample>`, of no test, its figures and its plot,
whose session is one that the listing names. Of a population of 12, the
pool plans the one sample that `seeds` keep, by its place in the
population. A query of the bias point that simulates reads the capture that
its pool's session kept, and each device that it lists."""

import sys
import unittest

from ledare.spec.look.dumped import Dumps, located

DUMPS = Dumps("", "", "")
PLAN = ""


class OwnPoolTest(unittest.TestCase):
    def listing(self) -> list[str]:
        with open(located(PLAN), encoding="utf-8") as listing:
            return listing.read().splitlines()

    def test_the_plan_lists_each_call_and_its_session_which_the_check_plans(
        self,
    ) -> None:
        lines = self.listing()
        self.assertEqual(
            [line for line in lines if line.startswith(("query ", "  call "))],
            [
                "query warm: simulates in the look's own pool of the schematic netlist, 1 call",
                "  call warm/0/current/0",
                "query sits: simulates in the look's own pool of the schematic netlist, 1 call",
                "  call sits/0/current/0",
                # Of the 12 samples, the one that seeds keep alone, by its
                # place in the population.
                "query sample: simulates in the look's own pool of the schematic netlist, 1 call",
                "  call sample/0/currents/2",
            ],
        )
        self.assertTrue(
            any(
                line.startswith(
                    "the look's own pool of the schematic netlist, stage 0: 2 sessions, 2 of them in the block's check's first round too"
                )
                for line in lines
            ),
            lines,
        )
        sessions = sorted(
            line.split(" ", 4)[4] for line in lines if line.startswith("  session ")
        )
        # warm and sits are one simulation, so one session, its calls in
        # the order of the stage's simulations, by their ids.
        self.assertEqual(
            sessions,
            [
                "(mismatch), of call sample/0/currents/2: in the block's check's first round too",
                "(ordinary), of calls sits/0/current/0, warm/0/current/0: in the block's check's first round too",
            ],
        )

    def test_each_call_is_of_the_looks_own_pool_and_of_no_test(self) -> None:
        calls = DUMPS.table("calls.arrow").records()
        self.assertEqual(
            [
                (c["query"], c["call"], c["pool"], c["test"], c["seed"], c["status"])
                for c in calls
            ],
            [
                (
                    '"warm"',
                    '"warm/0/current/0"',
                    '"look"',
                    "null",
                    "null",
                    '"measured"',
                ),
                (
                    '"sits"',
                    '"sits/0/current/0"',
                    '"look"',
                    "null",
                    "null",
                    '"measured"',
                ),
                (
                    '"sample"',
                    '"sample/0/currents/2"',
                    '"look"',
                    "null",
                    "3",
                    '"measured"',
                ),
            ],
        )
        self.assertEqual([c["temperature"] for c in calls], ["40.0", "40.0", "27.0"])
        self.assertEqual({c["netlist"] for c in calls}, {'"schematic"'})

    def test_each_plot_is_of_the_session_that_the_plan_names(self) -> None:
        plots = DUMPS.table("plots.arrow").records()
        self.assertEqual(
            [
                (p["call"], p["role"], p["seed"], p["rows"], p["file"], p["solved"])
                for p in plots
            ],
            [
                ('"warm/0/current/0"', '"op"', "null", "1", '"plots/0.arrow"', "null"),
                # The bias point of a query that simulates, its capture,
                # found by its own pool's bindings.
                (
                    '"sits/0/current/0"',
                    '"capture"',
                    "null",
                    "1",
                    '"plots/1.arrow"',
                    "1",
                ),
                ('"sample/0/currents/2"', '"op"', "3", "1", '"plots/2.arrow"', "null"),
            ],
        )
        listed = "\n".join(self.listing())
        for found, kind in zip(
            plots, ["ordinary", "ordinary", "mismatch"], strict=True
        ):
            self.assertIn(
                f"  session {found['session'].strip(chr(34))} ({kind})", listed
            )
        plot = DUMPS.plot("plots/0.arrow")
        self.assertEqual(list(plot), ["v(a)", "i(VA)"])
        self.assertEqual(plot["v(a)"], [1.0])
        figure = next(
            f
            for f in DUMPS.table("figures.arrow").records()
            if f["call"] == '"warm/0/current/0"'
        )
        self.assertEqual(figure["field"], '"currents[\\"VA\\"]"')
        # The source's current into its positive terminal, which the
        # operating point type gives the other sign of.
        self.assertEqual(plot["i(VA)"], [-float(figure["value"])])
        self.assertEqual(list(DUMPS.plot("plots/2.arrow")), ["i(VA)"])

    def test_the_bias_point_of_a_query_that_simulates(self) -> None:
        # The capture that the pool's session kept, of one row, beside the
        # operating point that the same session solved for warm.
        capture = DUMPS.plot("plots/1.arrow")
        self.assertEqual(list(capture), ["v(a)", "i(VA)"])
        self.assertEqual(capture["v(a)"], [1.0])
        self.assertAlmostEqual(
            capture["i(VA)"][0], DUMPS.plot("plots/0.arrow")["i(VA)"][0], delta=1e-15
        )
        devices = DUMPS.table("devices.arrow").records()
        self.assertEqual(
            [
                (
                    d["query"],
                    d["call"],
                    d["device"],
                    d["card"],
                    d["quantity"],
                    d["unit"],
                )
                for d in devices
            ],
            [
                ('"sits"', '"sits/0/current/0"', '"DUT/R1"', '"DUT.R1"', '"i"', '"A"'),
                ('"sits"', '"sits/0/current/0"', '"DUT/R1"', '"DUT.R1"', '"v"', '"V"'),
                ('"sits"', '"sits/0/current/0"', '"VA"', '"VA"', '"i"', '"A"'),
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
