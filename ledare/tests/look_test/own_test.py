# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A look's pool of its own of a fixture block (proposals/done/looks.md, step 8),
read without PyArrow, by the plots' package's dumps: its plan's listing,
which says that each of its sessions is in the block's check's first round,
by its request's digest and set of models, and its tables, each call of the look's own pool,
`<query>/<index>/<measure>/<sample>`, of no test, its figures and its plot,
whose session is one that the listing names, and a computed column of it
(step 13), a table of each supply where a column reads the supply of one
session that two supplies share. Of a population of 12, the
pool plans the one sample that `seeds` keep, by its place in the
population. A query of the bias point that simulates reads the capture that
its pool's session kept, and each device that it lists. A query's `named`
keeps the plots, or the captures, of the simulations that their type named
so (step 10), and each call's row whatever it keeps of its plots."""

import sys
import unittest

from ledare.spec.look.dumped import Dumps, located

DUMPS = Dumps("", "", "")
PLAN = ""

# The queries at two supplies, which a computed column reads (step 13).
SUPPLIES = ('"supplies"', '"supplies_sits"')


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
                "query named: simulates in the look's own pool of the schematic netlist, 2 calls",
                "  call named/0/current/0",
                "  call named/0/named_current/0",
                "query named_sits: simulates in the look's own pool of the schematic netlist, 2 calls",
                "  call named_sits/0/current/0",
                "  call named_sits/0/named_current/0",
                "query supplies: simulates in the look's own pool of the schematic netlist, 2 calls",
                "  call supplies/0/current/0",
                "  call supplies/1/current/0",
                "query supplies_sits: simulates in the look's own pool of the schematic netlist, 2 calls",
                "  call supplies_sits/0/current/0",
                "  call supplies_sits/1/current/0",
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
        # warm, sits, the named queries' calls and those at two supplies,
        # which the fixture's deck doesn't read, are one simulation, so one
        # session, its calls in the order of the stage's simulations, by
        # their ids: a type's name is in no request.
        self.assertEqual(
            sessions,
            [
                "(mismatch), of call sample/0/currents/2: in the block's check's first round too",
                "(ordinary), of calls named/0/current/0, named/0/named_current/0, "
                "named_sits/0/current/0, named_sits/0/named_current/0, "
                "sits/0/current/0, supplies/0/current/0, supplies/1/current/0, "
                "supplies_sits/0/current/0, supplies_sits/1/current/0, "
                "warm/0/current/0: in the block's check's first round too",
            ],
        )
        # The listing names the simulation that its type named.
        self.assertIn(
            '      simulation 0 named "biased": op; probes none',
            lines[lines.index("  call named/0/named_current/0") :],
        )

    def test_each_call_is_of_the_looks_own_pool_and_of_no_test(self) -> None:
        calls = [
            c
            for c in DUMPS.table("calls.arrow").records()
            if c["query"] not in SUPPLIES
        ]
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
                # Each call of a query of names keeps its row, whatever the
                # names keep of its plots.
                (
                    '"named"',
                    '"named/0/current/0"',
                    '"look"',
                    "null",
                    "null",
                    '"measured"',
                ),
                (
                    '"named"',
                    '"named/0/named_current/0"',
                    '"look"',
                    "null",
                    "null",
                    '"measured"',
                ),
                (
                    '"named_sits"',
                    '"named_sits/0/current/0"',
                    '"look"',
                    "null",
                    "null",
                    '"measured"',
                ),
                (
                    '"named_sits"',
                    '"named_sits/0/named_current/0"',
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
        self.assertEqual([c["temperature"] for c in calls], ["40.0"] * 6 + ["27.0"])
        self.assertEqual({c["netlist"] for c in calls}, {'"schematic"'})

    def test_each_plot_is_of_the_session_that_the_plan_names(self) -> None:
        plots = [
            p
            for p in DUMPS.table("plots.arrow").records()
            if p["query"] not in SUPPLIES
        ]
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
                # Of the named queries, the simulation that its type named
                # biased alone, of named_current's call: current's call has
                # no plot and no capture.
                (
                    '"named/0/named_current/0"',
                    '"op"',
                    "null",
                    "1",
                    '"plots/2.arrow"',
                    "null",
                ),
                (
                    '"named_sits/0/named_current/0"',
                    '"capture"',
                    "null",
                    "1",
                    '"plots/3.arrow"',
                    "1",
                ),
                ('"sample/0/currents/2"', '"op"', "3", "1", '"plots/8.arrow"', "null"),
            ],
        )
        listed = "\n".join(self.listing())
        for found, kind in zip(plots, ["ordinary"] * 4 + ["mismatch"], strict=True):
            self.assertIn(
                f"  session {found['session'].strip(chr(34))} ({kind})", listed
            )
        plot = DUMPS.plot("plots/0.arrow")
        self.assertEqual(list(plot), ["v(a)", "i(VA)", "power"])
        self.assertEqual(plot["v(a)"], [1.0])
        # A computed column of a query that simulates, as of a test's.
        self.assertEqual(plot["power"], [-plot["v(a)"][0] * plot["i(VA)"][0]])
        figure = next(
            f
            for f in DUMPS.table("figures.arrow").records()
            if f["call"] == '"warm/0/current/0"'
        )
        self.assertEqual(figure["field"], '"currents[\\"VA\\"]"')
        # The source's current into its positive terminal, which the
        # operating point type gives the other sign of.
        self.assertEqual(plot["i(VA)"], [-float(figure["value"])])
        self.assertEqual(list(DUMPS.plot("plots/8.arrow")), ["i(VA)"])

    def test_a_plot_holds_its_simulations_name_where_its_type_gave_one(self) -> None:
        # The name that the fixture's type gave its simulation, and null of
        # the library's type, which names none.
        plots = [
            p
            for p in DUMPS.table("plots.arrow").records()
            if p["query"] not in SUPPLIES
        ]
        self.assertEqual(
            [(p["call"], p["stage"], p["simulation"], p["name"]) for p in plots],
            [
                ('"warm/0/current/0"', "0", "0", "null"),
                ('"sits/0/current/0"', "0", "0", "null"),
                ('"named/0/named_current/0"', "0", "0", '"biased"'),
                ('"named_sits/0/named_current/0"', "0", "0", '"biased"'),
                ('"sample/0/currents/2"', "0", "0", "null"),
            ],
        )
        # The named plot is warm's, of the same session, and its call's
        # figures are there too; a computed column of it is warm's power.
        named = DUMPS.plot("plots/2.arrow")
        self.assertEqual(list(named), ["i(VA)", "drawn"])
        self.assertEqual(named["i(VA)"], DUMPS.plot("plots/0.arrow")["i(VA)"])
        self.assertEqual(named["drawn"], DUMPS.plot("plots/0.arrow")["power"])
        figured = {f["call"] for f in DUMPS.table("figures.arrow").records()}
        self.assertIn('"named/0/current/0"', figured)
        self.assertIn('"named/0/named_current/0"', figured)

    def test_a_column_of_the_supply_has_a_table_of_each_supply(self) -> None:
        # One session answers both supplies, as the fixture's deck reads
        # none; a column that reads the supply has a table of each, of an
        # analysis's plot and of the bias point alike.
        plots = DUMPS.table("plots.arrow").records()
        for query in SUPPLIES:
            own = [p for p in plots if p["query"] == query]
            self.assertEqual(len({p["session"] for p in own}), 1)
            files = [p["file"].strip('"') for p in own]
            self.assertEqual(len(set(files)), 2, files)
            # 1 V over 0.9 and over 1 of gf180mcuD's nominal 3.3 V.
            self.assertEqual(
                [DUMPS.plot(file)["normalized"] for file in files],
                [[1.0 / (0.9 * 3.3)], [1.0 / 3.3]],
            )
        calls = DUMPS.table("calls.arrow").records()
        self.assertEqual(
            [c["simulated_supply"] for c in calls if c["query"] == '"supplies"'],
            ["0.9", "1.0"],
        )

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
                if d["query"] == '"sits"'
            ],
            [
                ('"sits"', '"sits/0/current/0"', '"DUT/R1"', '"DUT.R1"', '"i"', '"A"'),
                ('"sits"', '"sits/0/current/0"', '"DUT/R1"', '"DUT.R1"', '"v"', '"V"'),
                ('"sits"', '"sits/0/current/0"', '"VA"', '"VA"', '"i"', '"A"'),
            ],
        )
        # Of the named query of the bias point, the devices of the capture
        # that the names keep alone.
        self.assertEqual(
            {d["call"] for d in devices if d["query"] == '"named_sits"'},
            {'"named_sits/0/named_current/0"'},
        )
        self.assertEqual(DUMPS.plot("plots/3.arrow"), {"v(a)": [1.0]})


if __name__ == "__main__":
    # The tables' directory, the two dumps and the plan's script, each a
    # runfiles path: its listing is the text beside the script, of its stem,
    # which the script prints (ledare/look.bzl).
    DUMPS = Dumps(*sys.argv[1:4])
    PLAN = sys.argv[4].removesuffix(".sh") + ".txt"
    del sys.argv[1:]
    unittest.main()
