# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A look's tables read with PyArrow, through `@ledare//ledare/spec/look:tables`
(proposals/done/looks.md, steps 5, 6 and 10): the block and the PDK that they
state, each table as PyArrow reads it, with its columns' types, a plot's
table by its file and its columns' units, each plot of a call and its
simulation's name, and a capture's devices."""

import sys
import unittest

import numpy as np
import pyarrow as pa

from ledare.spec.look.tables import Tables, open_runfile, open_tables, solved, unit

TABLES: Tables | None = None


def tables() -> Tables:
    """The look's tables, which the test's argument names."""
    assert TABLES is not None
    return TABLES


class PyArrowTest(unittest.TestCase):
    def test_the_tables_state_the_block_and_the_pdk(self) -> None:
        self.assertEqual(tables().block, "//ledare/tests/scheduling_test:scheduled")
        self.assertEqual(tables().pdk, "gf180mcuD")

    def test_calls_are_a_table_of_strings_numbers_and_nulls(self) -> None:
        calls = tables().calls
        self.assertEqual(calls.schema.field("call").type, pa.string())
        self.assertEqual(calls.schema.field("index").type, pa.int64())
        self.assertEqual(calls.schema.field("seed").type, pa.int64())
        self.assertEqual(calls.schema.field("temperature").type, pa.float64())
        self.assertEqual(unit(calls, "temperature"), "degC")
        self.assertIsNone(unit(calls, "call"))
        self.assertEqual(
            [
                (c["query"], c["call"], c["seed"], c["status"])
                for c in calls.to_pylist()
            ],
            [
                ("warm", "keyed_statistic/1/nominal/0", None, "measured"),
                ("figures", "keyed_statistic/0/nominal/0", None, "measured"),
                ("figures", "keyed_statistic/2/nominal/0", None, "measured"),
                ("sits", "keyed_statistic/1/nominal/0", None, "measured"),
                ("listed", "keyed_statistic/2/nominal/0", None, "measured"),
                ("samples", "statistic/0/currents/2", 3, "measured"),
                ("samples", "statistic/0/currents/6", 7, "measured"),
            ],
        )

    def test_figures_hold_each_fields_value_and_unit(self) -> None:
        figures = tables().figures.to_pylist()
        self.assertEqual(len(figures), 7)
        self.assertEqual({f["field"] for f in figures}, {'currents["VA"]'})
        self.assertEqual({(f["kind"], f["unit"]) for f in figures}, {("quantity", "A")})

    def test_a_plots_table_is_its_columns_with_their_units(self) -> None:
        plot = tables().plot("plots/0.arrow")
        self.assertEqual(plot.column_names, ["v(a)", "i(VA)"])
        self.assertEqual(unit(plot, "v(a)"), "V")
        self.assertEqual(unit(plot, "i(VA)"), "A")
        np.testing.assert_array_equal(plot["v(a)"].to_numpy(), np.array([1.0]))
        figure = next(
            f
            for f in tables().figures.to_pylist()
            if f["call"] == "keyed_statistic/1/nominal/0"
        )
        # The source's current into its positive terminal, which the type's
        # figure gives the other sign of.
        self.assertEqual(plot["i(VA)"].to_pylist(), [-figure["value"]])

    def test_each_plot_of_a_call_has_its_table_but_without_columns(self) -> None:
        found = tables().plots_of("samples", "statistic/0/currents/6")
        self.assertEqual(len(found), 1)
        row, table = found[0]
        self.assertEqual(
            (row["role"], row["seed"], row["file"]), ("op", 7, "plots/3.arrow")
        )
        assert table is not None
        self.assertEqual(table.column_names, ["i(VA)"])
        found = tables().plots_of("figures", "keyed_statistic/0/nominal/0")
        self.assertEqual([(row["file"], table) for row, table in found], [(None, None)])

    def test_a_plots_name_is_a_string_and_null_where_its_type_gave_none(self) -> None:
        # The library's operating point names no simulation, so each plot
        # is known by its place (proposals/done/looks.md, step 10); the look's own
        # pool's tests read a named one (own_test).
        plots = tables().plots
        self.assertEqual(plots.schema.field("name").type, pa.string())
        self.assertEqual(
            plots.column_names[:5], ["query", "call", "stage", "simulation", "name"]
        )
        self.assertEqual(set(plots["name"].to_pylist()), {None})

    def test_a_capture_is_a_plot_of_one_row_and_its_devices_have_units(self) -> None:
        [(row, capture)] = tables().plots_of("sits", "keyed_statistic/1/nominal/0")
        self.assertEqual(
            (row["role"], row["analysis"], row["rows"]), ("capture", None, 1)
        )
        self.assertEqual(tables().plots.schema.field("solved").type, pa.int64())
        self.assertIs(solved(row), True)
        # An analysis's plot is no capture.
        [(op, _)] = tables().plots_of("warm", "keyed_statistic/1/nominal/0")
        self.assertIsNone(solved(op))
        # A capture whose operating point wasn't found, which the fixture's
        # pool has none of: the tables' Rust tests write one.
        self.assertIs(solved({"role": "capture", "solved": 0}), False)
        with self.assertRaises(ValueError):
            solved({"solved": 2})
        assert capture is not None
        self.assertEqual(capture.column_names, ["v(a)", "i(VA)"])
        self.assertEqual(capture["v(a)"].to_pylist(), [1.0])
        devices = tables().devices
        self.assertEqual(devices.schema.field("value").type, pa.float64())
        self.assertEqual(
            [
                (d["device"], d["card"], d["class"], d["quantity"], d["unit"])
                for d in devices.to_pylist()
                if d["query"] == "sits"
            ],
            [
                ("DUT/R1", "DUT.R1", "resistor", "i", "A"),
                ("DUT/R1", "DUT.R1", "resistor", "v", "V"),
                ("VA", "VA", "source", "i", "A"),
            ],
        )

    def test_a_plot_outside_the_tables_is_refused(self) -> None:
        for file in ("", "/etc/hosts", "../calls.arrow"):
            with self.assertRaises(ValueError):
                tables().plot(file)

    def test_a_directory_of_no_tables_is_refused(self) -> None:
        with self.assertRaisesRegex(FileNotFoundError, "no calls.arrow"):
            open_tables(tables().directory / "plots")


if __name__ == "__main__":
    # The tables' runfiles path.
    TABLES = open_runfile(sys.argv[1])
    del sys.argv[1:]
    unittest.main()
