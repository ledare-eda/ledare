# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Legs 1 and 4 of the looks proposal's worked exploration, "Read what the
check judged" (proposals/done/looks.md, step 4) and "Change the calculation"
(step 13): the tables of the StrongARM's test `decisions` at ss and 125
degC on gf180mcuD, read without PyArrow. Each call that the test runs
there, each cycle's figures as the type extracted them, and each call's
transient, its time and the clock and both outputs, every row that the
solver stored; and of the second clock period, the outputs' difference and
the power drawn from the supply, computed of the same rows."""

import sys
import unittest

from ledare.spec.look.dumped import Dumps

DUMPS = Dumps("", "", "")


class DecisionsTablesTest(unittest.TestCase):
    def test_each_call_at_ss_and_125_degc_is_measured(self) -> None:
        calls = [
            c
            for c in DUMPS.table("calls.arrow").records()
            if c["query"] == '"slow_decision"'
        ]
        self.assertEqual(
            [(c["call"], c["common_mode"], c["status"]) for c in calls],
            [
                ('"decisions/10/cycles/0"', "0.5", '"measured"'),
                ('"decisions/11/cycles/0"', "0.8", '"measured"'),
            ],
        )
        for call in calls:
            self.assertEqual((call["corner"], call["temperature"]), ('"ss"', "125.0"))
            self.assertEqual(
                (call["simulated_corner"], call["simulated_temperature"]),
                ('"ss"', "125.0"),
            )

    def test_each_cycle_has_its_decision_time_and_was_decided(self) -> None:
        figures = [
            f
            for f in DUMPS.table("figures.arrow").records()
            if f["query"] == '"slow_decision"'
        ]
        for call in ('"decisions/10/cycles/0"', '"decisions/11/cycles/0"'):
            own = [f for f in figures if f["call"] == call]
            times = [f for f in own if f["field"].endswith('.decision_time"')]
            decided = [f for f in own if f["field"].endswith('.decided"')]
            self.assertGreater(len(times), 0)
            self.assertEqual(len(times), len(decided))
            self.assertEqual({f["unit"] for f in times}, {'"s"'})
            self.assertEqual(
                {(f["kind"], f["value"]) for f in decided}, {('"boolean"', "1.0")}
            )
            for found in times:
                self.assertGreater(float(found["value"]), 0)

    def test_each_calls_transient_is_every_row_that_was_stored(self) -> None:
        plots = [
            p
            for p in DUMPS.table("plots.arrow").records()
            if p["query"] == '"slow_decision"'
        ]
        self.assertEqual(
            [(p["call"], p["stage"], p["role"], p["file"]) for p in plots],
            [
                ('"decisions/10/cycles/0"', "0", '"tran"', '"plots/0.arrow"'),
                ('"decisions/11/cycles/0"', "0", '"tran"', '"plots/1.arrow"'),
            ],
        )
        for found in plots:
            plot = DUMPS.plot(found["file"].strip('"'))
            self.assertEqual(list(plot), ["time", "v(clk)", "v(outp)", "v(outn)"])
            time = plot["time"]
            self.assertEqual(len(time), int(found["rows"]))
            self.assertEqual(time[0], 0.0)
            self.assertTrue(all(a < b for a, b in zip(time, time[1:], strict=False)))
            # The decisions' transient, 20 ns.
            self.assertAlmostEqual(time[-1], 20e-9, delta=1e-15)

    def test_the_second_period_is_computed_of_the_same_rows(self) -> None:
        # Leg 4: vod and power of the rows of the second period, 5 to 10 ns,
        # each row's value of the terms' same row, as the check stored them.
        # Each query exports the same two calls.
        calls = DUMPS.table("calls.arrow").records()
        for query in ('"second_period"', '"supply"'):
            self.assertEqual(
                [c["call"] for c in calls if c["query"] == query],
                ['"decisions/10/cycles/0"', '"decisions/11/cycles/0"'],
            )
        plots = DUMPS.table("plots.arrow").records()
        files = {
            query: {
                p["call"]: p["file"].strip('"') for p in plots if p["query"] == query
            }
            for query in ('"slow_decision"', '"second_period"', '"supply"')
        }
        for call in ('"decisions/10/cycles/0"', '"decisions/11/cycles/0"'):
            whole = DUMPS.plot(files['"slow_decision"'][call])
            period = DUMPS.plot(files['"second_period"'][call])
            supply = DUMPS.plot(files['"supply"'][call])
            self.assertEqual(
                list(period), ["time", "v(clk)", "vod", "power", "common_mode"]
            )
            self.assertEqual(
                DUMPS.kinds(files['"second_period"'][call]),
                {
                    "time": "time",
                    "v(clk)": "voltage",
                    "vod": "computed",
                    "power": "computed",
                    "common_mode": "computed",
                },
            )
            time = period["time"]
            self.assertLessEqual(time[0], 5e-9)
            self.assertGreaterEqual(time[-1], 10e-9)
            self.assertGreater(time[1], 5e-9)
            self.assertLess(time[-2], 10e-9)
            first = whole["time"].index(time[0])
            rows = range(first, first + len(time))
            self.assertEqual(time, [whole["time"][k] for k in rows])
            self.assertEqual(
                period["vod"],
                [whole["v(outp)"][k] - whole["v(outn)"][k] for k in rows],
            )
            self.assertEqual(supply["time"], time)
            self.assertEqual(
                period["power"],
                [
                    -v * i
                    for v, i in zip(supply["v(vdd)"], supply["i(VDD)"], strict=True)
                ],
            )
            # The test's axis common_mode, a fraction of the supply, of the
            # call's condition, which the query reads without sweeping it.
            fraction = float(
                next(
                    c["common_mode"]
                    for c in calls
                    if c["query"] == '"second_period"' and c["call"] == call
                )
            )
            self.assertEqual(
                period["common_mode"], [fraction * v for v in supply["v(vdd)"]]
            )
            # The supply sources current, into its positive terminal
            # negative, so the power that it delivers is positive on
            # average.
            self.assertGreater(sum(period["power"]), 0)


if __name__ == "__main__":
    # The tables' directory and the two dumps, each a runfiles path.
    DUMPS = Dumps(*sys.argv[1:4])
    del sys.argv[1:]
    unittest.main()
