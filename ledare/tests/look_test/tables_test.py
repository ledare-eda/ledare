# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A look's tables of a fixture block's test's queries (proposals/done/looks.md,
steps 4 and 6), read without PyArrow, by the plots' package's dumps: each
call that a query exports, by `where`, `measure` and `seeds`, with its
condition and its status; each field of its result; each plot, with its
file, but of a query without columns; a plot's table, its columns named by
their terms, its values the solver's, a current in ngspice's sign where the
type's figure gives the other; and of a query of the bias point, each
simulation's capture, a plot of one row, and its listing's devices, each
named by the schematic where it is the block's, with its unit."""

import sys
import unittest

from ledare.spec.look.dumped import Dumps

DUMPS = Dumps("", "", "")


class TablesTest(unittest.TestCase):
    def test_each_table_states_the_block_and_the_pdk(self) -> None:
        stated = {
            "ledare.look.block": "//ledare/tests/scheduling_test:scheduled",
            "ledare.look.pdk": "gf180mcuD",
        }
        for name in ("calls.arrow", "figures.arrow", "plots.arrow", "devices.arrow"):
            self.assertEqual(DUMPS.table(name).metadata, stated)
        # And each plot's table, which no analysis that failed is.
        files = {
            p["file"].strip('"')
            for p in DUMPS.table("plots.arrow").records()
            if p["file"] != "null"
        }
        self.assertTrue(files)
        for file in files:
            self.assertEqual(DUMPS.keys(file), stated, file)

    def test_calls_are_chosen_by_where_measure_and_seeds(self) -> None:
        calls = DUMPS.table("calls.arrow").records()
        self.assertEqual(
            [(c["query"], c["call"], c["seed"], c["status"]) for c in calls],
            [
                ('"warm"', '"keyed_statistic/1/nominal/0"', "null", '"measured"'),
                ('"figures"', '"keyed_statistic/0/nominal/0"', "null", '"measured"'),
                ('"figures"', '"keyed_statistic/2/nominal/0"', "null", '"measured"'),
                ('"sits"', '"keyed_statistic/1/nominal/0"', "null", '"measured"'),
                ('"listed"', '"keyed_statistic/2/nominal/0"', "null", '"measured"'),
                ('"samples"', '"statistic/0/currents/2"', "3", '"measured"'),
                ('"samples"', '"statistic/0/currents/6"', "7", '"measured"'),
            ],
        )
        self.assertEqual(
            [c["temperature"] for c in calls],
            ["40.0", "-40.0", "125.0", "40.0", "125.0", "27.0", "27.0"],
        )
        self.assertEqual({c["pool"] for c in calls}, {'"spec"'})
        self.assertEqual({c["netlist"] for c in calls}, {'"schematic"'})
        self.assertEqual({c["error"] for c in calls}, {"null"})

    def test_figures_are_each_field_of_each_calls_result(self) -> None:
        figures = DUMPS.table("figures.arrow").records()
        self.assertEqual(len(figures), 7)
        self.assertEqual({f["field"] for f in figures}, {'"currents[\\"VA\\"]"'})
        self.assertEqual({f["kind"] for f in figures}, {'"quantity"'})
        self.assertEqual({f["unit"] for f in figures}, {'"A"'})

    def test_plots_have_files_but_of_a_query_without_columns(self) -> None:
        plots = DUMPS.table("plots.arrow").records()
        self.assertEqual(
            [
                (
                    p["query"],
                    p["analysis"],
                    p["role"],
                    p["seed"],
                    p["rows"],
                    p["file"],
                    p["solved"],
                )
                for p in plots
            ],
            [
                ('"warm"', "0", '"op"', "null", "1", '"plots/0.arrow"', "null"),
                ('"figures"', "0", '"op"', "null", "1", "null", "null"),
                ('"figures"', "0", '"op"', "null", "1", "null", "null"),
                # The bias point: a capture of no analysis, a file of the
                # query's columns, and none of a query without them; each
                # capture's operating point found, solved 1, where an
                # analysis's plot has null.
                ('"sits"', "null", '"capture"', "null", "1", '"plots/1.arrow"', "1"),
                ('"listed"', "null", '"capture"', "null", "1", "null", "1"),
                ('"samples"', "0", '"op"', "3", "1", '"plots/2.arrow"', "null"),
                ('"samples"', "0", '"op"', "7", "1", '"plots/3.arrow"', "null"),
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
        self.assertEqual(list(DUMPS.plot("plots/2.arrow")), ["i(VA)"])

    def test_a_capture_is_a_plot_of_one_row_of_its_terms(self) -> None:
        capture = DUMPS.plot("plots/1.arrow")
        self.assertEqual(list(capture), ["v(a)", "i(VA)"])
        self.assertEqual(capture["v(a)"], [1.0])
        # The same session's capture as the query "warm"'s operating point:
        # the resistor's current, into the source's positive terminal.
        self.assertAlmostEqual(
            capture["i(VA)"][0], DUMPS.plot("plots/0.arrow")["i(VA)"][0], delta=1e-15
        )

    def test_devices_are_each_quantity_of_each_listed_device(self) -> None:
        devices = DUMPS.table("devices.arrow").records()
        self.assertEqual(
            [
                (d["query"], d["device"], d["card"], d["quantity"], d["unit"])
                for d in devices
            ],
            [
                # The block's resistor by the schematic's path, of its
                # cell's behavioural source, and the testbench's source by
                # its card.
                ('"sits"', '"DUT/R1"', '"DUT.R1"', '"i"', '"A"'),
                ('"sits"', '"DUT/R1"', '"DUT.R1"', '"v"', '"V"'),
                ('"sits"', '"VA"', '"VA"', '"i"', '"A"'),
                ('"listed"', '"DUT/R1"', '"DUT.R1"', '"i"', '"A"'),
                ('"listed"', '"DUT/R1"', '"DUT.R1"', '"v"', '"V"'),
                ('"listed"', '"VA"', '"VA"', '"i"', '"A"'),
            ],
        )
        sits = {
            (d["device"], d["quantity"]): float(d["value"])
            for d in devices
            if d["query"] == '"sits"'
        }
        # The resistor's current is the source's, of the other sign.
        self.assertAlmostEqual(
            sits[('"DUT/R1"', '"i"')], -sits[('"VA"', '"i"')], delta=1e-15
        )
        self.assertEqual(sits[('"VA"', '"i"')], DUMPS.plot("plots/1.arrow")["i(VA)"][0])


if __name__ == "__main__":
    # The tables' directory and the two dumps, each a runfiles path.
    DUMPS = Dumps(*sys.argv[1:4])
    del sys.argv[1:]
    unittest.main()
