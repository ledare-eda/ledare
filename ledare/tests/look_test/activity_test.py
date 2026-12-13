# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A look's tables of a fixture block's activities' queries
(proposals/done/looks.md, step 7), of a NAND's electromigration pool, read
without PyArrow, by the plots' package's dumps: a row of `calls.arrow` for
each condition of the use that a query chooses, by its place among the
pool's, its condition as written and as its stored entry simulated it; the
conditions that differ only in their passive corner one plot; its transient
stored from two of its greatest steps before its last period, in its own
time; a net inside the block and the currents into the terminals on it, the
current into a terminal in ngspice's sign; the operating point that a
stored entry's session kept, its devices by their cards; columns
computed of a stored entry's transient and of its capture; a window of
its capture, which isn't evaluated (step 13); and the voltage at a device's
terminal, the net that it is on, of a transient and of a capture
(proposals/done/names_and_terminals.md, step 5)."""

import sys
import unittest

from ledare.spec.look.dumped import Dumps

DUMPS = Dumps("", "", "")

# The passive corners of gf180mcuD's conditions, in its use's order.
PASSIVE = ['"tt"', '"ll"', '"hh"', '"hl"', '"lh"']


def of(query: str) -> list[dict[str, str]]:
    """The rows of `calls.arrow` of `query`."""
    return [
        c for c in DUMPS.table("calls.arrow").records() if c["query"] == f'"{query}"'
    ]


def plots_of(query: str) -> list[dict[str, str]]:
    """The rows of `plots.arrow` of `query`."""
    return [
        p for p in DUMPS.table("plots.arrow").records() if p["query"] == f'"{query}"'
    ]


class ActivityTest(unittest.TestCase):
    def test_a_call_is_each_condition_that_where_chooses(self) -> None:
        calls = of("falling")
        # At ff and 1.1 of the supply, each passive corner of the use, each
        # by its place among the pool's conditions of the activity.
        self.assertEqual(
            [c["call"] for c in calls],
            [f'"cycling_a/{index}"' for index in (17, 20, 23, 26, 29)],
        )
        self.assertEqual([c["passive_corner"] for c in calls], PASSIVE)
        for call in calls:
            self.assertEqual(
                (call["pool"], call["netlist"], call["test"], call["measure"]),
                ('"electromigration"', '"schematic"', "null", "null"),
            )
            self.assertEqual(
                (call["activity"], call["sample"], call["seed"], call["status"]),
                ('"cycling_a"', "null", "null", '"measured"'),
            )
            self.assertEqual(
                (call["corner"], call["temperature"], call["supply"]),
                ('"ff"', "125.0", "1.1"),
            )
            # One stored entry simulates them all, at its own passive corner.
            self.assertEqual(call["simulated_passive_corner"], '"tt"')
        # An activity's call has no figures.
        self.assertEqual(DUMPS.table("figures.arrow").rows, [])

    def test_the_conditions_of_one_stored_entry_share_its_plot(self) -> None:
        plots = plots_of("falling")
        self.assertEqual(len(plots), 5)
        self.assertEqual({p["file"] for p in plots}, {'"plots/0.arrow"'})
        self.assertEqual(len({p["session"] for p in plots}), 1)
        self.assertEqual({p["role"] for p in plots}, {'"tran"'})

    def test_its_plot_is_stored_from_before_its_last_period(self) -> None:
        plot = DUMPS.plot("plots/0.arrow")
        self.assertEqual(
            list(plot),
            [
                "time",
                "v(in)",
                "v(out)",
                "v(DUT/mid)",
                "i(DUT/MNA.d)",
                "i(DUT/MNB.s)",
                "i(VDD)",
            ],
        )
        time = plot["time"]
        # The last period starts at 10 ns, and the transient is stored from
        # two of its greatest steps of 5 ps before, to its stop at 20 ns, in
        # its own time.
        self.assertTrue(9.99e-9 <= time[0] < 10e-9, time[0])
        self.assertAlmostEqual(time[-1], 20e-9, delta=1e-15)
        self.assertEqual(int(plots_of("falling")[0]["rows"]), len(time))

    def test_the_currents_into_the_terminals_on_a_net_inside_the_block(self) -> None:
        plot = DUMPS.plot("plots/0.arrow")
        into_drain, into_source = plot["i(DUT/MNA.d)"], plot["i(DUT/MNB.s)"]
        # MNB's source and MNA's drain are the only terminals on mid, so
        # their meters' currents, each into its terminal, cancel.
        largest = max(abs(current) for current in into_drain)
        self.assertGreater(largest, 1e-5)
        for a, b in zip(into_drain, into_source, strict=True):
            self.assertAlmostEqual(a + b, 0.0, delta=largest * 1e-9)
        # Where the output falls fastest, the stack discharges it: the
        # current flows into MNA's drain, from mid, which sits between the
        # output and the ground.
        time, out = plot["time"], plot["v(out)"]
        fastest = min(
            range(1, len(time)),
            key=lambda k: (out[k] - out[k - 1]) / (time[k] - time[k - 1]),
        )
        self.assertGreater(into_drain[fastest], 0.0)
        self.assertTrue(0.0 < plot["v(DUT/mid)"][fastest] < out[fastest])
        # The supply's current is into its positive terminal, negative while
        # it sources.
        self.assertLess(min(plot["i(VDD)"]), 0.0)

    def test_a_window_is_in_the_transients_own_time(self) -> None:
        (row,) = plots_of("edge")
        self.assertEqual(row["file"], '"plots/1.arrow"')
        time = DUMPS.plot("plots/1.arrow")["time"]
        # The solver's rows from the last at or before 12 ns to the first at
        # or after 13 ns.
        self.assertTrue(time[0] <= 12e-9 < time[1], time[:2])
        self.assertTrue(time[-2] < 13e-9 <= time[-1], time[-2:])
        self.assertEqual(int(row["rows"]), len(time))

    def test_the_operating_point_that_a_stored_entrys_session_kept(self) -> None:
        (row,) = plots_of("sits")
        self.assertEqual(
            (row["call"], row["role"], row["analysis"], row["rows"], row["solved"]),
            ('"cycling_b/1"', '"capture"', "null", "1", "1"),
        )
        capture = DUMPS.plot("plots/2.arrow")
        self.assertEqual(list(capture), ["v(DUT/mid)", "i(DUT/MNA.d)"])
        # b at its source's DC value, 0 V, a held high: the output is high,
        # and mid, below MNB, which is off, sits near the ground.
        self.assertLess(abs(capture["v(DUT/mid)"][0]), 1e-3)
        # The metered testbench places the block's devices flat, each by its
        # card, which no binding joins to the schematic, beside the driver's
        # copies of the gate, each by its card too.
        devices = DUMPS.table("devices.arrow").records()
        mosfets = sorted({d["device"] for d in devices if d["class"] == '"mosfet"'})
        self.assertEqual(
            [m for m in mosfets if m.startswith('"METERED')],
            [f'"METERED{k}"' for k in range(4)],
        )
        self.assertTrue(
            all(
                m.startswith('"XDRIVER.')
                for m in mosfets
                if not m.startswith('"METERED')
            ),
            mosfets,
        )

    def test_a_computed_column_of_an_activitys_transient(self) -> None:
        # The conditions that one stored entry simulates share its table,
        # as their columns read the same supply (proposals/done/looks.md, step
        # 13).
        plots = plots_of("computed")
        self.assertEqual(len(plots), 5)
        files = {p["file"].strip('"') for p in plots}
        self.assertEqual(len(files), 1)
        (file,) = files
        plot = DUMPS.plot(file)
        self.assertEqual(list(plot), ["time", "v(out)", "balance", "relative", "drawn"])
        self.assertEqual(
            DUMPS.kinds(file),
            {
                "time": "time",
                "v(out)": "voltage",
                "balance": "computed",
                "relative": "computed",
                "drawn": "computed",
            },
        )
        # Of the same rows as the falling query's terms.
        falling = DUMPS.plot("plots/0.arrow")
        self.assertEqual(plot["time"], falling["time"])
        self.assertEqual(
            plot["balance"],
            [
                a + b
                for a, b in zip(
                    falling["i(DUT/MNA.d)"], falling["i(DUT/MNB.s)"], strict=True
                )
            ],
        )
        # 1.1 of gf180mcuD's nominal 3.3 V, at which the entry simulated.
        self.assertEqual(
            plot["relative"], [out / (3.3 * 1.1) for out in plot["v(out)"]]
        )
        # The supply delivers power, on average.
        self.assertGreater(sum(plot["drawn"]), 0.0)

    def test_a_computed_column_of_an_activitys_bias_point(self) -> None:
        (row,) = plots_of("computed_sits")
        self.assertEqual(row["role"], '"capture"')
        capture = DUMPS.plot(row["file"].strip('"'))
        self.assertEqual(list(capture), ["v(out)", "v(DUT/mid)", "above"])
        self.assertEqual(
            capture["above"], [capture["v(out)"][0] - capture["v(DUT/mid)"][0]]
        )

    def test_a_window_of_the_bias_point_isnt_evaluated(self) -> None:
        # Its window stops before it starts, and the capture's one row is
        # exported whole (proposals/done/looks.md, step 13).
        (row,) = plots_of("sits_windowed")
        self.assertEqual(
            (row["call"], row["role"], row["rows"], row["solved"]),
            ('"cycling_b/1"', '"capture"', "1", "1"),
        )
        capture = DUMPS.plot(row["file"].strip('"'))
        self.assertEqual(
            capture["v(DUT/mid)"], DUMPS.plot("plots/2.arrow")["v(DUT/mid)"]
        )

    def test_a_terminal_is_the_net_that_it_is_on(self) -> None:
        # The voltage at a device's terminal is the net of the metered
        # testbench that the terminal is on, as its meter joins it there,
        # to the bit, and of a terminal on the ground 0 V
        # (proposals/done/names_and_terminals.md, step 5, "In a look").
        (row,) = plots_of("terminals")
        plot = DUMPS.plot(row["file"].strip('"'))
        self.assertEqual(
            list(plot),
            ["time", "v(DUT/mid)", "v(DUT/MNA.d)", "v(DUT/MNB.s)", "v(DUT/MNA.s)"],
        )
        self.assertEqual(plot["v(DUT/MNA.d)"], plot["v(DUT/mid)"])
        self.assertEqual(plot["v(DUT/MNB.s)"], plot["v(DUT/mid)"])
        self.assertEqual(set(plot["v(DUT/MNA.s)"]), {0.0})
        (row,) = plots_of("terminals_sit")
        self.assertEqual(row["role"], '"capture"')
        capture = DUMPS.plot(row["file"].strip('"'))
        self.assertEqual(capture["v(DUT/MNA.d)"], capture["v(DUT/mid)"])
        self.assertEqual(capture["v(DUT/MNA.s)"], [0.0])

    def test_a_query_without_where_has_every_condition_of_the_use(self) -> None:
        calls = of("every")
        # Five corners, five passive corners and three supplies.
        self.assertEqual(
            [c["call"] for c in calls], [f'"cycling_b/{index}"' for index in range(75)]
        )
        plots = plots_of("every")
        self.assertEqual({p["file"] for p in plots}, {"null"})
        # Each corner and supply one stored entry and one session.
        self.assertEqual(len({p["session"] for p in plots}), 15)


if __name__ == "__main__":
    # The tables' directory and the two dumps, each a runfiles path.
    DUMPS = Dumps(*sys.argv[1:4])
    del sys.argv[1:]
    unittest.main()
