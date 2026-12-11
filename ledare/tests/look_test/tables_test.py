# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A look's tables of a fixture block's test's queries (proposals/looks.md,
step 4), read without PyArrow, by the plots' package's dumps: each call that
a query exports, by `where`, `measure` and `seeds`, with its condition and
its status; each field of its result; each plot, with its file, but of a
query without columns; and a plot's table, its columns named by their
terms, its values the solver's, a current in ngspice's sign where the
type's figure gives the other."""

import sys
import unittest

from ledare.spec.look.dumped import Dumps

DUMPS = Dumps("", "", "")


class TablesTest(unittest.TestCase):
    def test_each_table_states_the_block_and_the_pdk(self) -> None:
        for name in ("calls.arrow", "figures.arrow", "plots.arrow"):
            self.assertEqual(
                DUMPS.table(name).metadata,
                {
                    "ledare.look.block": "//ledare/tests/scheduling_test:scheduled",
                    "ledare.look.pdk": "gf180mcuD",
                },
            )

    def test_calls_are_chosen_by_where_measure_and_seeds(self) -> None:
        calls = DUMPS.table("calls.arrow").records()
        self.assertEqual(
            [(c["query"], c["call"], c["seed"], c["status"]) for c in calls],
            [
                ('"warm"', '"keyed_statistic/1/nominal/0"', "null", '"measured"'),
                ('"figures"', '"keyed_statistic/0/nominal/0"', "null", '"measured"'),
                ('"figures"', '"keyed_statistic/2/nominal/0"', "null", '"measured"'),
                ('"samples"', '"statistic/0/currents/2"', "3", '"measured"'),
                ('"samples"', '"statistic/0/currents/6"', "7", '"measured"'),
            ],
        )
        self.assertEqual(
            [c["temperature"] for c in calls],
            ["40.0", "-40.0", "125.0", "27.0", "27.0"],
        )
        self.assertEqual({c["pool"] for c in calls}, {'"spec"'})
        self.assertEqual({c["netlist"] for c in calls}, {'"schematic"'})
        self.assertEqual({c["error"] for c in calls}, {"null"})

    def test_figures_are_each_field_of_each_calls_result(self) -> None:
        figures = DUMPS.table("figures.arrow").records()
        self.assertEqual(len(figures), 5)
        self.assertEqual({f["field"] for f in figures}, {'"currents[\\"VA\\"]"'})
        self.assertEqual({f["kind"] for f in figures}, {'"quantity"'})
        self.assertEqual({f["unit"] for f in figures}, {'"A"'})

    def test_plots_have_files_but_of_a_query_without_columns(self) -> None:
        plots = DUMPS.table("plots.arrow").records()
        self.assertEqual(
            [(p["query"], p["role"], p["seed"], p["rows"], p["file"]) for p in plots],
            [
                ('"warm"', '"op"', "null", "1", '"plots/0.arrow"'),
                ('"figures"', '"op"', "null", "1", "null"),
                ('"figures"', '"op"', "null", "1", "null"),
                ('"samples"', '"op"', "3", "1", '"plots/1.arrow"'),
                ('"samples"', '"op"', "7", "1", '"plots/2.arrow"'),
            ],
        )
        # A session's digest, a SHA-256 in hexadecimal, quoted.
        self.assertEqual({len(p["session"]) for p in plots}, {66})

    def test_a_plots_table_is_its_columns_as_the_solver_stored_them(self) -> None:
        plot = DUMPS.plot("plots/0.arrow")
        self.assertEqual(list(plot), ["v(a)", "i(VA)"])
        self.assertEqual(plot["v(a)"], [1.0])
        figure = next(
            f
            for f in DUMPS.table("figures.arrow").records()
            if f["call"] == '"keyed_statistic/1/nominal/0"'
        )
        # The source's current into its positive terminal, which the
        # operating point type gives the other sign of.
        self.assertEqual(plot["i(VA)"], [-float(figure["value"])])
        self.assertEqual(list(DUMPS.plot("plots/1.arrow")), ["i(VA)"])


if __name__ == "__main__":
    # The tables' directory and the two dumps, each a runfiles path.
    DUMPS = Dumps(*sys.argv[1:4])
    del sys.argv[1:]
    unittest.main()
